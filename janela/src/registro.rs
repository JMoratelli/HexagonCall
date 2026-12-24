//! O registro do que o app fez, em arquivo (24/12/2026). O que sai no stdout
//! se perde: no Windows nao ha console, e no Linux o journal guarda poucos
//! dias. Fica em `~/.local/share/hexagon-call/registro` (no Windows, em
//! `%LOCALAPPDATA%\hexagon-call\registro`), so neste computador:
//! `hexagon-call.log` e, quando ele enche, `hexagon-call.antes.log`.
//!
//! Vai junto o panico, que sem isto some calado, e a saude do app de hora em
//! hora: memoria, threads e arquivos abertos que so crescem sao vazamento (o
//! das conexoes de som, em dezembro, levou dias para aparecer).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tracing::{error, warn};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// Cada um dos dois arquivos: meses de uso normal, e o teto de um erro que se
/// repita sem parar.
const LIMITE: u64 = 2 * 1024 * 1024;

pub fn pasta() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("hexagon-call").join("registro"))
}

/// Liga o registro: no stdout, como sempre, e no arquivo. Sem o arquivo, o app
/// abre do mesmo jeito.
pub fn liga() {
    let filtro = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "warn,janela=info,motor=info,som=info,pulseaudio=off".into());
    let arquivo = pasta()
        .ok_or_else(|| io::Error::other("sem pasta de dados no sistema"))
        .and_then(|p| Registro::abre(&p, LIMITE));
    let (arquivo, falhou) = match arquivo {
        Ok(a) => (Some(a), None),
        Err(e) => (None, Some(e)),
    };
    let no_arquivo = arquivo.map(|a| {
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_timer(HoraLocal)
            .with_writer(move || a.clone())
    });
    tracing_subscriber::registry()
        .with(filtro)
        .with(tracing_subscriber::fmt::layer())
        .with(no_arquivo)
        .init();
    if let Some(e) = falhou {
        warn!("sem o registro em arquivo: {e}");
    }
    let de_antes = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let onde = p.location().map(ToString::to_string).unwrap_or_default();
        error!(%onde, "panico: {}", p.payload_as_str().unwrap_or("?"));
        de_antes(p);
    }));
}

/// A hora do relogio da parede: quem le compara com a hora da ligacao.
struct HoraLocal;

impl FormatTime for HoraLocal {
    fn format_time(&self, w: &mut Writer<'_>) -> std::fmt::Result {
        write!(
            w,
            "{}",
            jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S%.3f")
        )
    }
}

#[derive(Clone)]
struct Registro(Arc<Mutex<Aberto>>);

struct Aberto {
    caminho: PathBuf,
    arquivo: File,
    tamanho: u64,
    limite: u64,
}

impl Registro {
    fn abre(pasta: &Path, limite: u64) -> io::Result<Self> {
        fs::create_dir_all(pasta)?;
        let caminho = pasta.join("hexagon-call.log");
        let arquivo = abre_no_fim(&caminho)?;
        let tamanho = arquivo.metadata()?.len();
        Ok(Self(Arc::new(Mutex::new(Aberto {
            caminho,
            arquivo,
            tamanho,
            limite,
        }))))
    }
}

/// So de quem usa: tem os ramais com quem falou.
fn abre_no_fim(caminho: &Path) -> io::Result<File> {
    let mut opcoes = OpenOptions::new();
    opcoes.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opcoes.mode(0o600);
    }
    opcoes.open(caminho)
}

impl Aberto {
    /// Cheio: vira o de antes, no lugar do que havia. Se nao der (outro
    /// programa segurando o arquivo no Windows), segue nele e tenta de novo
    /// depois de mais um tanto.
    fn vira(&mut self) {
        self.tamanho = 0;
        let antes = self.caminho.with_extension("antes.log");
        if fs::rename(&self.caminho, antes).is_ok()
            && let Ok(novo) = abre_no_fim(&self.caminho)
        {
            self.arquivo = novo;
        }
    }
}

impl Write for Registro {
    /// O tracing escreve um evento inteiro por vez.
    fn write(&mut self, evento: &[u8]) -> io::Result<usize> {
        let mut a = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mais = u64::try_from(evento.len()).unwrap_or(u64::MAX);
        if a.tamanho > 0 && a.tamanho.saturating_add(mais) > a.limite {
            a.vira();
        }
        a.arquivo.write_all(evento)?;
        a.tamanho = a.tamanho.saturating_add(mais);
        Ok(evento.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A saude do app no registro, um minuto depois de abrir e de hora em hora.
#[cfg(target_os = "linux")]
pub async fn vigia_saude() {
    use std::time::Duration;
    tokio::time::sleep(Duration::from_secs(60)).await;
    loop {
        let s = saude::mede();
        tracing::info!(
            memoria_mb = s.memoria_mb,
            tela_mb = s.tela_mb,
            threads = s.threads,
            abertos = s.abertos,
            "saude"
        );
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}

#[cfg(target_os = "linux")]
mod saude {
    use std::fs;

    #[derive(Debug)]
    pub struct Saude {
        pub memoria_mb: u64,
        /// Os processos do WebKit, que desenham a tela.
        pub tela_mb: u64,
        pub threads: usize,
        /// Arquivos e conexoes abertos.
        pub abertos: usize,
    }

    pub fn mede() -> Saude {
        let eu = std::process::id();
        let conta = |pasta: &str| fs::read_dir(pasta).map_or(0, Iterator::count);
        let filhos = fs::read_dir("/proc").into_iter().flatten().flatten();
        let tela_kb: u64 = filhos
            .filter_map(|p| p.file_name().to_str()?.parse().ok())
            .filter(|pid| campo(&format!("/proc/{pid}/status"), "PPid:") == Some(eu.into()))
            .filter_map(memoria_kb)
            .sum();
        Saude {
            memoria_mb: memoria_kb(eu).unwrap_or(0) / 1024,
            tela_mb: tela_kb / 1024,
            threads: conta("/proc/self/task"),
            abertos: conta("/proc/self/fd"),
        }
    }

    /// A memoria do processo, com a parte dele no que e dividido com outros.
    fn memoria_kb(pid: u32) -> Option<u64> {
        campo(&format!("/proc/{pid}/smaps_rollup"), "Pss:")
    }

    fn campo(arquivo: &str, nome: &str) -> Option<u64> {
        let texto = fs::read_to_string(arquivo).ok()?;
        let linha = texto.lines().find_map(|l| l.strip_prefix(nome))?;
        linha.split_whitespace().next()?.parse().ok()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("hexagon-call-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn cheio_vira_o_de_antes_e_nunca_passa_de_dois_arquivos() {
        let p = pasta("registro-cheio");
        let mut r = Registro::abre(&p, 100).unwrap();
        for i in 0..50 {
            // Uma linha por escrita, como o tracing faz.
            r.write_all(format!("linha {i:02} com vinte e poucos\n").as_bytes())
                .unwrap();
        }
        let le = |n: &str| fs::read_to_string(p.join(n)).unwrap();
        let (antes, agora) = (le("hexagon-call.antes.log"), le("hexagon-call.log"));
        assert_eq!(fs::read_dir(&p).unwrap().count(), 2);
        assert!(antes.len() <= 100 && agora.len() <= 100);
        // As ultimas, na ordem, sem buraco nem linha partida.
        let linhas: Vec<&str> = antes.lines().chain(agora.lines()).collect();
        let esperadas: Vec<String> = (50 - linhas.len()..50)
            .map(|i| format!("linha {i:02} com vinte e poucos"))
            .collect();
        assert_eq!(linhas, esperadas);
        fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn abrir_de_novo_continua_no_mesmo_arquivo() {
        let p = pasta("registro-continua");
        writeln!(Registro::abre(&p, 1000).unwrap(), "um").unwrap();
        writeln!(Registro::abre(&p, 1000).unwrap(), "dois").unwrap();
        let arquivo = p.join("hexagon-call.log");
        assert_eq!(fs::read_to_string(&arquivo).unwrap(), "um\ndois\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let modo = fs::metadata(&arquivo).unwrap().permissions().mode();
            assert_eq!(modo & 0o777, 0o600);
        }
        fs::remove_dir_all(&p).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_saude_conta_o_que_vaza() {
        let antes = saude::mede();
        assert!(antes.memoria_mb > 0 && antes.threads > 0);
        // Os outros testes tambem abrem e fecham: sobra folga.
        let presos: Vec<File> = (0..200).map(|_| File::open("/dev/null").unwrap()).collect();
        assert!(saude::mede().abertos >= antes.abertos + 100);
        drop(presos);
    }
}
