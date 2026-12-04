//! A agenda (pedido de 04/12): os ramais de uma lista em JSON, lida de um
//! endereco que fica no `preferencias.toml` (`agenda = "http://..."`), posto
//! por quem instala ou em Ajustes -> Agenda. O endereco nao vai no codigo: o
//! repositorio e publico. No app a agenda e so leitura; muda-se na origem.
//!
//! O JSON e uma lista, num destes dois formatos:
//! - em grupos (a filial, o setor): `[{"nome": "Loja Centro", "ramais":
//!   [{"nome": "Compras", "ramal": "1001"}]}]`. A lista do grupo tambem pode se
//!   chamar `contatos` ou `itens`, e o numero, `numero` ou `telefone`;
//! - plana: `[{"nome": "Compras", "ramal": "1001", "grupo": "Loja Centro"}]`,
//!   com o grupo tambem em `filial` ou `local`.
//!
//! Os outros campos ficam de fora. A ultima lista lida fica no cache
//! (`agenda.json`, com o endereco dela): sem rede, a agenda continua la.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tracing::{info, warn};

/// De quanto em quanto tempo a agenda e lida de novo.
pub const PERIODO: Duration = Duration::from_secs(3600);
/// Mais que isto nao e agenda de ramais: e engano de endereco.
const MAXIMO_CONTATOS: usize = 20_000;
const MAXIMO_NOME: usize = 120;
const MAXIMO_NUMERO: usize = 32;
/// A resposta inteira, antes de ler.
const MAXIMO_TEXTO: usize = 8 * 1024 * 1024;
/// Quanto a leitura pela rede pode levar.
const PRAZO: Duration = Duration::from_secs(90);
const SEM_GRUPO: &str = "Sem grupo";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grupo {
    pub nome: String,
    pub itens: Vec<Contato>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contato {
    pub nome: String,
    pub numero: String,
}

/// O que a tela mostra: a lista, quando foi lida e o erro da ultima tentativa.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgendaVista {
    /// Ha endereco: sem ele, Ramais mostra so quem ja ligou.
    pub configurada: bool,
    pub grupos: Vec<Grupo>,
    /// Quando a lista foi lida (segundos desde 1970).
    pub atualizada: Option<u64>,
    pub erro: Option<String>,
}

// ---- Os formatos que chegam ----
// Lidos campo a campo (serde_json::Value), e nao por structs: um item com dois
// nomes para a mesma coisa (`ramal` e `telefone`), ou com um valor estranho,
// so perde aquele item, e nao derruba a lista inteira.

/// Os nomes da lista de cada grupo, do numero e do grupo (no formato plano).
const LISTAS: [&str; 3] = ["ramais", "contatos", "itens"];
const NUMEROS: [&str; 3] = ["ramal", "numero", "telefone"];
const GRUPOS: [&str; 3] = ["grupo", "filial", "local"];

/// Texto, ou numero inteiro sem sinal (um ramal pode vir como 1001, sem aspas).
fn texto(v: &Value) -> Option<String> {
    match v {
        Value::String(t) => Some(t.clone()),
        Value::Number(n) => n.as_u64().map(|n| n.to_string()),
        _ => None,
    }
}

/// O nome sem espacos sobrando, ate `MAXIMO_NOME` letras.
fn limpa_nome(t: Option<String>) -> String {
    t.unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAXIMO_NOME)
        .collect()
}

/// O numero para discar: so algarismos, com um `+` na frente se vier; os
/// espacos, tracos, pontos e parenteses da escrita saem ("(66) 3531-3465" vira
/// 6635313465). Dois numeros no mesmo campo ("1001/1002", "3531-3465 -
/// 3531-3466") ficam no primeiro. Asterisco e cerquilha nao: na agenda, um
/// codigo do PBX (`*72`, o desvio) com cara de ramal seria uma armadilha.
fn limpa_numero(bruto: &str) -> Option<String> {
    let primeiro = bruto
        .split(['/', ',', ';'])
        .next()
        .unwrap_or_default()
        .split(" - ")
        .next()
        .unwrap_or_default()
        .trim();
    let mut numero = String::new();
    for (i, c) in primeiro.chars().enumerate() {
        match c {
            '0'..='9' => numero.push(c),
            '+' if i == 0 => numero.push(c),
            ' ' | '-' | '.' | '(' | ')' => {}
            _ => return None,
        }
    }
    let algarismos = numero.trim_start_matches('+').len();
    (algarismos > 0 && numero.len() <= MAXIMO_NUMERO).then_some(numero)
}

/// O primeiro dos campos `nomes` que existe no objeto, como texto.
fn campo(item: &serde_json::Map<String, Value>, nomes: &[&str]) -> Option<String> {
    nomes.iter().find_map(|n| item.get(*n).and_then(texto))
}

/// Um contato e o grupo dele (no formato plano). O primeiro dos campos de
/// numero que der um numero que se disque vale.
fn contato(item: &Value) -> Option<(Contato, Option<String>)> {
    let item = item.as_object()?;
    let numero = NUMEROS
        .iter()
        .find_map(|n| item.get(*n).and_then(texto).and_then(|t| limpa_numero(&t)))?;
    let nome = limpa_nome(campo(item, &["nome"]));
    let grupo = Some(limpa_nome(campo(item, &GRUPOS))).filter(|g| !g.is_empty());
    Some((
        Contato {
            nome: if nome.is_empty() {
                numero.clone()
            } else {
                nome
            },
            numero,
        },
        grupo,
    ))
}

/// A lista de contatos de um grupo, se o objeto e um grupo.
fn lista_do_grupo(v: &Value) -> Option<&Vec<Value>> {
    let g = v.as_object()?;
    LISTAS
        .iter()
        .find_map(|n| g.get(*n).and_then(Value::as_array))
}

/// Le a lista. O item sem numero que se disque fica de fora; o grupo que
/// fica vazio, tambem.
pub fn le(json: &str) -> Result<Vec<Grupo>, String> {
    let desconhecido = || {
        "a agenda não está num formato conhecido (uma lista em JSON, em grupos ou plana)"
            .to_string()
    };
    let raiz: Value = serde_json::from_str(json).map_err(|_| desconhecido())?;
    let lista = raiz.as_array().ok_or_else(desconhecido)?;
    // Em grupos, se algum item da lista tem a lista dos contatos dentro.
    let em_grupos = lista.iter().any(|v| lista_do_grupo(v).is_some());
    let (grupos, na_origem) = if em_grupos {
        let mut na_origem = 0;
        let grupos = lista
            .iter()
            .filter_map(|v| {
                let itens = lista_do_grupo(v)?;
                na_origem += itens.len();
                let nome = limpa_nome(v.as_object().and_then(|g| campo(g, &["nome"])));
                Some(Grupo {
                    nome: if nome.is_empty() {
                        SEM_GRUPO.into()
                    } else {
                        nome
                    },
                    itens: itens.iter().filter_map(contato).map(|(c, _)| c).collect(),
                })
            })
            .collect::<Vec<_>>();
        (grupos, na_origem)
    } else {
        // Os grupos na ordem em que aparecem.
        let mut grupos: Vec<Grupo> = Vec::new();
        for (c, grupo) in lista.iter().filter_map(contato) {
            let nome = grupo.unwrap_or_else(|| SEM_GRUPO.into());
            match grupos.iter_mut().find(|g| g.nome == nome) {
                Some(g) => g.itens.push(c),
                None => grupos.push(Grupo {
                    nome,
                    itens: vec![c],
                }),
            }
        }
        (grupos, lista.len())
    };
    let grupos: Vec<Grupo> = grupos.into_iter().filter(|g| !g.itens.is_empty()).collect();
    let total: usize = grupos.iter().map(|g| g.itens.len()).sum();
    // Uma lista com itens e nenhum numero e outra coisa (o endereco errado).
    if total == 0 && na_origem > 0 {
        return Err("a agenda não tem nenhum número que se disque".into());
    }
    if total > MAXIMO_CONTATOS {
        return Err(format!(
            "a agenda tem {total} contatos, mais que os {MAXIMO_CONTATOS} que o app aceita"
        ));
    }
    Ok(grupos)
}

/// O endereco que vale: http ou https, sem espaco.
pub fn endereco_valido(url: &str) -> Result<String, String> {
    let url = url.trim();
    let esquema = url
        .split_once("://")
        .map(|(e, resto)| (e.to_ascii_lowercase(), resto));
    match esquema {
        Some((e, resto))
            if (e == "http" || e == "https")
                && !resto.is_empty()
                && !url.chars().any(char::is_whitespace)
                && url.len() <= 2048 =>
        {
            Ok(url.to_string())
        }
        _ => Err("o endereço da agenda começa com http:// ou https://".into()),
    }
}

// ---- A agenda do app ----

#[derive(Serialize, Deserialize)]
struct Cache {
    url: String,
    quando: u64,
    grupos: Vec<Grupo>,
}

#[derive(Default)]
struct Estado {
    url: Option<String>,
    grupos: Vec<Grupo>,
    atualizada: Option<u64>,
    erro: Option<String>,
    /// Numero -> nome (o primeiro da lista), para a ligacao que chega.
    nomes: HashMap<String, String>,
}

impl Estado {
    fn poe(&mut self, grupos: Vec<Grupo>, quando: Option<u64>) {
        self.nomes.clear();
        for c in grupos.iter().flat_map(|g| &g.itens) {
            self.nomes
                .entry(c.numero.clone())
                .or_insert_with(|| c.nome.clone());
        }
        self.grupos = grupos;
        self.atualizada = quando;
    }
}

pub struct Agenda {
    estado: Mutex<Estado>,
    /// O `agenda.json`; None num sistema sem pasta de cache.
    cache: Option<PathBuf>,
}

/// `agenda = ""` no arquivo e "sem agenda".
fn sem_vazio(url: Option<String>) -> Option<String> {
    url.filter(|u| !u.trim().is_empty())
}

/// A leitura pela rede com prazo: no Windows a pilha do sistema nao tem um, e
/// um servidor que aceita a conexao e nao responde pararia a agenda para
/// sempre. A thread que passou do prazo fica para tras e sai quando a rede
/// desistir.
fn busca_com_prazo(url: &str, prazo: Duration) -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = tx.send(crate::atualizador::texto_da_rede(&url));
    });
    let texto = rx
        .recv_timeout(prazo)
        .map_err(|_| "o servidor da agenda não respondeu a tempo".to_string())??;
    if texto.len() > MAXIMO_TEXTO {
        return Err("a resposta é grande demais para uma agenda".into());
    }
    Ok(texto)
}

fn trava<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Agenda {
    /// A agenda do endereco `url`, com a ultima lista lida dele (o cache).
    pub fn abre(url: Option<String>) -> Self {
        let cache = dirs::cache_dir().map(|p| p.join("hexagon-call").join("agenda.json"));
        Self::com_cache(url, cache)
    }

    fn com_cache(url: Option<String>, cache: Option<PathBuf>) -> Self {
        let url = sem_vazio(url);
        let a = Self {
            estado: Mutex::new(Estado {
                url: url.clone(),
                ..Estado::default()
            }),
            cache,
        };
        if let (Some(url), Some(c)) = (url, a.le_cache())
            && c.url == url
        {
            trava(&a.estado).poe(c.grupos, Some(c.quando));
        }
        a
    }

    fn le_cache(&self) -> Option<Cache> {
        let texto = std::fs::read_to_string(self.cache.as_ref()?).ok()?;
        serde_json::from_str(&texto).ok()
    }

    fn grava_cache(&self, c: &Cache) {
        let Some(caminho) = &self.cache else {
            return;
        };
        let r = caminho
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| {
                let texto = serde_json::to_string(c).map_err(std::io::Error::other)?;
                // Escreve ao lado e troca: quem le nunca pega a lista pela metade.
                let novo = caminho.with_extension("json.novo");
                std::fs::write(&novo, texto)?;
                std::fs::rename(&novo, caminho)
            });
        if let Err(e) = r {
            warn!("cache da agenda: {e}");
        }
    }

    pub fn url(&self) -> Option<String> {
        trava(&self.estado).url.clone()
    }

    /// Troca o endereco. Mudou: a lista de antes sai (era de outro lugar).
    pub fn muda_url(&self, url: Option<String>) -> bool {
        let url = sem_vazio(url);
        let mut e = trava(&self.estado);
        if e.url == url {
            return false;
        }
        *e = Estado {
            url,
            ..Estado::default()
        };
        true
    }

    /// Le a lista de novo, pela rede (bloqueia: fora da tarefa do telefone).
    pub fn atualiza(&self) -> Result<usize, String> {
        self.atualiza_com(|url| busca_com_prazo(url, PRAZO))
    }

    fn atualiza_com(
        &self,
        busca: impl FnOnce(&str) -> Result<String, String>,
    ) -> Result<usize, String> {
        let Some(url) = self.url() else {
            return Ok(0);
        };
        // O endereco do arquivo nao passou pela tela: confere aqui.
        let lida = endereco_valido(&url)
            .and_then(|u| busca(&u))
            .and_then(|texto| le(&texto));
        let mut e = trava(&self.estado);
        // O endereco mudou enquanto lia: esta lista ja nao vale.
        if e.url.as_deref() != Some(url.as_str()) {
            return Err("o endereço da agenda mudou".into());
        }
        match lida {
            Ok(grupos) => {
                let total = grupos.iter().map(|g| g.itens.len()).sum();
                let quando = agora();
                let cache = Cache {
                    url,
                    quando,
                    grupos: grupos.clone(),
                };
                e.poe(grupos, Some(quando));
                e.erro = None;
                drop(e);
                self.grava_cache(&cache);
                info!(contatos = total, "agenda lida");
                Ok(total)
            }
            Err(erro) => {
                warn!("agenda: {erro}");
                e.erro = Some(erro.clone());
                Err(erro)
            }
        }
    }

    pub fn vista(&self) -> AgendaVista {
        let e = trava(&self.estado);
        AgendaVista {
            configurada: e.url.is_some(),
            grupos: e.grupos.clone(),
            atualizada: e.atualizada,
            erro: e.erro.clone(),
        }
    }

    /// O nome de um numero na agenda.
    pub fn nome(&self, numero: &str) -> Option<String> {
        trava(&self.estado).nomes.get(numero).cloned()
    }
}

// ---- A presenca da agenda ----

/// Quantos ramais da agenda uma conta assina, no maximo (a maior filial tem
/// 196; "Todos" pega os primeiros da lista).
pub const PRESENCA_MAXIMO: usize = 250;
/// O espaco entre uma assinatura e outra: o PBX nao recebe a filial de uma
/// vez. Na bancada, 196 com 100 ms levaram 32 s, sem recusa por excesso.
pub const PRESENCA_ESPACO: Duration = Duration::from_millis(50);
/// Quanto um ramal fica assinado depois de sair da tela: trocar de aba e
/// voltar nao assina tudo de novo.
pub const PRESENCA_SOLTA: Duration = Duration::from_secs(60);

/// O que fazer agora com a presenca da agenda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Passo {
    Assina(String),
    Solta(String),
    /// Nada a fazer; olhar de novo depois disso (None: so com um aviso).
    Espera(Option<Duration>),
}

/// A presenca dos ramais da agenda que estao na tela (04/12): a filial
/// escolhida em Ramais, alem dos favoritos e recentes, que tem assinatura
/// propria. So decide; quem assina e solta e o telefone, um passo por vez.
#[derive(Debug, Default)]
pub struct Presencas {
    /// O que a tela mostra, na ordem dela (vazio: Ramais fechado).
    pedidos: Vec<String>,
    /// Assinados por causa da agenda.
    assinados: HashSet<String>,
    /// O PBX recusou ou encerrou (sem hint): nao se pede de novo.
    recusados: HashSet<String>,
    /// Quando cada assinado saiu da tela.
    saiu_em: HashMap<String, Instant>,
}

impl Presencas {
    /// A tela agora mostra `ramais` (so os que se assinam, ate o maximo).
    pub fn pede(&mut self, ramais: Vec<String>, agora: Instant) {
        let mut vistos = HashSet::new();
        self.pedidos = ramais
            .into_iter()
            .filter(|r| vistos.insert(r.clone()))
            .take(PRESENCA_MAXIMO)
            .collect();
        for r in &self.assinados {
            if self.pedidos.contains(r) {
                self.saiu_em.remove(r);
            } else {
                self.saiu_em.entry(r.clone()).or_insert(agora);
            }
        }
    }

    /// O proximo passo. `base`: o que ja esta assinado pelos favoritos e
    /// recentes, que nao se assina de novo nem se solta daqui.
    pub fn passo(&mut self, base: &HashSet<String>, agora: Instant) -> Passo {
        // Primeiro o que falta, na ordem da tela (o topo da lista antes).
        let falta = self.pedidos.iter().find(|r| {
            !self.assinados.contains(*r) && !self.recusados.contains(*r) && !base.contains(*r)
        });
        if let Some(r) = falta {
            return Passo::Assina(r.clone());
        }
        // Depois quem saiu da tela ha mais que o prazo.
        let vencido = self
            .saiu_em
            .iter()
            .find(|(_, t)| agora.saturating_duration_since(**t) >= PRESENCA_SOLTA)
            .map(|(r, _)| r.clone());
        if let Some(r) = vencido {
            self.saiu_em.remove(&r);
            self.assinados.remove(&r);
            // Os favoritos e recentes passaram a usar a mesma assinatura: fica.
            if !base.contains(&r) {
                return Passo::Solta(r);
            }
            return self.passo(base, agora);
        }
        Passo::Espera(
            self.saiu_em
                .values()
                .map(|t| PRESENCA_SOLTA.saturating_sub(agora.saturating_duration_since(*t)))
                .min(),
        )
    }

    /// O resultado de um `Assina`.
    pub fn assinou(&mut self, ramal: String, aceita: bool, agora: Instant) {
        if !aceita {
            self.recusados.insert(ramal);
            return;
        }
        // A tela pode ter mudado enquanto assinava.
        if !self.pedidos.contains(&ramal) {
            self.saiu_em.insert(ramal.clone(), agora);
        }
        self.assinados.insert(ramal);
    }

    /// Assinado pela agenda: os favoritos e recentes usam a mesma assinatura.
    pub fn tem(&self, ramal: &str) -> bool {
        self.assinados.contains(ramal)
    }

    /// O PBX encerrou a assinatura: nao se pede de novo.
    pub fn encerrada(&mut self, ramal: &str) {
        if self.assinados.remove(ramal) {
            self.saiu_em.remove(ramal);
            self.recusados.insert(ramal.to_string());
        }
    }

    /// A conta subiu de novo (outro `Ua`): as assinaturas se foram com o velho.
    pub fn zera(&mut self) {
        let pedidos = std::mem::take(&mut self.pedidos);
        *self = Self {
            pedidos,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O formato do portal de ramais: grupos com codigo, nome e os ramais (com
    /// o local, que se repete).
    const EM_GRUPOS: &str = r#"[
        {"codigo": 1, "nome": "LOJA CENTRO", "ramais": [
            {"nome": "ATENDIMENTO", "ramal": "1001", "local": "LOJA CENTRO"},
            {"nome": "  COMPRAS -  ANA ", "ramal": 1002, "local": "LOJA CENTRO"}
        ]},
        {"codigo": "9", "nome": "LOJA NORTE", "ramais": [
            {"nome": "SEM NUMERO", "ramal": null},
            {"nome": "COM LETRA", "ramal": "10x3"}
        ]},
        {"codigo": 3, "nome": "", "contatos": [{"nome": "", "numero": "(66) 3531-3465"}]}
    ]"#;

    #[test]
    fn le_os_grupos_do_portal_e_limpa_o_que_vem() {
        let g = le(EM_GRUPOS).unwrap();
        assert_eq!(g.len(), 2, "o grupo sem ninguem que se disque sai");
        assert_eq!(g[0].nome, "LOJA CENTRO");
        assert_eq!(
            g[0].itens,
            vec![
                Contato {
                    nome: "ATENDIMENTO".into(),
                    numero: "1001".into()
                },
                Contato {
                    nome: "COMPRAS - ANA".into(),
                    numero: "1002".into()
                },
            ]
        );
        assert_eq!(g[1].nome, SEM_GRUPO);
        assert_eq!(g[1].itens[0].numero, "6635313465");
        assert_eq!(g[1].itens[0].nome, "6635313465", "sem nome, o numero");
    }

    #[test]
    fn le_a_lista_plana_agrupando_na_ordem() {
        let g = le(r#"[
            {"nome": "A", "numero": "1001", "filial": "Norte"},
            {"nome": "B", "ramal": "1002", "grupo": "Sul"},
            {"nome": "C", "telefone": "1003", "local": "Norte"},
            {"nome": "D", "ramal": "1004"}
        ]"#)
        .unwrap();
        let nomes: Vec<_> = g.iter().map(|g| (g.nome.as_str(), g.itens.len())).collect();
        assert_eq!(nomes, vec![("Norte", 2), ("Sul", 1), (SEM_GRUPO, 1)]);
    }

    #[test]
    fn um_item_estranho_nao_derruba_a_lista() {
        let g = le(r#"[
            {"nome": "Ana", "ramal": "1001", "telefone": "6635313465", "grupo": "Norte", "local": "Sul"},
            {"nome": "Bia", "ramal": 1002.5, "numero": "1002"},
            {"nome": "Caio", "ramal": -5},
            {"nome": "Davi", "ramal": true},
            "solto",
            {"nome": "Eva", "ramal": "1001/1002"},
            {"nome": "Fabi", "telefone": "3531-3465 - 3531-3466"},
            {"nome": "Gui", "ramal": "*72"},
            {"nome": "Hugo", "ramal": "+55 (66) 3531-3465"},
            {"nome": "Ivo", "ramal": "55+66"}
        ]"#)
        .unwrap();
        let todos: Vec<_> = g
            .iter()
            .flat_map(|g| {
                g.itens
                    .iter()
                    .map(|c| (g.nome.as_str(), c.nome.as_str(), c.numero.as_str()))
            })
            .collect();
        assert_eq!(
            todos,
            vec![
                ("Norte", "Ana", "1001"),
                (SEM_GRUPO, "Bia", "1002"),
                (SEM_GRUPO, "Eva", "1001"),
                (SEM_GRUPO, "Fabi", "35313465"),
                (SEM_GRUPO, "Hugo", "+556635313465"),
            ]
        );
        // Em grupos, o item com ramal e telefone juntos tambem entra.
        let g = le(r#"[{"nome": "Loja", "ramais": [{"nome": "Ana", "ramal": "1001", "telefone": "1002"}]}]"#).unwrap();
        assert_eq!(g[0].itens[0].numero, "1001");
    }

    #[test]
    fn recusa_o_que_nao_e_agenda() {
        for ruim in [
            "",
            "{}",
            r#"{"ramais": []}"#,
            "<html></html>",
            r#"[{"ramais": 3}]"#,
            r#"[{"id": 1}]"#,
        ] {
            assert!(le(ruim).is_err(), "{ruim}");
        }
        assert_eq!(le("[]").unwrap(), Vec::new());
        let muitos = format!(
            "[{}]",
            vec![r#"{"nome":"x","ramal":"1"}"#; MAXIMO_CONTATOS + 1].join(",")
        );
        assert!(le(&muitos).is_err());
    }

    #[test]
    fn endereco_so_http_ou_https() {
        assert_eq!(
            endereco_valido("  http://servidor/api/ramais ").unwrap(),
            "http://servidor/api/ramais"
        );
        assert!(endereco_valido("HTTPS://pbx.exemplo.com.br/agenda.json").is_ok());
        for ruim in [
            "",
            "servidor/ramais",
            "file:///etc/passwd",
            "http://",
            "http://a b",
        ] {
            assert!(endereco_valido(ruim).is_err(), "{ruim}");
        }
    }

    fn pasta() -> PathBuf {
        let p = std::env::temp_dir().join(format!("hexagon-agenda-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn guarda_a_ultima_lista_e_a_mantem_quando_a_rede_falha() {
        let p = pasta();
        let cache = Some(p.join("agenda.json"));
        let url = Some("http://pbx.exemplo.com.br/agenda".to_string());
        let a = Agenda::com_cache(url.clone(), cache.clone());
        assert_eq!(a.atualiza_com(|_| Ok(EM_GRUPOS.into())), Ok(3));
        assert_eq!(a.nome("1002").as_deref(), Some("COMPRAS - ANA"));
        // Falhou: o erro aparece e a lista de antes fica.
        assert!(
            a.atualiza_com(|_| Err("o servidor respondeu 502".into()))
                .is_err()
        );
        let v = a.vista();
        assert_eq!(v.erro.as_deref(), Some("o servidor respondeu 502"));
        assert_eq!(v.grupos.len(), 2);
        // Abrindo de novo, sem rede: o cache.
        let b = Agenda::com_cache(url, cache.clone());
        assert_eq!(b.vista().grupos.len(), 2);
        assert!(b.vista().atualizada.is_some());
        // O cache de outro endereco nao vale.
        let c = Agenda::com_cache(Some("http://outro.exemplo.com.br/x".into()), cache);
        assert!(c.vista().grupos.is_empty());
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn trocar_o_endereco_limpa_e_a_lista_do_endereco_velho_nao_entra() {
        let a = Agenda::com_cache(Some("http://a.exemplo.com.br".into()), None);
        assert!(a.atualiza_com(|_| Ok(EM_GRUPOS.into())).is_ok());
        assert!(!a.muda_url(Some("http://a.exemplo.com.br".into())));
        assert!(a.muda_url(Some("http://b.exemplo.com.br".into())));
        assert!(a.vista().grupos.is_empty() && a.nome("1001").is_none());
        // A leitura que comecou no endereco velho termina depois da troca.
        let r = a.atualiza_com(|_| {
            a.muda_url(Some("http://c.exemplo.com.br".into()));
            Ok(EM_GRUPOS.into())
        });
        assert!(r.is_err() && a.vista().grupos.is_empty());
        // Sem endereco (ou com `agenda = ""`), nem vai a rede.
        for url in [None, Some("  ".to_string())] {
            let sem = Agenda::com_cache(url, None);
            assert_eq!(sem.atualiza_com(|_| unreachable!()), Ok(0));
            assert!(!sem.vista().configurada);
        }
        // Endereco errado no arquivo: o erro aparece, sem ir a rede.
        let errado = Agenda::com_cache(Some("servidor/ramais".into()), None);
        assert!(errado.atualiza_com(|_| unreachable!()).is_err());
        assert!(errado.vista().configurada && errado.vista().erro.is_some());
    }

    fn r(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn presenca_assina_na_ordem_da_tela_sem_repetir_a_base() {
        let t0 = Instant::now();
        let base: HashSet<String> = r(&["1002"]).into_iter().collect();
        let mut p = Presencas::default();
        assert_eq!(p.passo(&base, t0), Passo::Espera(None));
        p.pede(r(&["1001", "1002", "1003", "1001"]), t0);
        assert_eq!(p.passo(&base, t0), Passo::Assina("1001".into()));
        p.assinou("1001".into(), true, t0);
        // O 1002 ja e dos favoritos; o 1003 o PBX recusa (sem hint) e nao volta.
        assert_eq!(p.passo(&base, t0), Passo::Assina("1003".into()));
        p.assinou("1003".into(), false, t0);
        assert_eq!(p.passo(&base, t0), Passo::Espera(None));
        assert!(p.tem("1001") && !p.tem("1002") && !p.tem("1003"));
    }

    #[test]
    fn presenca_solta_um_minuto_depois_de_sair_da_tela() {
        let t0 = Instant::now();
        let base = HashSet::new();
        let mut p = Presencas::default();
        p.pede(r(&["1001", "1002"]), t0);
        for ramal in ["1001", "1002"] {
            assert_eq!(p.passo(&base, t0), Passo::Assina(ramal.into()));
            p.assinou(ramal.into(), true, t0);
        }
        // Saiu de Ramais: espera o prazo antes de soltar.
        p.pede(Vec::new(), t0);
        assert_eq!(p.passo(&base, t0), Passo::Espera(Some(PRESENCA_SOLTA)));
        // Voltou antes do prazo: o 1001 fica; o 1002 continua saindo.
        let t1 = t0 + Duration::from_secs(30);
        p.pede(r(&["1001"]), t1);
        let t2 = t0 + PRESENCA_SOLTA;
        assert_eq!(p.passo(&base, t2), Passo::Solta("1002".into()));
        assert_eq!(p.passo(&base, t2), Passo::Espera(None));
        assert!(p.tem("1001") && !p.tem("1002"));
    }

    #[test]
    fn presenca_nao_solta_o_que_a_base_passou_a_usar_e_zera_com_outro_ua() {
        let t0 = Instant::now();
        let mut p = Presencas::default();
        p.pede(r(&["1001"]), t0);
        assert_eq!(p.passo(&HashSet::new(), t0), Passo::Assina("1001".into()));
        p.assinou("1001".into(), true, t0);
        p.pede(Vec::new(), t0);
        // O 1001 virou favorito, usando a assinatura da agenda: nao se solta.
        let base: HashSet<String> = r(&["1001"]).into_iter().collect();
        assert_eq!(p.passo(&base, t0 + PRESENCA_SOLTA), Passo::Espera(None));
        // A tela mudou no meio da assinatura: o que chegou depois ja sai contando o prazo.
        p.pede(r(&["1005"]), t0);
        assert_eq!(p.passo(&HashSet::new(), t0), Passo::Assina("1005".into()));
        p.pede(Vec::new(), t0);
        p.assinou("1005".into(), true, t0);
        assert_eq!(
            p.passo(&HashSet::new(), t0),
            Passo::Espera(Some(PRESENCA_SOLTA))
        );
        // O PBX encerrou: nao volta. Outro Ua: tudo de novo, com o que a tela pede.
        p.pede(r(&["1005", "1006"]), t0);
        p.encerrada("1005");
        assert_eq!(p.passo(&HashSet::new(), t0), Passo::Assina("1006".into()));
        p.zera();
        assert_eq!(p.passo(&HashSet::new(), t0), Passo::Assina("1005".into()));
        // Mais que o maximo: so os primeiros.
        let muitos: Vec<String> = (0..PRESENCA_MAXIMO + 10)
            .map(|i| (10_000 + i).to_string())
            .collect();
        p.pede(muitos, t0);
        assert_eq!(p.pedidos.len(), PRESENCA_MAXIMO);
    }
}
