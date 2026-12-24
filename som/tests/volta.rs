//! Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli).
//! Licenca GNU GPL 3 ou posterior.
//!
//! O som que para no meio da ligacao volta sozinho, e um servidor de som que
//! nao responde nao prende quem abre (som/src/volta.rs).

#![cfg(target_os = "linux")]
// Num teste, unwrap/expect/panico e a forma honesta de dizer "isto tem de
// existir"; o clippy.toml ja libera nas funcoes #[test], aqui vale para os
// auxiliares tambem.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod servidor;

use motor::midia::{Destino, Fonte, Quadro};
use servidor::{Servidor, socket_no_filho};
use std::time::{Duration, Instant};

/// Uma ligacao: le o microfone e toca no alto-falante a cada 20 ms.
struct Ligacao {
    microfone: som::Microfone,
    alto_falante: som::AltoFalante,
}

impl Ligacao {
    fn abre(microfone: Option<&str>) -> Self {
        Self {
            microfone: som::Microfone::abre(microfone).unwrap(),
            alto_falante: som::AltoFalante::abre(None).unwrap(),
        }
    }

    /// Um quadro; `true` se o microfone mandou som.
    fn quadro(&mut self) -> bool {
        let mut q: Quadro = [0; 160];
        assert!(self.microfone.le(&mut q), "o microfone nunca acaba");
        self.alto_falante.escreve(&[1000; 160]);
        std::thread::sleep(Duration::from_millis(20));
        q.iter().any(|a| a.unsigned_abs() > 100)
    }

    /// Quanto demorou para o som andar nos dois sentidos.
    fn espera_o_som(&mut self, servidor: &Servidor, prazo: Duration) -> Duration {
        let comeco = Instant::now();
        let tocado = servidor.tocado();
        let mut ouviu = false;
        while !(ouviu && servidor.tocado() > tocado) {
            assert!(comeco.elapsed() < prazo, "o som nao andou em {prazo:?}");
            ouviu |= self.quadro();
        }
        comeco.elapsed()
    }

    fn espera_o_silencio(&mut self) {
        let comeco = Instant::now();
        while self.quadro() {
            assert!(comeco.elapsed() < Duration::from_secs(5), "ainda ha som");
        }
    }
}

const LOGO: Duration = Duration::from_secs(4);

#[test]
fn o_som_volta_quando_o_servidor_reinicia() {
    let Some(socket) = socket_no_filho("o_som_volta_quando_o_servidor_reinicia") else {
        return;
    };
    let servidor = Servidor::liga(&socket);
    let mut ligacao = Ligacao::abre(None);
    ligacao.espera_o_som(&servidor, LOGO);
    for _ in 0..3 {
        servidor.derruba_todas();
        ligacao.espera_o_silencio();
        ligacao.espera_o_som(&servidor, LOGO);
    }
}

#[test]
fn o_som_que_para_sem_avisar_volta() {
    let Some(socket) = socket_no_filho("o_som_que_para_sem_avisar_volta") else {
        return;
    };
    let servidor = Servidor::liga(&socket);
    let mut ligacao = Ligacao::abre(None);
    ligacao.espera_o_som(&servidor, LOGO);
    servidor.para_os_fluxos();
    ligacao.espera_o_silencio();
    ligacao.espera_o_som(&servidor, Duration::from_secs(10));
}

/// O microfone escolhido demora a reaparecer: espera por ele, e as tentativas
/// nao deixam conexoes presas.
#[test]
fn sem_o_dispositivo_tenta_ate_ele_voltar() {
    let Some(socket) = socket_no_filho("sem_o_dispositivo_tenta_ate_ele_voltar") else {
        return;
    };
    let servidor = Servidor::liga(&socket);
    let mut ligacao = Ligacao::abre(Some("pulseaudio:entrada_de_teste"));
    ligacao.espera_o_som(&servidor, LOGO);
    let antes = servidor.conexoes_ate_agora();
    servidor.some_com_os_dispositivos(true);
    servidor.derruba_todas();
    // Cinco tentativas: 0,3 + 0,6 + 1,2 + 2 + 2 s.
    let comeco = Instant::now();
    while comeco.elapsed() < Duration::from_millis(6500) {
        ligacao.quadro();
    }
    servidor.some_com_os_dispositivos(false);
    ligacao.espera_o_som(&servidor, LOGO);
    assert_eq!(servidor.conexoes_ate_agora(), antes + 1);
}

/// Quando o servidor volta, os dispositivos aparecem um a um: o microfone
/// escolhido tem um tempo para reaparecer, e so depois serve outro.
#[test]
fn o_escolhido_tem_a_vez_e_depois_serve_outro() {
    let Some(socket) = socket_no_filho("o_escolhido_tem_a_vez_e_depois_serve_outro") else {
        return;
    };
    let servidor = Servidor::liga(&socket);
    let mut ligacao = Ligacao::abre(Some("pulseaudio:entrada_de_teste"));
    ligacao.espera_o_som(&servidor, LOGO);
    servidor.troca_os_dispositivos();
    servidor.derruba_todas();
    ligacao.espera_o_silencio();
    let comeco = Instant::now();
    while comeco.elapsed() < Duration::from_millis(1500) {
        assert!(!ligacao.quadro(), "abriu outro microfone cedo demais");
    }
    ligacao.espera_o_som(&servidor, Duration::from_secs(6));
}

#[test]
fn quem_desliga_para_as_tentativas() {
    let Some(socket) = socket_no_filho("quem_desliga_para_as_tentativas") else {
        return;
    };
    let servidor = Servidor::liga(&socket);
    let mut ligacao = Ligacao::abre(None);
    ligacao.espera_o_som(&servidor, LOGO);
    servidor.some_com_os_dispositivos(true);
    servidor.derruba_todas();
    let comeco = Instant::now();
    while comeco.elapsed() < Duration::from_secs(1) {
        ligacao.quadro();
    }
    let tentando = servidor.pedidos_ate_agora();
    drop(ligacao);
    // Alguma tentativa pode estar no meio.
    std::thread::sleep(Duration::from_millis(300));
    let antes = servidor.pedidos_ate_agora();
    // Mais que a maior espera entre duas tentativas.
    std::thread::sleep(Duration::from_millis(2500));
    assert!(tentando > 0);
    assert_eq!(servidor.pedidos_ate_agora(), antes);
}

#[test]
fn servidor_que_nao_responde_nao_prende_quem_abre() {
    let Some(socket) = socket_no_filho("servidor_que_nao_responde_nao_prende_quem_abre") else {
        return;
    };
    let servidor = Servidor::liga(&socket);
    // Com a conexao das consultas de pe, que e o caso sem prazo nenhum.
    assert_eq!(som::microfones().unwrap().len(), 1);
    servidor.congela();
    let comeco = Instant::now();
    std::thread::scope(|s| {
        s.spawn(|| assert!(som::microfones().is_err()));
        s.spawn(|| assert!(som::alto_falantes().is_err()));
    });
    assert!(comeco.elapsed() < Duration::from_secs(5));
}
