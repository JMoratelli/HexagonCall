//! O toque de quem liga, tocado pelo app (e nao pela tela): assim ele sai no
//! alto-falante escolhido ou em todos ao mesmo tempo, e no volume que se quer.
//! Os toques sao sintetizados aqui, sem arquivo de som: notas repetidas a cada
//! `periodo`. Os discretos sao notas que sobem curto e caem suave; os fortes
//! (pedido de 27/11, para o callcenter) ficam cheios a nota inteira, com o
//! timbre aspero de uma onda quadrada, que se ouve numa sala com barulho.
//!
//! Duas opcoes separadas (pedido de 26/11): "tocar em todos os
//! alto-falantes" e "volume maximo". O maximo, no Linux, sobe a 100% e tira o
//! mudo das saidas que tocam enquanto toca, e devolve o volume de antes
//! quando para (pactl, do PipeWire ou do PulseAudio). No Windows, por
//! enquanto, so o volume cheio do proprio toque.

use crate::tom::{Estilo, Tom};
use crate::volta::com_prazo;
use crate::{ErroSom, configuracao_de_saida, saida, todas_as_saidas};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use std::f32::consts::TAU;
use std::sync::Arc;
use tracing::{debug, info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forma {
    /// Sobe em 15 ms e cai em curva ate zero no fim: os toques discretos.
    Sino,
    /// Cheia do comeco ao fim (sobe em 5 ms, sai nos ultimos 10 ms), com os
    /// harmonicos impares de uma onda quadrada: os toques fortes.
    Firme,
    /// Senoide pura e cheia (sobe e sai em 15 ms): os tons classicos de
    /// telefone (`crate::tom`).
    Plana,
}

#[derive(Debug, Clone)]
pub struct Nota {
    pub freqs: Vec<f32>,
    pub inicio: f32,
    pub dur: f32,
    pub vol: f32,
    pub forma: Forma,
}

#[derive(Debug, Clone)]
pub struct Toque {
    pub id: &'static str,
    pub nome: &'static str,
    /// Dos fortes, para ambiente com barulho (a tela mostra separado).
    pub forte: bool,
    pub periodo: f32,
    pub notas: Vec<Nota>,
}

fn nota(freqs: &[f32], inicio: f32, dur: f32, vol: f32) -> Nota {
    Nota {
        freqs: freqs.to_vec(),
        inicio,
        dur,
        vol,
        forma: Forma::Sino,
    }
}

fn firme(f: f32, inicio: f32, dur: f32) -> Nota {
    Nota {
        freqs: vec![f],
        inicio,
        dur,
        vol: 1.0,
        forma: Forma::Firme,
    }
}

/// Os toques de quem liga, os discretos antes dos fortes. O primeiro e o
/// padrao: o aprovado em 26/11.
pub fn toques() -> Vec<Toque> {
    // O "telefone antigo": a campainha batendo entre duas notas, 1 s sim, 1 s nao, duas vezes.
    let mut campainha = Vec::new();
    for rajada in [0.0f32, 2.0] {
        for i in 0..20u8 {
            let f = if i % 2 == 0 { 1000.0 } else { 1250.0 };
            campainha.push(nota(
                &[f, f * 2.01],
                rajada + f32::from(i) * 0.05,
                0.06,
                0.8,
            ));
        }
    }
    // O telefone de mesa de escritorio: duas rajadas de 0,4 s trinando entre duas notas.
    let mut recepcao = Vec::new();
    for rajada in [0.0f32, 0.6] {
        for i in 0..10u8 {
            let f = if i % 2 == 0 { 1300.0 } else { 1600.0 };
            recepcao.push(firme(f, rajada + f32::from(i) * 0.04, 0.04));
        }
    }
    vec![
        Toque {
            id: "colmeia",
            forte: false,
            nome: "Colmeia",
            periodo: 3.0,
            notas: vec![
                nota(&[660.0], 0.0, 0.24, 1.0),
                nota(&[880.0], 0.28, 0.24, 1.0),
            ],
        },
        Toque {
            id: "marimba",
            forte: false,
            nome: "Marimba",
            periodo: 2.6,
            notas: vec![
                nota(&[523.25, 1046.5], 0.0, 0.32, 0.9),
                nota(&[659.25, 1318.5], 0.14, 0.32, 0.9),
                nota(&[783.99, 1567.98], 0.28, 0.32, 0.9),
                nota(&[1046.5, 2093.0], 0.42, 0.45, 0.8),
            ],
        },
        Toque {
            id: "suave",
            forte: false,
            nome: "Suave",
            periodo: 4.0,
            notas: vec![
                nota(&[440.0, 554.37, 659.25], 0.0, 1.2, 0.9),
                nota(&[493.88, 622.25, 739.99], 1.3, 1.2, 0.9),
            ],
        },
        Toque {
            id: "digital",
            forte: false,
            nome: "Digital",
            periodo: 2.0,
            notas: vec![
                nota(&[1200.0], 0.0, 0.08, 0.7),
                nota(&[1200.0], 0.12, 0.08, 0.7),
                nota(&[1500.0], 0.24, 0.08, 0.7),
                nota(&[1500.0], 0.36, 0.08, 0.7),
            ],
        },
        Toque {
            id: "antigo",
            forte: false,
            nome: "Campainha",
            periodo: 6.0,
            notas: campainha,
        },
        Toque {
            id: "recepcao",
            forte: true,
            nome: "Recepção",
            periodo: 2.6,
            notas: recepcao,
        },
        Toque {
            id: "alerta",
            forte: true,
            nome: "Alerta",
            periodo: 1.2,
            notas: (0..3u8)
                .map(|i| firme(1000.0, f32::from(i) * 0.2, 0.12))
                .collect(),
        },
        Toque {
            id: "insistente",
            forte: true,
            nome: "Insistente",
            periodo: 2.2,
            notas: (0..8u8)
                .map(|i| {
                    let f = if i % 2 == 0 { 880.0 } else { 1175.0 };
                    firme(f, f32::from(i) * 0.2, 0.2)
                })
                .collect(),
        },
    ]
}

pub fn toque(id: &str) -> Toque {
    let todos = toques();
    let padrao = todos.first().cloned();
    todos
        .into_iter()
        .find(|t| t.id == id)
        .or(padrao)
        .unwrap_or(Toque {
            id: "silencio",
            forte: false,
            nome: "Silencio",
            periodo: 1.0,
            notas: Vec::new(),
        })
}

/// O valor do toque no instante `t` (segundos desde que comecou), de -1 a 1.
pub fn amostra(toque: &Toque, t: f32) -> f32 {
    let t = t.rem_euclid(toque.periodo.max(0.01));
    let mut soma = 0.0;
    for n in &toque.notas {
        let dt = t - n.inicio;
        if dt < 0.0 || dt > n.dur {
            continue;
        }
        // Sem estalo no comeco nem no corte; o sino cai em curva, e bipe curto
        // continua audivel.
        let envelope = match n.forma {
            Forma::Sino => {
                let queda = 1.0 - dt / n.dur;
                (dt / 0.015).min(1.0) * queda * queda
            }
            Forma::Firme => (dt / 0.005).min(1.0).min((n.dur - dt) / 0.01),
            Forma::Plana => (dt / 0.015).min(1.0).min((n.dur - dt) / 0.015),
        };
        let peso = n.vol / n.freqs.len().max(1) as f32;
        for f in &n.freqs {
            let x = TAU * f * dt;
            let onda = match n.forma {
                Forma::Sino | Forma::Plana => x.sin(),
                // A quadrada ate o 5o harmonico chega a 0,93: o 1,05 a leva a 0,98, sem cortar.
                Forma::Firme => 1.05 * (x.sin() + (3.0 * x).sin() / 3.0 + (5.0 * x).sin() / 5.0),
            };
            soma += peso * envelope * onda;
        }
    }
    soma.clamp(-1.0, 1.0)
}

/// Onde tocar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Onde {
    /// Um alto-falante (o id da lista; None e o padrao do sistema).
    Um(Option<String>),
    /// Todas as saidas.
    Todas,
}

/// Toca enquanto existir. Ao sair (atendeu, desligaram), devolve o volume.
pub struct Tocador {
    _fluxos: Vec<cpal::Stream>,
    volumes: Vec<volume::Antes>,
}

impl Tocador {
    /// `intensidade` de 0 a 1 (o volume do toque nas preferencias); com
    /// `maximo`, o toque vai cheio e as saidas sobem a 100% enquanto toca.
    pub fn toca(id: &str, onde: &Onde, intensidade: f32, maximo: bool) -> Result<Self, ErroSom> {
        let (id, onde) = (id.to_string(), onde.clone());
        com_prazo(move || Self::abre(&id, &onde, intensidade, maximo))
    }

    fn abre(id: &str, onde: &Onde, intensidade: f32, maximo: bool) -> Result<Self, ErroSom> {
        let toque = Arc::new(toque(id));
        let (dispositivos, saidas) = match onde {
            Onde::Um(d) => (
                vec![saida(d.as_deref())?],
                volume::nome_da_saida(d.as_deref()),
            ),
            Onde::Todas => (todas_as_saidas(), volume::todas()),
        };
        let (amplitude, volumes) = if maximo {
            (0.9, volume::sobe(&saidas))
        } else {
            (intensidade.clamp(0.0, 1.0), Vec::new())
        };
        let mut fluxos = Vec::new();
        for d in &dispositivos {
            match abre(d, Arc::clone(&toque), amplitude, true) {
                Ok(f) => fluxos.push(f),
                Err(e) => debug!("toque: uma saida nao abriu: {e}"),
            }
        }
        if fluxos.is_empty() {
            volume::devolve(&volumes);
            return Err(ErroSom::SemDispositivo("alto-falante"));
        }
        info!(toque = id, saidas = fluxos.len(), "tocando");
        Ok(Self {
            _fluxos: fluxos,
            volumes,
        })
    }

    /// Um tom da ligacao (`crate::tom`) na saida da voz (None: a padrao), no
    /// volume dele e sem mexer no volume do sistema. O que toca uma vez fica
    /// em silencio no fim, ate largarem o tocador.
    pub fn tom(tom: Tom, estilo: Estilo, saida_da_voz: Option<&str>) -> Result<Self, ErroSom> {
        let saida_da_voz = saida_da_voz.map(str::to_string);
        com_prazo(move || Self::abre_tom(tom, estilo, saida_da_voz.as_deref()))
    }

    fn abre_tom(tom: Tom, estilo: Estilo, saida_da_voz: Option<&str>) -> Result<Self, ErroSom> {
        let d = saida(saida_da_voz)?;
        let fluxo = abre(
            &d,
            Arc::new(crate::tom::toque(tom, estilo)),
            crate::tom::AMPLITUDE,
            tom.repete(),
        )?;
        info!(?tom, ?estilo, "tom");
        Ok(Self {
            _fluxos: vec![fluxo],
            volumes: Vec::new(),
        })
    }
}

impl Drop for Tocador {
    fn drop(&mut self) {
        volume::devolve(&self.volumes);
    }
}

fn abre(
    d: &cpal::Device,
    toque: Arc<Toque>,
    amplitude: f32,
    repete: bool,
) -> Result<cpal::Stream, ErroSom> {
    let config = configuracao_de_saida(d)?;
    let formato = d.default_output_config()?.sample_format();
    let fluxo = match formato {
        SampleFormat::F32 => fluxo::<f32>(d, config, toque, amplitude, repete)?,
        SampleFormat::I16 => fluxo::<i16>(d, config, toque, amplitude, repete)?,
        SampleFormat::I32 => fluxo::<i32>(d, config, toque, amplitude, repete)?,
        SampleFormat::U16 => fluxo::<u16>(d, config, toque, amplitude, repete)?,
        outro => return Err(ErroSom::Formato(outro.to_string())),
    };
    fluxo.play()?;
    Ok(fluxo)
}

fn fluxo<T>(
    d: &cpal::Device,
    config: StreamConfig,
    toque: Arc<Toque>,
    amplitude: f32,
    repete: bool,
) -> Result<cpal::Stream, ErroSom>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let canais = usize::from(config.channels.max(1));
    #[allow(clippy::cast_precision_loss)]
    let passo = 1.0 / config.sample_rate.max(1) as f32;
    let periodo = toque.periodo.max(0.01);
    let mut t = 0.0f32;
    Ok(d.build_output_stream(
        config,
        move |dados: &mut [T], _: &cpal::OutputCallbackInfo| {
            for quadro in dados.chunks_exact_mut(canais) {
                let v = if t < periodo {
                    amplitude * amostra(&toque, t)
                } else {
                    0.0
                };
                quadro.fill(T::from_sample(v));
                // Volta no fim de cada periodo (o tempo nao cresce sem limite),
                // ou para no fim, no que toca uma vez.
                t = if repete {
                    (t + passo).rem_euclid(periodo)
                } else {
                    (t + passo).min(periodo)
                };
            }
        },
        |e| warn!("toque: {e}"),
        None,
    )?)
}

/// O volume de cada saida no "maximo": sobe, guarda o de antes e devolve.
mod volume {
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Antes {
        pub saida: String,
        pub volume: String,
        pub mudo: bool,
    }

    use crate::pactl::{esta_mudo, nome, porcentagem, roda as pactl};

    /// O nome da saida para o pactl: o id do PulseAudio sem o prefixo, ou a
    /// saida padrao. Um id do ALSA cru nao tem como mexer no volume.
    pub fn nome_da_saida(id: Option<&str>) -> Vec<String> {
        nome(id, "@DEFAULT_SINK@").into_iter().collect()
    }

    pub fn todas() -> Vec<String> {
        pactl(&["list", "short", "sinks"])
            .map(|lista| {
                lista
                    .lines()
                    .filter_map(|l| l.split('\t').nth(1))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn sobe(saidas: &[String]) -> Vec<Antes> {
        let mut antes = Vec::new();
        for nome in saidas.iter().map(String::as_str) {
            let volume = pactl(&["get-sink-volume", nome]).and_then(|v| porcentagem(&v));
            let mudo = pactl(&["get-sink-mute", nome]).is_some_and(|m| esta_mudo(&m));
            if let Some(volume) = volume {
                antes.push(Antes {
                    saida: nome.to_string(),
                    volume,
                    mudo,
                });
                let _ = pactl(&["set-sink-volume", nome, "100%"]);
                let _ = pactl(&["set-sink-mute", nome, "0"]);
            }
        }
        antes
    }

    pub fn devolve(antes: &[Antes]) {
        for a in antes {
            let _ = pactl(&["set-sink-volume", &a.saida, &a.volume]);
            let _ = pactl(&["set-sink-mute", &a.saida, if a.mudo { "1" } else { "0" }]);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn todo_toque_fica_entre_menos_um_e_um_e_se_repete() {
        for t in toques() {
            let mut maior = 0.0f32;
            for i in 0..48_000 {
                #[allow(clippy::cast_precision_loss)]
                let s = i as f32 / 8000.0;
                let v = amostra(&t, s);
                assert!((-1.0..=1.0).contains(&v), "{}: {v}", t.id);
                maior = maior.max(v.abs());
                let depois = amostra(&t, s + t.periodo);
                // f32: somar o periodo erra uns us, que nas notas agudas viram centesimos.
                assert!((v - depois).abs() < 0.05, "{}: nao se repete em {s}", t.id);
            }
            assert!(maior > 0.2, "{}: quase mudo ({maior})", t.id);
        }
    }

    /// A forca de um periodo inteiro (raiz da media dos quadrados).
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
    fn os_fortes_vem_depois_e_soam_bem_mais_que_os_discretos() {
        let todos = toques();
        let primeiro_forte = todos.iter().position(|t| t.forte).unwrap();
        assert!(todos[primeiro_forte..].iter().all(|t| t.forte));
        assert_eq!(todos.len() - primeiro_forte, 3);
        let discretos = todos[..primeiro_forte]
            .iter()
            .map(forca)
            .fold(0.0, f32::max);
        for t in &todos[primeiro_forte..] {
            let f = forca(t);
            assert!(f > 2.0 * discretos, "{}: {f} contra {discretos}", t.id);
        }
    }

    #[test]
    fn colmeia_e_o_padrao_e_tem_pausa() {
        assert_eq!(toques()[0].id, "colmeia");
        assert_eq!(toque("nao-existe").id, "colmeia");
        let t = toque("colmeia");
        // Entre as notas e o proximo periodo, silencio.
        assert_eq!(amostra(&t, 1.5), 0.0);
        assert!(amostra(&t, 0.05).abs() > 0.0);
    }

    #[test]
    fn nome_da_saida_para_o_pactl() {
        assert_eq!(
            volume::nome_da_saida(None),
            vec!["@DEFAULT_SINK@".to_string()]
        );
        assert_eq!(
            volume::nome_da_saida(Some("pulseaudio:alsa_output.usb-x.analog-stereo")),
            vec!["alsa_output.usb-x.analog-stereo".to_string()]
        );
        assert!(volume::nome_da_saida(Some("alsa:sysdefault:CARD=X")).is_empty());
    }
}
