//! Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli).
//! Licenca GNU GPL 3 ou posterior.
//!
//! O som que nao trava a ligacao (24/12/2026):
//! - `Volta`: o microfone ou o alto-falante que parou no meio da ligacao (o
//!   servidor de som reiniciou, o aparelho sumiu) se abre de novo sozinho,
//!   numa thread, enquanto a ligacao segue com silencio;
//! - `com_prazo`: um servidor de som que aceita e nao responde devolve erro,
//!   em vez de prender quem ia atender.

use crate::ErroSom;
use cpal::ErrorKind;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

/// Folgado: um fone Bluetooth leva mais de 1 s para acordar.
const PRAZO: Duration = Duration::from_secs(4);

/// A placa anda a cada poucos ms, tambem em silencio: sem andar por este
/// tempo, o fluxo morreu sem avisar.
const PARADO: Duration = Duration::from_secs(5);

/// O que reabre e continua sem andar (um microfone bloqueado no sistema) se
/// reabre cada vez mais espacado, ate isto.
const PARADO_MAXIMO: Duration = Duration::from_secs(60);

/// As esperas entre as tentativas de reabrir; a ultima se repete.
const ESPERAS_MS: [u64; 4] = [300, 600, 1200, 2000];

/// Roda `abre` noutra thread e espera ate `PRAZO`. Passado ele, a thread fica
/// para tras e larga sozinha o que conseguir abrir.
pub(crate) fn com_prazo<T: Send + 'static>(
    abre: impl FnOnce() -> Result<T, ErroSom> + Send + 'static,
) -> Result<T, ErroSom> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || drop(tx.send(abre())));
    match rx.recv_timeout(PRAZO) {
        Ok(r) => r,
        Err(RecvTimeoutError::Timeout) => Err(ErroSom::Prazo),
        Err(RecvTimeoutError::Disconnected) => Err(ErroSom::Interrompido),
    }
}

/// Como reabrir: no mesmo host de antes (com o servidor de som fora do ar, o
/// ALSA de reserva tomaria a placa dele) e, com `exato`, so no dispositivo
/// pedido, que demora um pouco para reaparecer.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DeNovo {
    pub(crate) host: cpal::HostId,
    pub(crate) exato: bool,
}

/// O que a thread de audio conta do fluxo dela.
#[derive(Clone, Default)]
pub(crate) struct Sinais {
    batidas: Arc<AtomicU32>,
    caiu: Arc<AtomicBool>,
}

impl Sinais {
    /// A placa pediu ou entregou som.
    pub(crate) fn bate(&self) {
        self.batidas.fetch_add(1, Ordering::Relaxed);
    }

    /// Os outros erros passam sozinhos, ou param o fluxo, e ai quem ve e a
    /// falta de batidas.
    pub(crate) fn erro(&self, onde: &str, e: &cpal::Error) {
        warn!("{onde}: {e}");
        if matches!(
            e.kind(),
            ErrorKind::StreamInvalidated
                | ErrorKind::DeviceNotAvailable
                | ErrorKind::HostUnavailable
        ) {
            self.caiu.store(true, Ordering::Relaxed);
        }
    }
}

/// Um microfone ou alto-falante aberto.
pub(crate) trait Aberto: Send + 'static {
    const NOME: &'static str;
    fn sinais(&self) -> &Sinais;
    fn host(&self) -> cpal::HostId;
}

type Abre<T> = Arc<dyn Fn(DeNovo) -> Result<T, ErroSom> + Send + Sync>;

pub(crate) struct Volta<T> {
    abre: Abre<T>,
    host: cpal::HostId,
    chega: Option<Receiver<T>>,
    batidas: u32,
    andou: Instant,
    paciencia: Duration,
    /// A thread que reabre para quando o dono se vai.
    dono: Arc<()>,
}

impl<T: Aberto> Volta<T> {
    pub(crate) fn nova(
        aberto: &T,
        abre: impl Fn(DeNovo) -> Result<T, ErroSom> + Send + Sync + 'static,
    ) -> Self {
        Self {
            abre: Arc::new(abre),
            host: aberto.host(),
            chega: None,
            batidas: 0,
            andou: Instant::now(),
            paciencia: PARADO,
            dono: Arc::new(()),
        }
    }

    /// A cada quadro de 20 ms, e nunca bloqueia: larga o que parou, manda
    /// reabrir e poe o novo no lugar. `true` quando acabou de por.
    pub(crate) fn cuida(&mut self, lugar: &mut Option<T>) -> bool {
        if let Some(rx) = &self.chega {
            match rx.try_recv() {
                Ok(novo) => {
                    info!("{} de volta", T::NOME);
                    *lugar = Some(novo);
                    self.chega = None;
                    self.batidas = 0;
                    self.andou = Instant::now();
                    return true;
                }
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => self.chega = None,
            }
        }
        if let Some(aberto) = lugar.as_ref() {
            let batidas = aberto.sinais().batidas.load(Ordering::Relaxed);
            if batidas != self.batidas {
                self.batidas = batidas;
                self.andou = Instant::now();
                self.paciencia = PARADO;
            }
            let caiu = aberto.sinais().caiu.load(Ordering::Relaxed);
            if !caiu {
                if self.andou.elapsed() < self.paciencia {
                    return false;
                }
                self.paciencia = (self.paciencia * 2).min(PARADO_MAXIMO);
            }
            warn!(caiu, "{} parou no meio: abrindo de novo", T::NOME);
        }
        self.reabre(lugar.take());
        false
    }

    fn reabre(&mut self, velho: Option<T>) {
        // Fechar espera as threads do fluxo, que podem estar presas no
        // servidor: longe de quem reabre.
        std::thread::spawn(move || drop(velho));
        let (tx, rx) = mpsc::channel();
        self.chega = Some(rx);
        let (abre, host, dono) = (
            Arc::clone(&self.abre),
            self.host,
            Arc::downgrade(&self.dono),
        );
        std::thread::spawn(move || {
            if let Some(novo) = tenta(&*abre, host, &dono) {
                let _ = tx.send(novo);
            }
        });
    }
}

fn tenta<T: Aberto>(
    abre: &(dyn Fn(DeNovo) -> Result<T, ErroSom> + Send + Sync),
    host: cpal::HostId,
    dono: &Weak<()>,
) -> Option<T> {
    let mut tentativa = 0;
    loop {
        let espera = ESPERAS_MS.get(tentativa).or(ESPERAS_MS.last()).copied();
        std::thread::sleep(Duration::from_millis(espera.unwrap_or(2000)));
        if dono.strong_count() == 0 {
            return None;
        }
        let exato = tentativa + 1 < ESPERAS_MS.len();
        match abre(DeNovo { host, exato }) {
            Ok(novo) => return Some(novo),
            Err(e) if tentativa == 0 => warn!("{} ainda nao abriu: {e}", T::NOME),
            Err(e) => debug!("{} ainda nao abriu: {e}", T::NOME),
        }
        tentativa += 1;
    }
}
