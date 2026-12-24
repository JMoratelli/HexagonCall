//! Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli).
//! Licenca GNU GPL 3 ou posterior.
//!
//! Quantas conexoes o app abre no servidor de som para listar os dispositivos.
//! Em 24/12/2026 as da lista ficavam presas (som/src/consulta.rs) e esgotaram
//! o limite do servidor. Conta as que foram abertas, nao as que sobraram: se a
//! conexao largada fecha ou nao depende de uma corrida entre threads, e sem
//! otimizacao (como o CI testa) ela quase sempre fecha.
//!
//! O servidor e falso, sem PipeWire nem placa de som. O endereco dele vai pelo
//! ambiente, entao cada teste se roda de novo num processo filho.

#![cfg(target_os = "linux")]
// Num teste, unwrap/expect/panico e a forma honesta de dizer "isto tem de
// existir"; o clippy.toml ja libera nas funcoes #[test], aqui vale para os
// auxiliares tambem.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pulseaudio::protocol::{self, Command as Pedido, MAX_VERSION};
use std::io::BufReader;
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

const NO_FILHO: &str = "HEXAGON_CALL_TESTE_SOCKET";

/// No processo do teste, roda o mesmo teste num filho que so enxerga o
/// servidor falso e devolve None. No filho, devolve o caminho do socket.
fn socket_no_filho(teste: &str) -> Option<PathBuf> {
    if let Some(caminho) = std::env::var_os(NO_FILHO) {
        return Some(caminho.into());
    }
    // Curto: o caminho de um socket nao passa de 108 bytes.
    let pasta = std::env::temp_dir().join(format!("hexcall-{}-{teste}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let socket = pasta.join("som");
    let saida = Command::new(std::env::current_exe().unwrap())
        .args([teste, "--exact", "--nocapture"])
        .env(NO_FILHO, &socket)
        .env("PULSE_SERVER", format!("unix:{}", socket.display()))
        .env("XDG_RUNTIME_DIR", &pasta)
        .env_remove("PULSE_RUNTIME_PATH")
        .output()
        .unwrap();
    std::fs::remove_dir_all(&pasta).unwrap();
    assert!(
        saida.status.success(),
        "{}{}",
        String::from_utf8_lossy(&saida.stdout),
        String::from_utf8_lossy(&saida.stderr)
    );
    None
}

/// O servidor falso: uma saida e uma entrada, e a conta das conexoes.
#[derive(Clone, Default)]
struct Servidor(Arc<Mutex<Vec<UnixStream>>>);

impl Servidor {
    fn liga(socket: &Path) -> Self {
        let servidor = Self::default();
        let escuta = UnixListener::bind(socket).unwrap();
        let conexoes = Arc::clone(&servidor.0);
        std::thread::spawn(move || {
            for conexao in escuta.incoming() {
                let conexao = conexao.unwrap();
                conexoes.lock().unwrap().push(conexao.try_clone().unwrap());
                std::thread::spawn(move || atende(conexao));
            }
        });
        servidor
    }

    fn abertas_ate_agora(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    /// O que o app ve quando o servidor de som reinicia.
    fn derruba_todas(&self) {
        for conexao in self.0.lock().unwrap().iter() {
            let _ = conexao.shutdown(Shutdown::Both);
        }
    }
}

fn atende(conexao: UnixStream) {
    let mut escrita = conexao.try_clone().unwrap();
    let mut leitura = BufReader::new(conexao);
    while let Ok((seq, pedido)) = protocol::read_command_message(&mut leitura, MAX_VERSION) {
        let saida = protocol::SinkInfo {
            name: c"saida_de_teste".into(),
            ..Default::default()
        };
        let entrada = protocol::SourceInfo {
            name: c"entrada_de_teste".into(),
            ..Default::default()
        };
        let w = &mut escrita;
        let foi = match pedido {
            Pedido::Auth(_) => {
                let r = protocol::AuthReply {
                    version: MAX_VERSION,
                    use_memfd: false,
                    use_shm: false,
                };
                protocol::write_reply_message(w, seq, &r, MAX_VERSION)
            }
            Pedido::SetClientName(_) => {
                let r = protocol::SetClientNameReply { client_id: 1 };
                protocol::write_reply_message(w, seq, &r, MAX_VERSION)
            }
            Pedido::GetSinkInfo(_) => protocol::write_reply_message(w, seq, &saida, MAX_VERSION),
            Pedido::GetSourceInfo(_) => {
                protocol::write_reply_message(w, seq, &entrada, MAX_VERSION)
            }
            Pedido::GetSinkInfoList => {
                protocol::write_reply_message(w, seq, &vec![saida], MAX_VERSION)
            }
            Pedido::GetSourceInfoList => {
                protocol::write_reply_message(w, seq, &vec![entrada], MAX_VERSION)
            }
            outro => panic!("o servidor falso nao conhece {outro:?}"),
        };
        if foi.is_err() {
            return;
        }
    }
}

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
    assert_eq!(servidor.abertas_ate_agora(), 1);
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
    assert_eq!(servidor.abertas_ate_agora(), 2);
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
    assert_eq!(servidor.abertas_ate_agora(), 1);
}
