//! Os tons da ligacao: chamando, ocupado, fim e chamada em espera. Ate 04/12
//! a tela os tocava (WebAudio), e as vezes nao se ouviam: o som ia para a
//! saida padrao do sistema, nao para a da voz, e no Linux dependia do
//! GStreamer da AppImage. Agora o telefone toca, como o toque de quem liga, no
//! alto-falante da voz: o tom sai onde a ligacao vai ser ouvida.
//!
//! Dois estilos (Toques e sons): os modernos sao notas suaves que caem; os
//! classicos, os tons do telefone brasileiro, em 425 Hz (chamando: 1 s ligado e
//! 4 s desligado; ocupado: 250 ms e 250 ms).

use crate::toque::{Forma, Nota, Toque};
use std::time::Duration;

/// O volume dos tons (a nota cheia), perto do tom de um telefone: abaixo da
/// voz, sem sumir no headset. A chamada em espera toca por cima da conversa,
/// e as notas dela sao mais baixas.
pub const AMPLITUDE: f32 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tom {
    /// Tocando do outro lado (180/183), ate atenderem.
    Chamando,
    /// A ligacao que fizemos nao completou (ocupado, recusada, nao existe).
    Ocupado,
    /// A ligacao acabou.
    Fim,
    /// Outra ligacao chegando durante esta: bipes baixos, por cima da voz.
    Espera,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estilo {
    Moderno,
    Classico,
}

impl Tom {
    pub fn pelo_nome(nome: &str) -> Option<Self> {
        match nome {
            "chamando" => Some(Self::Chamando),
            "ocupado" => Some(Self::Ocupado),
            "fim" => Some(Self::Fim),
            "espera" => Some(Self::Espera),
            _ => None,
        }
    }

    /// Repete ate alguem parar (chamando, espera); os outros tocam uma vez.
    pub const fn repete(self) -> bool {
        matches!(self, Self::Chamando | Self::Espera)
    }

    /// Quanto o que toca uma vez dura, com uma folga para o fim sair inteiro
    /// antes de largarem o tocador. None no que repete.
    pub fn duracao(self, estilo: Estilo) -> Option<Duration> {
        (!self.repete()).then(|| Duration::from_secs_f32(toque(self, estilo).periodo + 0.2))
    }
}

/// Ate onde vai o som de um periodo (sem o silencio do fim): o "Ouvir" das
/// configuracoes toca so isso.
pub fn fim_do_som(t: &Toque) -> f32 {
    t.notas.iter().map(|n| n.inicio + n.dur).fold(0.0, f32::max)
}

fn nota(freqs: &[f32], inicio: f32, dur: f32, vol: f32, forma: Forma) -> Nota {
    Nota {
        freqs: freqs.to_vec(),
        inicio,
        dur,
        vol,
        forma,
    }
}

/// 425 Hz cheio, o tom do telefone brasileiro.
fn classico(inicio: f32, dur: f32, vol: f32) -> Nota {
    nota(&[425.0], inicio, dur, vol, Forma::Plana)
}

fn suave(freqs: &[f32], inicio: f32, dur: f32, vol: f32) -> Nota {
    nota(freqs, inicio, dur, vol, Forma::Sino)
}

pub fn toque(tom: Tom, estilo: Estilo) -> Toque {
    let (nome, periodo, notas) = match (tom, estilo) {
        // Dois acordes que sobem (do e mi, re e sol), o que a tela tocava.
        (Tom::Chamando, Estilo::Moderno) => (
            "Chamando",
            3.2,
            vec![
                suave(&[523.25, 659.25], 0.0, 0.7, 0.8),
                suave(&[587.33, 783.99], 0.75, 0.8, 0.7),
            ],
        ),
        (Tom::Chamando, Estilo::Classico) => ("Chamando", 5.0, vec![classico(0.0, 1.0, 0.6)]),
        // Cinco batidas iguais numa terca menor (si e re): insiste, sem o
        // "tu-tu" seco do classico.
        (Tom::Ocupado, Estilo::Moderno) => (
            "Ocupado",
            2.1,
            (0..5u8)
                .map(|i| suave(&[493.88, 587.33], f32::from(i) * 0.45, 0.22, 0.9))
                .collect(),
        ),
        // 250 ms ligado e 250 ms desligado, seis vezes (3 s).
        (Tom::Ocupado, Estilo::Classico) => (
            "Ocupado",
            3.0,
            (0..6u8)
                .map(|i| classico(f32::from(i) * 0.5, 0.25, 0.6))
                .collect(),
        ),
        // Duas notas que descem (mi e la): acabou.
        (Tom::Fim, Estilo::Moderno) => (
            "Fim",
            0.6,
            vec![
                suave(&[659.25], 0.0, 0.18, 0.9),
                suave(&[440.0], 0.16, 0.32, 0.9),
            ],
        ),
        (Tom::Fim, Estilo::Classico) => (
            "Fim",
            1.0,
            [0.0, 0.35, 0.7]
                .into_iter()
                .map(|t| classico(t, 0.25, 0.6))
                .collect(),
        ),
        // Dois bipes curtos e baixos a cada 4 s.
        (Tom::Espera, Estilo::Moderno) => (
            "Chamada em espera",
            4.0,
            vec![
                suave(&[880.0], 0.0, 0.12, 0.35),
                suave(&[880.0], 0.25, 0.12, 0.35),
            ],
        ),
        (Tom::Espera, Estilo::Classico) => (
            "Chamada em espera",
            4.0,
            vec![classico(0.0, 0.1, 0.25), classico(0.25, 0.1, 0.25)],
        ),
    };
    Toque {
        id: "tom",
        nome,
        forte: false,
        periodo,
        notas,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::toque::amostra;

    const TODOS: [Tom; 4] = [Tom::Chamando, Tom::Ocupado, Tom::Fim, Tom::Espera];
    const ESTILOS: [Estilo; 2] = [Estilo::Moderno, Estilo::Classico];

    fn forca(t: &Toque) -> f32 {
        let n = 48_000u16;
        let mut soma = 0.0;
        for i in 0..n {
            let v = amostra(t, t.periodo * f32::from(i) / f32::from(n));
            soma += v * v;
        }
        (soma / f32::from(n)).sqrt()
    }

    #[test]
    fn todo_tom_soa_dentro_do_periodo_e_sem_passar_de_um() {
        for tom in TODOS {
            for estilo in ESTILOS {
                let t = toque(tom, estilo);
                assert!(fim_do_som(&t) <= t.periodo, "{tom:?} {estilo:?}");
                let mut maior = 0.0f32;
                for i in 0..48_000u32 {
                    #[allow(clippy::cast_precision_loss)]
                    let v = amostra(&t, t.periodo * i as f32 / 48_000.0);
                    assert!((-1.0..=1.0).contains(&v), "{tom:?} {estilo:?}: {v}");
                    maior = maior.max(v.abs());
                }
                assert!(maior > 0.2, "{tom:?} {estilo:?}: quase mudo ({maior})");
            }
        }
    }

    #[test]
    fn chamando_e_espera_repetem_e_os_outros_acabam_logo() {
        for estilo in ESTILOS {
            assert!(Tom::Chamando.repete() && Tom::Espera.repete());
            assert_eq!(Tom::Chamando.duracao(estilo), None);
            for tom in [Tom::Ocupado, Tom::Fim] {
                let d = tom.duracao(estilo).unwrap();
                assert!(d < Duration::from_secs(4), "{tom:?} {estilo:?}: {d:?}");
            }
        }
    }

    #[test]
    fn classicos_em_425_hz_no_ritmo_brasileiro() {
        let chamando = toque(Tom::Chamando, Estilo::Classico);
        assert!((chamando.periodo - 5.0).abs() < f32::EPSILON);
        assert_eq!(amostra(&chamando, 2.0), 0.0);
        // 425 Hz: 850 passagens por zero por segundo; de 0,1 a 0,9 s, 680.
        let mut passagens = 0;
        let mut antes = amostra(&chamando, 0.1);
        for i in 1..38_400u32 {
            #[allow(clippy::cast_precision_loss)]
            let v = amostra(&chamando, 0.1 + i as f32 / 48_000.0);
            if (v > 0.0) != (antes > 0.0) {
                passagens += 1;
            }
            antes = v;
        }
        assert!((678..=682).contains(&passagens), "{passagens}");
        let ocupado = toque(Tom::Ocupado, Estilo::Classico);
        assert!(amostra(&ocupado, 0.1).abs() > 0.0 || amostra(&ocupado, 0.101).abs() > 0.0);
        assert_eq!(amostra(&ocupado, 0.375), 0.0);
        assert!(amostra(&ocupado, 0.6).abs() > 0.0 || amostra(&ocupado, 0.601).abs() > 0.0);
    }

    #[test]
    fn a_espera_e_mais_baixa_que_o_chamando() {
        for estilo in ESTILOS {
            let pico = |t: &Toque| {
                (0..48_000u32)
                    .map(|i| {
                        #[allow(clippy::cast_precision_loss)]
                        let s = t.periodo * i as f32 / 48_000.0;
                        amostra(t, s).abs()
                    })
                    .fold(0.0, f32::max)
            };
            let espera = toque(Tom::Espera, estilo);
            let chamando = toque(Tom::Chamando, estilo);
            assert!(pico(&espera) < 0.6 * pico(&chamando), "{estilo:?}");
            assert!(forca(&espera) < forca(&chamando), "{estilo:?}");
        }
    }

    #[test]
    fn nomes_da_tela() {
        for tom in TODOS {
            let nome = match tom {
                Tom::Chamando => "chamando",
                Tom::Ocupado => "ocupado",
                Tom::Fim => "fim",
                Tom::Espera => "espera",
            };
            assert_eq!(Tom::pelo_nome(nome), Some(tom));
        }
        assert_eq!(Tom::pelo_nome("toque"), None);
    }
}
