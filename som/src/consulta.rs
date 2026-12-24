//! Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli).
//! Licenca GNU GPL 3 ou posterior.
//!
//! A conexao com o servidor de som para o que so pergunta (a lista de
//! dispositivos dos Ajustes), uma so para o app inteiro.
//!
//! No Linux, cada `cpal::default_host()` abre uma conexao com o PipeWire (ou o
//! PulseAudio), e a que nao chega a abrir som nao fecha mais: a thread dela, no
//! crate pulseaudio 0.3.2, dorme sem prazo e ninguem a acorda quando o host e
//! largado. Eram duas presas a cada abertura dos Ajustes, e em 24/12/2026 elas
//! chegaram ao limite do servidor (64), que passou a recusar o som dos outros
//! programas do computador. A que abre som fecha com ele: cada ligacao e cada
//! toque continuam com a conexao propria. O som que se reabre no meio da ligacao
//! (volta.rs) usa esta: as tentativas que falham nao podem deixar rastro.

#[cfg(not(target_os = "linux"))]
pub(crate) fn host() -> cpal::Host {
    cpal::default_host()
}

#[cfg(target_os = "linux")]
pub(crate) use linux::host;

#[cfg(target_os = "linux")]
mod linux {
    use cpal::HostId;
    use cpal::traits::HostTrait;
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

    static GUARDADO: Mutex<Option<Arc<cpal::Host>>> = Mutex::new(None);

    fn guardado() -> MutexGuard<'static, Option<Arc<cpal::Host>>> {
        GUARDADO.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// O host guardado, se o servidor ainda responde por ele, ou um novo.
    pub(crate) fn host() -> Arc<cpal::Host> {
        let velho = guardado().clone();
        // A pergunta vai fora da trava: um servidor que nao responde prende so
        // quem perguntou.
        if let Some(h) = &velho
            && h.devices().is_ok()
        {
            return Arc::clone(h);
        }
        let mut lugar = guardado();
        // Outra thread pode ter refeito a conexao nesse meio tempo.
        if let Some(h) = lugar.as_ref()
            && !velho.as_ref().is_some_and(|v| Arc::ptr_eq(v, h))
        {
            return Arc::clone(h);
        }
        let novo = Arc::new(cpal::default_host());
        // O ALSA de reserva nao se guarda: o servidor pode voltar.
        *lugar = (novo.id() == HostId::PulseAudio).then(|| Arc::clone(&novo));
        novo
    }
}
