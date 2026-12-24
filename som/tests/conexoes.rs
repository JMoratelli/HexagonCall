//! Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli).
//! Licenca GNU GPL 3 ou posterior.
//!
//! Quantas conexoes o app abre no servidor de som para listar os dispositivos.
//! Em 24/12/2026 as da lista ficavam presas (som/src/consulta.rs) e esgotaram
//! o limite do servidor. Conta as que foram abertas, nao as que sobraram: se a
//! conexao largada fecha ou nao depende de uma corrida entre threads, e sem
//! otimizacao (como o CI testa) ela quase sempre fecha.

#![cfg(target_os = "linux")]
// Num teste, unwrap/expect/panico e a forma honesta de dizer "isto tem de
// existir"; o clippy.toml ja libera nas funcoes #[test], aqui vale para os
// auxiliares tambem.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod servidor;

use servidor::{Servidor, socket_no_filho};

/// O que abrir os Ajustes pede: as duas listas.
fn abre_os_ajustes() {
    let microfones = som::microfones().unwrap();
    let alto_falantes = som::alto_falantes().unwrap();
    let ids = |l: &[som::Dispositivo]| l.iter().map(|d| d.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&microfones), ["pulseaudio:entrada_de_teste"]);
    assert_eq!(ids(&alto_falantes), ["pulseaudio:saida_de_teste"]);
}

#[test]
fn abrir_os_ajustes_muitas_vezes_usa_uma_conexao_so() {
    let Some(socket) = socket_no_filho("abrir_os_ajustes_muitas_vezes_usa_uma_conexao_so") else {
        return;
    };
    let servidor = Servidor::liga(&socket);
    // Varias ao mesmo tempo logo na primeira, que e quando a conexao se cria.
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(abre_os_ajustes);
        }
    });
    for _ in 0..30 {
        abre_os_ajustes();
    }
    assert_eq!(servidor.conexoes_ate_agora(), 1);
}

#[test]
fn servidor_que_reinicia_ganha_uma_conexao_nova() {
    let Some(socket) = socket_no_filho("servidor_que_reinicia_ganha_uma_conexao_nova") else {
        return;
    };
    let servidor = Servidor::liga(&socket);
    abre_os_ajustes();
    servidor.derruba_todas();
    for _ in 0..5 {
        abre_os_ajustes();
    }
    assert_eq!(servidor.conexoes_ate_agora(), 2);
}

#[test]
fn sem_servidor_a_reserva_nao_fica_para_sempre() {
    let Some(socket) = socket_no_filho("sem_servidor_a_reserva_nao_fica_para_sempre") else {
        return;
    };
    // Sem servidor vai o ALSA: o que ele responde depende da maquina.
    let _ = som::alto_falantes();
    let servidor = Servidor::liga(&socket);
    for _ in 0..5 {
        abre_os_ajustes();
    }
    assert_eq!(servidor.conexoes_ate_agora(), 1);
}
