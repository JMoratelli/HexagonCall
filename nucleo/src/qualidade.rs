//! A qualidade da ligacao, ao vivo (pedido de 28/11): o que chega do outro lado
//! (perda e variacao, pela sequencia do RTP) e o caminho ate o PBX (a sonda,
//! um OPTIONS de 2 em 2 s durante a ligacao), numa nota como a dos outros
//! softphones. Ate 28/11 dizia tambem de quem era o problema; saiu para ficar
//! como os outros: perda no que chega com a sonda boa nao prova que e do
//! outro lado, pode ser a descida do PBX para ca.

/// Conta o que chega pela sequencia do RTP: quantos deviam ter chegado (o
/// avanco da maior sequencia, com a volta do u16) e quantos chegaram.
#[derive(Debug, Default, Clone, Copy)]
pub struct Contagem {
    ultima: Option<u16>,
    pub esperados: u32,
    pub recebidos: u32,
}

impl Contagem {
    pub fn chegou(&mut self, sequencia: u16) {
        self.recebidos = self.recebidos.wrapping_add(1);
        let Some(ultima) = self.ultima else {
            self.ultima = Some(sequencia);
            self.esperados = 1;
            return;
        };
        // Mais nova (ate meia volta a frente): avanca. Repetida ou atrasada: so
        // conta como recebida.
        let avanco = sequencia.wrapping_sub(ultima);
        if avanco != 0 && avanco < 0x8000 {
            self.esperados = self.esperados.wrapping_add(u32::from(avanco));
            self.ultima = Some(sequencia);
        }
    }
}

/// Uma janela de medicao (2 s): o que devia ter chegado, o que chegou, a
/// variacao entre chegadas e quanto o PBX levou para responder a sonda (None:
/// nao respondeu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Janela {
    pub esperados: u32,
    pub recebidos: u32,
    pub variacao_ms: u32,
    pub pbx_ms: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Avaliacao {
    /// 3 boa, 2 fraca, 1 ruim.
    pub nivel: u8,
    /// A nota (MOS, de 1 a 4,5) vezes 10: 44 e 4,4.
    pub mos_x10: u8,
    /// A perda do que chega, em por cento.
    pub perda: u32,
    /// A maior variacao entre chegadas, em ms.
    pub variacao_ms: u32,
    /// A resposta mais lenta da sonda; None se alguma nao veio.
    pub pbx_ms: Option<u32>,
}

/// Quantas janelas a avaliacao olha (10 s): uma rajada so nao vira alarme, e o
/// alarme nao fica muito depois de passar.
pub const JANELAS: usize = 5;

/// Os pacotes de uma janela de 2 s com o audio em quadros de 20 ms: a janela
/// em que nada chegou conta como todos perdidos (como o MicroSIP faz).
const PACOTES_POR_JANELA: u32 = 100;

/// A sonda sem resposta conta como a espera dela (1,5 s).
const SEM_RESPOSTA_MS: u32 = 1500;

/// O atraso daqui que a rede nao mostra (empacotar e tocar), como o MicroSIP.
const ATRASO_LOCAL_MS: f64 = 30.0;

/// A nota pelo E-model simplificado da ITU-T G.107 para o G.711 com perda
/// espalhada (Cole e Rosenbluth, 2001), o mesmo do MicroSIP: o atraso de ida
/// em ms e a fracao perdida (0 a 1). Vai de 1 a 4,5.
pub fn mos(atraso_ms: f64, perda: f64) -> f64 {
    let id = 0.024 * atraso_ms + 0.11 * (atraso_ms - 177.3).max(0.0);
    let ie = 19.8 * (1.0 + 29.7 * perda.clamp(0.0, 1.0)).ln();
    let r = 94.2 - id - ie;
    if r < 0.0 {
        1.0
    } else if r > 100.0 {
        4.5
    } else {
        1.0 + 0.035 * r + 7.0e-6 * r * (r - 60.0) * (100.0 - r)
    }
}

/// A avaliacao das ultimas janelas (a mais nova no fim). None com menos de
/// duas: ainda nao da para dizer. Como os outros softphones (GOnnect,
/// MicroSIP, Linphone): uma nota so, sem dizer de quem e o problema.
pub fn avalia(janelas: &[Janela]) -> Option<Avaliacao> {
    let inicio = janelas.len().saturating_sub(JANELAS);
    let janelas = janelas.get(inicio..)?;
    if janelas.len() < 2 {
        return None;
    }
    let esperados: u32 = janelas
        .iter()
        .map(|j| match j.esperados {
            0 => PACOTES_POR_JANELA,
            n => n,
        })
        .sum();
    let recebidos: u32 = janelas.iter().map(|j| j.recebidos.min(j.esperados)).sum();
    let perdidos = esperados - recebidos;
    let variacao_ms = janelas.iter().map(|j| j.variacao_ms).max().unwrap_or(0);
    let respostas: Option<Vec<u32>> = janelas.iter().map(|j| j.pbx_ms).collect();
    let pbx_ms = respostas.as_ref().and_then(|r| r.iter().max().copied());

    // O atraso de ida: metade da volta da sonda, o dobro da variacao (o que o
    // buffer segura) e o daqui, como o GOnnect.
    let volta = f64::from(pbx_ms.unwrap_or(SEM_RESPOSTA_MS));
    let atraso = volta / 2.0 + 2.0 * f64::from(variacao_ms) + ATRASO_LOCAL_MS;
    let nota = mos(atraso, f64::from(perdidos) / f64::from(esperados.max(1)));
    // Os niveis do GOnnect: 4 ou mais e boa; de 3,5 a 4, fraca.
    let nivel = if nota >= 4.0 {
        3
    } else if nota >= 3.5 {
        2
    } else {
        1
    };
    // A nota fica entre 1 e 4,5: vezes 10, cabe num u8.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mos_x10 = (nota * 10.0).round() as u8;
    Some(Avaliacao {
        nivel,
        mos_x10,
        perda: (perdidos * 100).checked_div(esperados).unwrap_or(100),
        variacao_ms,
        pbx_ms,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn janela(esperados: u32, recebidos: u32, variacao_ms: u32, pbx_ms: Option<u32>) -> Janela {
        Janela {
            esperados,
            recebidos,
            variacao_ms,
            pbx_ms,
        }
    }

    #[test]
    fn a_contagem_segue_a_sequencia_com_perda_atraso_e_volta() {
        let mut c = Contagem::default();
        for s in [65_530u16, 65_531, 65_533, 65_532, 65_532, 65_535, 0, 1, 3] {
            c.chegou(s);
        }
        // De 65530 a 3 (com a volta) deviam ser 10; chegaram 9 pacotes, um deles
        // repetido: faltaram 65534 e 2.
        assert_eq!(c.esperados, 10);
        assert_eq!(c.recebidos, 9);
    }

    #[test]
    fn a_nota_segue_o_e_model() {
        // Sem perda e com pouco atraso, perto do teto do G.711 (4,4).
        assert!((mos(60.0, 0.0) - 4.4).abs() < 0.05);
        // 5% de perda espalhada: fraca, como no MicroSIP.
        let cinco = mos(60.0, 0.05);
        assert!((3.5..4.0).contains(&cinco), "{cinco}");
        // Tudo perdido ou atraso de segundos: o piso.
        assert!(mos(60.0, 1.0) < 2.0);
        assert!(mos(800.0, 0.0) < 1.5);
    }

    #[test]
    fn ligacao_boa_e_nivel_tres() {
        // A ligacao de 90 s de 28/11 no PBX: sem perda, variacao de 9 ms, sonda de 40 ms.
        let j = [janela(100, 100, 9, Some(40)); 5];
        let a = avalia(&j).unwrap();
        assert_eq!((a.nivel, a.perda, a.mos_x10), (3, 0, 44));
    }

    #[test]
    fn com_menos_de_duas_janelas_ainda_nao_diz() {
        assert_eq!(avalia(&[janela(100, 100, 8, Some(18))]), None);
    }

    #[test]
    fn um_pouco_de_perda_ainda_e_boa() {
        let j = [janela(100, 98, 20, Some(40)); 5];
        assert_eq!(avalia(&j).unwrap().nivel, 3);
    }

    #[test]
    fn cinco_por_cento_de_perda_e_fraca() {
        let j = [janela(100, 95, 20, Some(40)); 5];
        let a = avalia(&j).unwrap();
        assert_eq!((a.nivel, a.perda), (2, 5));
    }

    #[test]
    fn muita_perda_e_ruim() {
        let j = [janela(100, 88, 20, Some(40)); 5];
        assert_eq!(avalia(&j).unwrap().nivel, 1);
    }

    #[test]
    fn sonda_sem_resposta_e_ruim() {
        let mut j = [janela(100, 100, 10, Some(40)); 5];
        j[3].pbx_ms = None;
        let a = avalia(&j).unwrap();
        assert_eq!((a.nivel, a.pbx_ms), (1, None));
    }

    #[test]
    fn audio_que_parou_e_ruim() {
        let j = [janela(100, 100, 8, Some(18)), janela(0, 0, 8, Some(18))];
        let a = avalia(&j).unwrap();
        assert_eq!((a.nivel, a.perda), (1, 50));
    }

    #[test]
    fn variacao_moderada_nao_pesa_e_muita_pesa() {
        assert_eq!(
            avalia(&[janela(100, 100, 60, Some(40)); 3]).unwrap().nivel,
            3
        );
        assert_eq!(
            avalia(&[janela(100, 100, 150, Some(40)); 3]).unwrap().nivel,
            1
        );
    }

    #[test]
    fn olha_so_as_ultimas_cinco() {
        let mut j = vec![janela(100, 50, 8, None); 3];
        j.extend([janela(100, 100, 8, Some(18)); 5]);
        assert_eq!(avalia(&j).unwrap().nivel, 3);
    }
}
