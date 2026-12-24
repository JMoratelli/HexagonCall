//! Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli).
//! Licenca GNU GPL 3 ou posterior.
//!
//! O som do computador para o telefone: o microfone vira uma `Fonte` do motor
//! e o alto-falante um `Destino`. Por baixo, o cpal: no Linux, o PipeWire (ou
//! o PulseAudio) pelo protocolo do PulseAudio, com o ALSA de reserva quando
//! nao ha servidor; WASAPI no Windows. Pelo ALSA direto, uma placa que o
//! PipeWire esta usando responde "ocupada", e os nomes sao os dos plugins; pelo
//! PulseAudio, cada saida e entrada aparece com o nome que o sistema mostra.
//!
//! A placa trabalha no ritmo dela, numa thread de audio que nao pode esperar
//! por nada; o motor trabalha de 20 em 20 ms. Entre os dois, uma fila sem
//! trava (rtrb) e a `conversao` de taxa. Os dois relogios nunca andam iguais:
//! cada lado segura uma folga pequena e joga fora o que passa dela, para o
//! atraso nao crescer ao longo da ligacao.

mod consulta;
pub mod conversao;
pub mod diagnostico;
pub mod eco;
pub mod gravacao;
mod pactl;
pub mod reforco;
pub mod tom;
pub mod toque;
mod volta;

use conversao::{DoTelefone, ParaTelefone};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
use eco::{Clareza, Limpador, Limpeza, Referencia};
use motor::midia::{Destino, Fonte, Quadro};
use reforco::{Reforco, Volume};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use thiserror::Error;
use tracing::{debug, info, warn};
use volta::{Aberto, DeNovo, Sinais, Volta, com_prazo};

#[derive(Debug, Error)]
pub enum ErroSom {
    #[error("nenhum {0} no sistema")]
    SemDispositivo(&'static str),
    #[error("dispositivo de som nao encontrado: {0}")]
    NaoAchei(String),
    #[error("formato de som nao suportado: {0}")]
    Formato(String),
    #[error("som: {0}")]
    Cpal(#[from] cpal::Error),
    #[error("conversao de taxa: {0}")]
    Conversao(String),
    #[error("o sistema de som não respondeu")]
    Prazo,
    #[error("a abertura do som foi interrompida")]
    Interrompido,
}

/// Um microfone ou alto-falante, para a lista das configuracoes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispositivo {
    /// O que se passa para abrir (`alsa:...`, `wasapi:...`).
    pub id: String,
    pub nome: String,
    pub padrao: bool,
}

pub fn microfones() -> Result<Vec<Dispositivo>, ErroSom> {
    com_prazo(|| lista(Sentido::Entrada))
}

pub fn alto_falantes() -> Result<Vec<Dispositivo>, ErroSom> {
    com_prazo(|| lista(Sentido::Saida))
}

#[derive(Clone, Copy)]
enum Sentido {
    Entrada,
    Saida,
}

fn lista(sentido: Sentido) -> Result<Vec<Dispositivo>, ErroSom> {
    let host = consulta::host();
    let (padrao, dispositivos) = match sentido {
        Sentido::Entrada => (host.default_input_device(), host.input_devices()?),
        Sentido::Saida => (host.default_output_device(), host.output_devices()?),
    };
    let padrao = padrao.and_then(|d| d.id().ok());
    Ok(dispositivos
        .filter_map(|d| {
            let id = d.id().ok()?;
            // O "monitor" de uma saida (o que ela toca) nao e microfone.
            if id.to_string().ends_with(".monitor") {
                return None;
            }
            let nome = d
                .description()
                .map_or_else(|_| id.to_string(), |x| x.name().to_string());
            Some(Dispositivo {
                padrao: padrao.as_ref() == Some(&id),
                id: id.to_string(),
                nome,
            })
        })
        .collect())
}

/// O dispositivo pelo id da lista, ou o padrao do sistema. Um id que sumiu
/// (headset desligado, outro host) cai no padrao: ligacao com som vale mais
/// que ligacao que nao sai.
fn escolhe(id: Option<&str>, sentido: Sentido) -> Result<cpal::Device, ErroSom> {
    escolhe_em(&cpal::default_host(), id, sentido, false)
}

/// Para reabrir (`volta`), na conexao das consultas: a propria ficaria presa a
/// cada tentativa que nao chega a abrir som (consulta.rs).
fn escolhe_de_novo(
    id: Option<&str>,
    sentido: Sentido,
    como: DeNovo,
) -> Result<cpal::Device, ErroSom> {
    let host = consulta::host();
    if host.id() != como.host {
        return Err(ErroSom::NaoAchei(como.host.to_string()));
    }
    escolhe_em(&host, id, sentido, como.exato)
}

fn escolhe_em(
    host: &cpal::Host,
    id: Option<&str>,
    sentido: Sentido,
    exato: bool,
) -> Result<cpal::Device, ErroSom> {
    if let Some(id) = id {
        let achado = id.parse().ok().and_then(|chave| host.device_by_id(&chave));
        match achado {
            Some(d) => return Ok(d),
            None if exato => return Err(ErroSom::NaoAchei(id.to_string())),
            None => warn!(id, "dispositivo nao encontrado: vai o padrao do sistema"),
        }
    }
    match sentido {
        Sentido::Entrada => host
            .default_input_device()
            .ok_or(ErroSom::SemDispositivo("microfone")),
        Sentido::Saida => host
            .default_output_device()
            .ok_or(ErroSom::SemDispositivo("alto-falante")),
    }
}

/// A configuracao padrao da placa, com buffer de 20 ms no PulseAudio: o
/// padrao do servidor para tocar chega a 2 s, o que numa ligacao e eco de si
/// mesmo. No ALSA e no WASAPI fica o que o dispositivo escolhe.
fn configuracao(
    dispositivo: &cpal::Device,
    suportado: cpal::SupportedStreamConfig,
) -> StreamConfig {
    let taxa = suportado.sample_rate();
    let mut config: StreamConfig = suportado.into();
    let pulse = dispositivo
        .id()
        .is_ok_and(|id| id.to_string().starts_with("pulseaudio:"));
    if pulse {
        config.buffer_size = BufferSize::Fixed(taxa / 50);
    }
    config
}

/// Os dispositivos de saida, para tocar em todos.
pub(crate) fn todas_as_saidas() -> Vec<cpal::Device> {
    cpal::default_host()
        .output_devices()
        .map(Iterator::collect)
        .unwrap_or_default()
}

pub(crate) fn saida(id: Option<&str>) -> Result<cpal::Device, ErroSom> {
    escolhe(id, Sentido::Saida)
}

pub(crate) fn configuracao_de_saida(d: &cpal::Device) -> Result<StreamConfig, ErroSom> {
    Ok(configuracao(d, d.default_output_config()?))
}

fn amostras_em(taxa: u32, ms: u32) -> usize {
    usize::try_from(u64::from(taxa) * u64::from(ms) / 1000).unwrap_or(4800)
}

fn nome_de(d: &cpal::Device) -> String {
    d.description()
        .map_or_else(|_| "?".into(), |x| x.name().to_string())
}

/// O microfone da ligacao. Se o som cair no meio dela, volta sozinho
/// (`volta`); ate la, vai silencio.
pub struct Microfone {
    aberto: Option<MicrofoneAberto>,
    volta: Volta<MicrofoneAberto>,
    silencio: Arc<AtomicU32>,
}

/// A thread de audio poe as amostras (ja em mono) na fila, e o motor tira um
/// quadro de 20 ms por vez.
struct MicrofoneAberto {
    _fluxo: cpal::Stream,
    host: cpal::HostId,
    sinais: Sinais,
    fila: Consumer<f32>,
    conversor: ParaTelefone,
    entrada: Vec<f32>,
    /// Sem folga (comeco, ou a placa atrasou): manda silencio ate juntar.
    enchendo: bool,
    folga: usize,
    folga_maxima: usize,
    /// O eco e o ruido (eco.rs); None sem nada a limpar.
    limpador: Option<Limpador>,
}

/// Ha quanto tempo o microfone so manda silencio absoluto (zeros): o que um
/// headset faz com a haste levantada ou mudo no proprio fio, e o que a placa
/// entrega quando nao chega nada. A janela avisa "nao te ouco".
#[derive(Clone, Default)]
pub struct Medidor(Arc<AtomicU32>);

impl Medidor {
    pub fn segundos_em_silencio(&self) -> u32 {
        self.0.load(Ordering::Relaxed) / 50
    }
}

impl Microfone {
    pub fn medidor(&self) -> Medidor {
        Medidor(Arc::clone(&self.silencio))
    }

    /// `id` da lista de `microfones()`; `None` e o padrao do sistema. Sem
    /// limpeza (o teste do microfone mede o que ele capta de verdade).
    pub fn abre(id: Option<&str>) -> Result<Self, ErroSom> {
        Self::abre_limpo(id, Limpeza::NADA, None)
    }

    /// O microfone da ligacao: tira o eco com a `referencia` do alto-falante
    /// da mesma ligacao e o ruido, como a `limpeza` mandar.
    pub fn abre_limpo(
        id: Option<&str>,
        limpeza: Limpeza,
        referencia: Option<&Referencia>,
    ) -> Result<Self, ErroSom> {
        let id = id.map(str::to_string);
        let referencia = referencia.cloned();
        let abre = move |como: Option<DeNovo>| {
            MicrofoneAberto::abre(id.as_deref(), limpeza, referencia.as_ref(), como)
        };
        let primeiro = abre.clone();
        let aberto = com_prazo(move || primeiro(None))?;
        Ok(Self {
            volta: Volta::nova(&aberto, move |como| abre(Some(como))),
            aberto: Some(aberto),
            silencio: Arc::default(),
        })
    }
}

impl Aberto for MicrofoneAberto {
    const NOME: &'static str = "microfone";

    fn sinais(&self) -> &Sinais {
        &self.sinais
    }

    fn host(&self) -> cpal::HostId {
        self.host
    }
}

impl MicrofoneAberto {
    fn abre(
        id: Option<&str>,
        limpeza: Limpeza,
        referencia: Option<&Referencia>,
        como: Option<DeNovo>,
    ) -> Result<Self, ErroSom> {
        let dispositivo = match como {
            None => escolhe(id, Sentido::Entrada)?,
            Some(como) => escolhe_de_novo(id, Sentido::Entrada, como)?,
        };
        let host = dispositivo.id()?.host();
        let suportado = dispositivo.default_input_config()?;
        let taxa = suportado.sample_rate();
        let canais = usize::from(suportado.channels().max(1));
        let formato = suportado.sample_format();
        let config = configuracao(&dispositivo, suportado);
        // Meio segundo de fila: so enche se o motor parar de ler.
        let (produtor, fila) = RingBuffer::new(amostras_em(taxa, 500));
        let sinais = Sinais::default();
        let fluxo = match formato {
            SampleFormat::F32 => captura::<f32>(&dispositivo, config, canais, produtor, &sinais)?,
            SampleFormat::I16 => captura::<i16>(&dispositivo, config, canais, produtor, &sinais)?,
            SampleFormat::I32 => captura::<i32>(&dispositivo, config, canais, produtor, &sinais)?,
            SampleFormat::U16 => captura::<u16>(&dispositivo, config, canais, produtor, &sinais)?,
            outro => return Err(ErroSom::Formato(outro.to_string())),
        };
        fluxo.play()?;
        info!(nome = nome_de(&dispositivo), taxa, canais, %formato, "microfone aberto");
        Ok(Self {
            _fluxo: fluxo,
            host,
            sinais,
            fila,
            conversor: ParaTelefone::novo(taxa)?,
            entrada: Vec::new(),
            enchendo: true,
            folga: amostras_em(taxa, 40),
            folga_maxima: amostras_em(taxa, 120),
            limpador: Limpador::novo(taxa, limpeza, referencia.cloned()),
        })
    }
}

fn captura<T>(
    dispositivo: &cpal::Device,
    config: StreamConfig,
    canais: usize,
    mut fila: Producer<f32>,
    sinais: &Sinais,
) -> Result<cpal::Stream, ErroSom>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let peso = 1.0 / f32::from(u16::try_from(canais).unwrap_or(1));
    let (andou, falhou) = (sinais.clone(), sinais.clone());
    let fluxo = dispositivo.build_input_stream(
        config,
        move |dados: &[T], _: &cpal::InputCallbackInfo| {
            andou.bate();
            for quadro in dados.chunks_exact(canais) {
                let soma: f32 = quadro.iter().map(|s| f32::from_sample(*s)).sum();
                // Fila cheia: o motor parou de ler (a ligacao acabou); perde.
                let _ = fila.push(soma * peso);
            }
        },
        move |e| falhou.erro("microfone", &e),
        None,
    )?;
    Ok(fluxo)
}

impl Fonte for Microfone {
    fn le(&mut self, quadro: &mut Quadro) -> bool {
        self.volta.cuida(&mut self.aberto);
        match self.aberto.as_mut() {
            Some(aberto) => aberto.le(quadro),
            None => quadro.fill(0),
        }
        // Um bit de diferenca e o arredondamento da conversao, nao som.
        if quadro.iter().all(|a| a.unsigned_abs() <= 1) {
            self.silencio.fetch_add(1, Ordering::Relaxed);
        } else {
            self.silencio.store(0, Ordering::Relaxed);
        }
        true
    }
}

impl MicrofoneAberto {
    fn le(&mut self, quadro: &mut Quadro) {
        let precisa = self.conversor.precisa();
        let tem = self.fila.slots();
        if tem > precisa + self.folga_maxima {
            // A placa anda mais rapido que o relogio do motor: joga fora o
            // mais velho em vez de deixar o atraso crescer.
            let fora = tem - precisa - self.folga;
            if let Ok(velho) = self.fila.read_chunk(fora) {
                velho.commit_all();
                // A referencia do eco perde o mesmo tempo, no mesmo ponto.
                if let Some(l) = self.limpador.as_mut() {
                    l.descarta(fora);
                }
            }
        }
        let tem = self.fila.slots();
        if (self.enchendo && tem < precisa + self.folga) || tem < precisa {
            self.enchendo = true;
            quadro.fill(0);
            return;
        }
        self.enchendo = false;
        self.entrada.resize(precisa, 0.0);
        let lido = self.fila.pop_entire_slice(&mut self.entrada);
        if lido.is_ok()
            && let Some(l) = self.limpador.as_mut()
        {
            l.processa(&mut self.entrada);
        }
        if lido.is_err() || self.conversor.converte(&self.entrada, quadro).is_err() {
            debug!("microfone: quadro perdido na conversao");
            quadro.fill(0);
        }
    }
}

/// O alto-falante da ligacao. Se o som cair no meio dela, volta sozinho
/// (`volta`); ate la, o que chega se perde.
pub struct AltoFalante {
    aberto: Option<AltoFalanteAberto>,
    volta: Volta<AltoFalanteAberto>,
    /// O volume da voz, de 50% a 300% (reforco.rs); None fica como chega.
    volume: Option<Volume>,
}

/// O motor entrega um quadro de 20 ms por vez, e a thread de audio tira da
/// fila no ritmo da placa (silencio se faltar).
struct AltoFalanteAberto {
    _fluxo: cpal::Stream,
    host: cpal::HostId,
    sinais: Sinais,
    fila: Producer<f32>,
    conversor: DoTelefone,
    capacidade: usize,
    folga_maxima: usize,
    /// A voz mais nitida (eco.rs); None desligada.
    clareza: Option<Clareza>,
    taxa: u32,
    reforco: Option<Reforco>,
}

impl AltoFalante {
    /// `id` da lista de `alto_falantes()`; `None` e o padrao do sistema. Sem
    /// limpeza.
    pub fn abre(id: Option<&str>) -> Result<Self, ErroSom> {
        Self::abre_limpo(id, Limpeza::NADA, None)
    }

    /// O alto-falante da ligacao: poe na `referencia` o que tocou (para o
    /// microfone tirar o eco) e, com `limpeza.nitida`, limpa o que chega.
    pub fn abre_limpo(
        id: Option<&str>,
        limpeza: Limpeza,
        referencia: Option<&Referencia>,
    ) -> Result<Self, ErroSom> {
        let id = id.map(str::to_string);
        let referencia = referencia.cloned();
        let abre = move |como: Option<DeNovo>| {
            AltoFalanteAberto::abre(id.as_deref(), limpeza, referencia.as_ref(), como)
        };
        let primeiro = abre.clone();
        let aberto = com_prazo(move || primeiro(None))?;
        Ok(Self {
            volta: Volta::nova(&aberto, move |como| abre(Some(como))),
            aberto: Some(aberto),
            volume: None,
        })
    }

    /// A voz no `volume` (que a tela muda durante a ligacao), depois da
    /// limpeza: o RNNoise trabalha no nivel que chegou.
    #[must_use]
    pub fn com_volume(mut self, volume: Volume) -> Self {
        self.volume = Some(volume);
        self.poe_o_volume();
        self
    }

    fn poe_o_volume(&mut self) {
        if let (Some(aberto), Some(volume)) = (self.aberto.as_mut(), self.volume.as_ref()) {
            aberto.reforco = Some(Reforco::novo(volume.clone(), aberto.taxa));
        }
    }
}

impl Aberto for AltoFalanteAberto {
    const NOME: &'static str = "alto-falante";

    fn sinais(&self) -> &Sinais {
        &self.sinais
    }

    fn host(&self) -> cpal::HostId {
        self.host
    }
}

impl AltoFalanteAberto {
    fn abre(
        id: Option<&str>,
        limpeza: Limpeza,
        referencia: Option<&Referencia>,
        como: Option<DeNovo>,
    ) -> Result<Self, ErroSom> {
        let dispositivo = match como {
            None => escolhe(id, Sentido::Saida)?,
            Some(como) => escolhe_de_novo(id, Sentido::Saida, como)?,
        };
        let host = dispositivo.id()?.host();
        let sinais = Sinais::default();
        let suportado = dispositivo.default_output_config()?;
        let taxa = suportado.sample_rate();
        let canais = usize::from(suportado.channels().max(1));
        let formato = suportado.sample_format();
        let config = configuracao(&dispositivo, suportado);
        let capacidade = amostras_em(taxa, 500);
        let (mut fila, consumidor) = RingBuffer::new(capacidade);
        // 40 ms de silencio na frente: o motor entrega de 20 em 20 ms e a
        // placa pede no ritmo dela; sem isso, falta no primeiro pedido.
        for _ in 0..amostras_em(taxa, 40) {
            let _ = fila.push(0.0);
        }
        let tocou = referencia.map(|r| r.para_o_alto_falante(taxa));
        let fluxo = match formato {
            SampleFormat::F32 => {
                toca::<f32>(&dispositivo, config, canais, consumidor, tocou, &sinais)?
            }
            SampleFormat::I16 => {
                toca::<i16>(&dispositivo, config, canais, consumidor, tocou, &sinais)?
            }
            SampleFormat::I32 => {
                toca::<i32>(&dispositivo, config, canais, consumidor, tocou, &sinais)?
            }
            SampleFormat::U16 => {
                toca::<u16>(&dispositivo, config, canais, consumidor, tocou, &sinais)?
            }
            outro => return Err(ErroSom::Formato(outro.to_string())),
        };
        fluxo.play()?;
        info!(nome = nome_de(&dispositivo), taxa, canais, %formato, "alto-falante aberto");
        Ok(Self {
            _fluxo: fluxo,
            host,
            sinais,
            fila,
            conversor: DoTelefone::novo(taxa)?,
            capacidade,
            folga_maxima: amostras_em(taxa, 120),
            clareza: if limpeza.nitida {
                Clareza::nova(taxa)
            } else {
                None
            },
            taxa,
            reforco: None,
        })
    }
}

fn toca<T>(
    dispositivo: &cpal::Device,
    config: StreamConfig,
    canais: usize,
    mut fila: Consumer<f32>,
    mut tocou: Option<Producer<f32>>,
    sinais: &Sinais,
) -> Result<cpal::Stream, ErroSom>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let (andou, falhou) = (sinais.clone(), sinais.clone());
    let fluxo = dispositivo.build_output_stream(
        config,
        move |dados: &mut [T], _: &cpal::OutputCallbackInfo| {
            andou.bate();
            for quadro in dados.chunks_exact_mut(canais) {
                let s = fila.pop().unwrap_or(0.0);
                // A referencia do eco: exatamente o que tocou, ate o silencio.
                if let Some(r) = tocou.as_mut() {
                    let _ = r.push(s);
                }
                quadro.fill(T::from_sample(s));
            }
        },
        move |e| falhou.erro("alto-falante", &e),
        None,
    )?;
    Ok(fluxo)
}

impl Destino for AltoFalante {
    fn escreve(&mut self, quadro: &Quadro) {
        if self.volta.cuida(&mut self.aberto) {
            self.poe_o_volume();
        }
        if let Some(aberto) = self.aberto.as_mut() {
            aberto.escreve(quadro);
        }
    }
}

impl AltoFalanteAberto {
    fn escreve(&mut self, quadro: &Quadro) {
        let na_fila = self.capacidade - self.fila.slots();
        if na_fila > self.folga_maxima {
            // O relogio do motor anda mais rapido que a placa: pula este
            // quadro em vez de deixar o atraso crescer.
            return;
        }
        match self.conversor.converte(quadro) {
            Ok(amostras) => {
                let amostras = match self.clareza.as_mut() {
                    Some(c) => c.processa(amostras),
                    None => amostras,
                };
                let amostras = match self.reforco.as_mut() {
                    Some(r) => r.processa(amostras),
                    None => amostras,
                };
                let _ = self.fila.push_partial_slice(amostras);
            }
            Err(e) => debug!("alto-falante: {e}"),
        }
    }
}
