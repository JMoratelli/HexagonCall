//! O volume da voz da ligacao, de 50% a 300% (pedido de 16/12: quem tem um
//! headset baixo, com o volume do sistema ja no maximo). Abaixo de 100% e so
//! o ganho. Acima, um limitador de pico segura o que passaria do teto: a voz
//! baixa sobe inteira e a alta para no teto, em vez de estourar (o "volume
//! acima de 100%" do Discord, ate 200%, e o "amplificar" do Plasma e do GNOME,
//! ate 150%, sao a mesma ideia; aqui vai a 300% porque o G.711 chega baixo).
//!
//! Em 100% a voz sai exatamente como antes, amostra por amostra. O volume e
//! compartilhado (`Volume`): a tela muda e o alto-falante da ligacao em
//! andamento ouve na hora, sem estalo (o ganho anda ate o novo em uns 20 ms).

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

pub const PADRAO: u32 = 100;
pub const MINIMO: u32 = 50;
pub const MAXIMO: u32 = 300;

/// O limitador nao deixa passar disto (-1 dBFS): a conversao de taxa e o
/// formato da placa ainda tem folga.
const TETO: f32 = 0.89;
/// O ganho anda ate o novo volume nesse tempo (constante de tempo).
const RAMPA_S: f32 = 0.02;
/// Depois de um pico, o limitador solta nesse tempo.
const SOLTURA_S: f32 = 0.1;

/// O volume da voz em porcento, entre `MINIMO` e `MAXIMO`, lido pelo
/// alto-falante a cada quadro.
#[derive(Clone, Debug)]
pub struct Volume(Arc<AtomicU32>);

impl Default for Volume {
    fn default() -> Self {
        Self::novo(PADRAO)
    }
}

impl Volume {
    pub fn novo(por_cento: u32) -> Self {
        Self(Arc::new(AtomicU32::new(por_cento.clamp(MINIMO, MAXIMO))))
    }

    pub fn muda(&self, por_cento: u32) {
        self.0
            .store(por_cento.clamp(MINIMO, MAXIMO), Ordering::Relaxed);
    }

    pub fn por_cento(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}

/// O ganho e o limitador de um alto-falante, na taxa da placa.
pub struct Reforco {
    volume: Volume,
    ganho: f32,
    /// O pico do que sai, com soltura lenta: o que o limitador olha.
    pico: f32,
    passo: f32,
    soltura: f32,
    saida: Vec<f32>,
}

impl Reforco {
    pub fn novo(volume: Volume, taxa: u32) -> Self {
        #[allow(clippy::cast_precision_loss)]
        let taxa = taxa.max(1) as f32;
        let ganho = alvo(&volume);
        Self {
            volume,
            ganho,
            pico: 0.0,
            passo: 1.0 - (-1.0 / (RAMPA_S * taxa)).exp(),
            soltura: (-1.0 / (SOLTURA_S * taxa)).exp(),
            saida: Vec::new(),
        }
    }

    /// O que vai tocar, no volume escolhido; o mesmo tanto de amostras.
    pub fn processa<'a>(&'a mut self, amostras: &'a [f32]) -> &'a [f32] {
        let alvo = alvo(&self.volume);
        #[allow(clippy::float_cmp)]
        if alvo == 1.0 && self.ganho == 1.0 {
            self.pico = 0.0;
            return amostras;
        }
        self.saida.clear();
        for &x in amostras {
            // Perto do alvo o passo fica menor que a precisao do f32 e o
            // ganho parava a 1e-4 dele (a 96 kHz, nunca voltava ao 1.0 exato
            // do atalho): quando o passo nao muda nada, chegou.
            let novo = self.ganho + (alvo - self.ganho) * self.passo;
            #[allow(clippy::float_cmp)]
            let parou = novo == self.ganho;
            self.ganho = if parou || (alvo - novo).abs() < 1e-4 {
                alvo
            } else {
                novo
            };
            let y = x * self.ganho;
            self.pico = y.abs().max(self.pico * self.soltura);
            // Silencio longo: o pico caindo para sempre viraria subnormal.
            if self.pico < 1e-9 {
                self.pico = 0.0;
            }
            // So corta o que o ganho acrescentou: nunca fica mais baixo que o
            // original, que ja cabia (o 1/ganho), e abaixo de 100% nao mexe.
            let corte = if self.pico > TETO {
                (TETO / self.pico).max(1.0 / self.ganho.max(1.0)).min(1.0)
            } else {
                1.0
            };
            self.saida.push(y * corte);
        }
        &self.saida
    }
}

fn alvo(volume: &Volume) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let v = volume.por_cento() as f32;
    v / 100.0
}

#[cfg(test)]
#[allow(clippy::cast_precision_loss, clippy::float_cmp)]
mod testes {
    use super::*;

    const TAXA: u32 = 48_000;

    /// Um seno de `amplitude`, `ms` milissegundos a 48 kHz.
    fn seno(amplitude: f32, ms: usize) -> Vec<f32> {
        (0..48 * ms)
            .map(|i| amplitude * (std::f32::consts::TAU * 440.0 * i as f32 / 48_000.0).sin())
            .collect()
    }

    fn pico(a: &[f32]) -> f32 {
        a.iter().fold(0.0, |m, x| m.max(x.abs()))
    }

    /// Passa em quadros de 20 ms, como o alto-falante recebe.
    fn toca(r: &mut Reforco, entrada: &[f32]) -> Vec<f32> {
        entrada
            .chunks(960)
            .flat_map(|q| r.processa(q).to_vec())
            .collect()
    }

    #[test]
    fn em_100_sai_igual_amostra_por_amostra() {
        let mut r = Reforco::novo(Volume::default(), TAXA);
        let entrada = seno(0.99, 200);
        assert_eq!(toca(&mut r, &entrada), entrada);
    }

    #[test]
    fn a_voz_baixa_sobe_inteira() {
        let mut r = Reforco::novo(Volume::novo(300), TAXA);
        let entrada = seno(0.1, 200);
        let saida = toca(&mut r, &entrada);
        let fim = saida.get(4800..).unwrap_or_default();
        let esperado = pico(entrada.get(4800..).unwrap_or_default()) * 3.0;
        assert!(
            (pico(fim) - esperado).abs() < 1e-3,
            "{} != {esperado}",
            pico(fim)
        );
    }

    #[test]
    fn a_voz_alta_para_no_teto_sem_ficar_mais_baixa_que_a_original() {
        let mut r = Reforco::novo(Volume::novo(300), TAXA);
        let entrada = seno(0.6, 500);
        let saida = toca(&mut r, &entrada);
        assert!(pico(&saida) <= TETO + 1e-6, "estourou: {}", pico(&saida));
        for (s, e) in saida.iter().zip(&entrada) {
            assert!(s.abs() + 1e-6 >= e.abs(), "{s} ficou abaixo de {e}");
        }
        // O que ja passava do teto continua como veio (nunca estoura o 1.0).
        let mut r = Reforco::novo(Volume::novo(200), TAXA);
        let alta = seno(0.99, 200);
        let saida = toca(&mut r, &alta);
        assert!(pico(&saida) <= 0.99 + 1e-6);
        assert!(pico(&saida) >= 0.98);
    }

    #[test]
    fn abaixo_de_100_so_abaixa() {
        let mut r = Reforco::novo(Volume::novo(50), TAXA);
        let entrada = seno(0.99, 200);
        let saida = toca(&mut r, &entrada);
        for (s, e) in saida.iter().zip(&entrada) {
            assert!((s - e * 0.5).abs() < 1e-6);
        }
    }

    #[test]
    fn mudar_no_meio_anda_sem_salto_e_volta_a_sair_igual() {
        let volume = Volume::default();
        let mut r = Reforco::novo(volume.clone(), TAXA);
        let silencio = vec![0.0; 960];
        let um = vec![0.25; 960];
        // Nada de saltar de uma amostra para a outra, nem na virada do quadro.
        let sem_salto = |antes: f32, quadro: &[f32]| {
            let mut a = antes;
            for &b in quadro {
                assert!((b - a).abs() < 0.01, "salto de {a} para {b}");
                a = b;
            }
        };
        assert_eq!(r.processa(&um), um.as_slice());
        volume.muda(300);
        sem_salto(0.25, r.processa(&um));
        for _ in 0..10 {
            r.processa(&silencio);
        }
        assert!(r.processa(&um).iter().all(|&s| (s - 0.75).abs() < 1e-3));
        // A volta a 100% tambem desce aos poucos.
        volume.muda(100);
        sem_salto(0.75, r.processa(&um));
        for _ in 0..10 {
            r.processa(&silencio);
        }
        assert_eq!(r.processa(&um), um.as_slice(), "de volta a 100, igual");
    }

    /// Revisao de 16/12: a rampa parava a 1e-4 do alvo (o passo menor que a
    /// precisao do f32), e a 88,2 kHz ou mais a volta a 100% nunca saia igual.
    #[test]
    fn a_rampa_chega_exatamente_ao_alvo_em_toda_taxa() {
        for taxa in [8_000, 44_100, 48_000, 88_200, 96_000, 192_000, 384_000] {
            for (de, para) in [(300, 100), (150, 100), (50, 100), (100, 300), (100, 250)] {
                let volume = Volume::novo(de);
                let mut r = Reforco::novo(volume.clone(), taxa);
                let n = usize::try_from(taxa / 50).unwrap();
                let quadro = vec![0.25; n];
                volume.muda(para);
                for _ in 0..100 {
                    r.processa(&quadro);
                }
                let esperado = 0.25 * para as f32 / 100.0;
                let saida = r.processa(&quadro);
                assert!(
                    saida.iter().all(|&s| s == esperado),
                    "{taxa} Hz, {de}% -> {para}%: {:?} != {esperado}",
                    saida.first()
                );
            }
        }
    }

    #[test]
    fn o_volume_fica_entre_50_e_300() {
        assert_eq!(Volume::novo(0).por_cento(), MINIMO);
        assert_eq!(Volume::novo(1000).por_cento(), MAXIMO);
        let v = Volume::default();
        v.muda(u32::MAX);
        assert_eq!(v.por_cento(), MAXIMO);
    }
}
