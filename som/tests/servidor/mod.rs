//! Um servidor de som falso (o protocolo do PulseAudio), sem PipeWire nem
//! placa de som: conta as conexoes, manda som pela entrada, conta o que tocam
//! na saida, e cai, congela ou para de andar quando o teste manda.
//!
//! O endereco dele vai pelo ambiente, entao cada teste se roda de novo num
//! processo filho.

// Cada arquivo de teste usa uma parte.
#![allow(dead_code)]

use pulseaudio::protocol::{self, Command as Pedido, MAX_VERSION};
use std::io::{BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

const NO_FILHO: &str = "HEXAGON_CALL_TESTE_SOCKET";

/// 20 ms a 48 kHz, estereo, 16 bits.
const BLOCO: usize = 960 * 2 * 2;

/// No processo do teste, roda o mesmo teste num filho que so enxerga o
/// servidor falso e devolve None. No filho, devolve o caminho do socket.
pub fn socket_no_filho(teste: &str) -> Option<PathBuf> {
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

#[derive(Clone, Default)]
pub struct Servidor(Arc<Estado>);

#[derive(Default)]
struct Estado {
    conexoes: Mutex<Vec<UnixStream>>,
    pedidos: AtomicUsize,
    /// Bytes que chegaram para tocar.
    tocado: AtomicUsize,
    sem_dispositivos: AtomicBool,
    /// So ha outra saida e outra entrada, com outros nomes.
    outros: AtomicBool,
    /// Aceita e le, e nao responde.
    congelado: AtomicBool,
    /// Os fluxos abertos ate aqui param de andar; os proximos andam.
    parada: AtomicUsize,
}

impl Servidor {
    pub fn liga(socket: &Path) -> Self {
        let servidor = Self::default();
        let escuta = UnixListener::bind(socket).unwrap();
        let estado = Arc::clone(&servidor.0);
        std::thread::spawn(move || {
            for conexao in escuta.incoming() {
                let conexao = conexao.unwrap();
                let copia = conexao.try_clone().unwrap();
                estado.conexoes.lock().unwrap().push(copia);
                let estado = Arc::clone(&estado);
                std::thread::spawn(move || atende(&conexao, &estado));
            }
        });
        servidor
    }

    pub fn conexoes_ate_agora(&self) -> usize {
        self.0.conexoes.lock().unwrap().len()
    }

    /// O que o app ve quando o servidor de som reinicia.
    pub fn derruba_todas(&self) {
        for conexao in self.0.conexoes.lock().unwrap().iter() {
            let _ = conexao.shutdown(Shutdown::Both);
        }
    }

    pub fn pedidos_ate_agora(&self) -> usize {
        self.0.pedidos.load(Ordering::Relaxed)
    }

    pub fn tocado(&self) -> usize {
        self.0.tocado.load(Ordering::Relaxed)
    }

    pub fn some_com_os_dispositivos(&self, sim: bool) {
        self.0.sem_dispositivos.store(sim, Ordering::Relaxed);
    }

    pub fn troca_os_dispositivos(&self) {
        self.0.outros.store(true, Ordering::Relaxed);
    }

    pub fn congela(&self) {
        self.0.congelado.store(true, Ordering::Relaxed);
    }

    /// Os fluxos abertos calam sem erro nenhum, com a conexao de pe.
    pub fn para_os_fluxos(&self) {
        self.0.parada.fetch_add(1, Ordering::Relaxed);
    }
}

type Escrita = Arc<Mutex<UnixStream>>;

fn manda(escrita: &Escrita, bytes: &[u8]) -> bool {
    let mut w = escrita.lock().unwrap_or_else(PoisonError::into_inner);
    w.write_all(bytes).is_ok()
}

fn resposta<R: protocol::CommandReply>(seq: u32, r: &R) -> Vec<u8> {
    let mut b = Vec::new();
    protocol::write_reply_message(&mut b, seq, r, MAX_VERSION).unwrap();
    b
}

fn erro(seq: u32) -> Vec<u8> {
    let mut b = Vec::new();
    protocol::write_error(&mut b, seq, &protocol::PulseError::NoEntity).unwrap();
    b
}

fn latencia_da_saida() -> protocol::PlaybackLatency {
    protocol::PlaybackLatency {
        sink_usec: 0,
        source_usec: 0,
        playing: true,
        local_time: UNIX_EPOCH,
        remote_time: UNIX_EPOCH,
        write_offset: 0,
        read_offset: 0,
        underrun_for: 0,
        playing_for: 0,
    }
}

fn latencia_da_entrada() -> protocol::RecordLatency {
    protocol::RecordLatency {
        sink_usec: 0,
        source_usec: 0,
        playing: true,
        local_time: UNIX_EPOCH,
        remote_time: UNIX_EPOCH,
        write_offset: 0,
        read_offset: 0,
    }
}

/// Um canal anda de 20 em 20 ms ate a conexao cair ou o teste parar os fluxos.
fn anda(escrita: &Escrita, estado: &Arc<Estado>, bloco: Vec<u8>) {
    let (escrita, estado) = (Arc::clone(escrita), Arc::clone(estado));
    let parada = estado.parada.load(Ordering::Relaxed);
    std::thread::spawn(move || {
        while estado.parada.load(Ordering::Relaxed) == parada && manda(&escrita, &bloco) {
            std::thread::sleep(Duration::from_millis(20));
        }
    });
}

fn atende(conexao: &UnixStream, estado: &Arc<Estado>) {
    let escrita: Escrita = Arc::new(Mutex::new(conexao.try_clone().unwrap()));
    let mut leitura = BufReader::new(conexao);
    let placa = protocol::SampleSpec {
        format: protocol::SampleFormat::S16Le,
        channels: 2,
        sample_rate: 48_000,
    };
    while let Ok(d) = protocol::read_descriptor(&mut leitura) {
        let mut corpo = vec![0; usize::try_from(d.length).unwrap()];
        if leitura.read_exact(&mut corpo).is_err() {
            return;
        }
        if d.channel != u32::MAX {
            estado.tocado.fetch_add(corpo.len(), Ordering::Relaxed);
            continue;
        }
        estado.pedidos.fetch_add(1, Ordering::Relaxed);
        if estado.congelado.load(Ordering::Relaxed) {
            continue;
        }
        let (seq, pedido) = Pedido::read_tag_prefixed(&mut &corpo[..], MAX_VERSION).unwrap();
        let vazio = estado.sem_dispositivos.load(Ordering::Relaxed);
        let (nome_da_saida, nome_da_entrada) = if estado.outros.load(Ordering::Relaxed) {
            (c"outra_saida", c"outra_entrada")
        } else {
            (c"saida_de_teste", c"entrada_de_teste")
        };
        let saida = protocol::SinkInfo {
            name: nome_da_saida.into(),
            sample_spec: placa,
            channel_map: protocol::ChannelMap::stereo(),
            ..Default::default()
        };
        let entrada = protocol::SourceInfo {
            name: nome_da_entrada.into(),
            sample_spec: placa,
            channel_map: protocol::ChannelMap::stereo(),
            ..Default::default()
        };
        let mut fluxo = None;
        let r = match pedido {
            Pedido::Auth(_) => resposta(
                seq,
                &protocol::AuthReply {
                    version: MAX_VERSION,
                    use_memfd: false,
                    use_shm: false,
                },
            ),
            Pedido::SetClientName(_) => {
                resposta(seq, &protocol::SetClientNameReply { client_id: 1 })
            }
            Pedido::GetSinkInfo(_) | Pedido::GetSourceInfo(_) if vazio => erro(seq),
            Pedido::GetSinkInfo(_) => resposta(seq, &saida),
            Pedido::GetSourceInfo(_) => resposta(seq, &entrada),
            Pedido::GetSinkInfoList => resposta(seq, &if vazio { Vec::new() } else { vec![saida] }),
            Pedido::GetSourceInfoList => {
                resposta(seq, &if vazio { Vec::new() } else { vec![entrada] })
            }
            Pedido::CreatePlaybackStream(_) => {
                let mut b = Vec::new();
                let mais = Pedido::Request(protocol::Request {
                    channel: 1,
                    length: u32::try_from(BLOCO).unwrap(),
                });
                protocol::write_command_message(&mut b, u32::MAX, &mais, MAX_VERSION).unwrap();
                fluxo = Some(b);
                resposta(
                    seq,
                    &protocol::CreatePlaybackStreamReply {
                        channel: 1,
                        sample_spec: placa,
                        channel_map: protocol::ChannelMap::stereo(),
                        ..Default::default()
                    },
                )
            }
            Pedido::CreateRecordStream(_) => {
                let mut b = Vec::new();
                // Uma onda quadrada: qualquer som que nao seja silencio.
                let som: Vec<u8> = (0..BLOCO / 2)
                    .flat_map(|i| (if i / 96 % 2 == 0 { 8000i16 } else { -8000 }).to_le_bytes())
                    .collect();
                protocol::write_memblock(&mut b, 2, &som, 0).unwrap();
                fluxo = Some(b);
                resposta(
                    seq,
                    &protocol::CreateRecordStreamReply {
                        channel: 2,
                        sample_spec: placa,
                        channel_map: protocol::ChannelMap::stereo(),
                        ..Default::default()
                    },
                )
            }
            Pedido::GetPlaybackLatency(_) => resposta(seq, &latencia_da_saida()),
            Pedido::GetRecordLatency(_) => resposta(seq, &latencia_da_entrada()),
            // Tocar, pausar e fechar um fluxo: so o "feito".
            _ => {
                let mut b = Vec::new();
                protocol::write_ack_message(&mut b, seq).unwrap();
                b
            }
        };
        if !manda(&escrita, &r) {
            return;
        }
        if let Some(bloco) = fluxo {
            anda(&escrita, estado, bloco);
        }
    }
}
