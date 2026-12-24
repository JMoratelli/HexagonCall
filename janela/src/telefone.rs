//! O telefone por tras da janela: um `Ua` do motor por conta, as ligacoes em
//! andamento e a ponte com a tela. Cada evento do motor vira um `Aviso` para a
//! tela (pelo evento "telefone" do Tauri); o que acaba vai para o historico em
//! texto (`guarda`).
//!
//! Uma ligacao por vez, como no prototipo: chegando outra durante uma
//! ligacao, ela e recusada (486) e entra no historico como perdida.

use crate::gravacao::Gravacoes;
use crate::guarda::{
    AtenderSozinho, ChaveHistorico, Guarda, ItemConversa, ItemHistorico, OndeASenha, Preferencias,
    Sons, agora,
};
use crate::musica::Musica;
use crate::notificacao::Notificacoes;
use motor::midia::{Destino, Fonte, Silencio};
use motor::{Evento, Opcoes, Registro, Ua};
use nucleo::conta::Conta;
use nucleo::ligacao::Fim;
use nucleo::presenca::Presenca;
use serde::{Deserialize, Serialize};
use som::tom::{Estilo, Tom};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::{debug, info, warn};

/// O que vai (microfone) e o que volta (alto-falante) numa ligacao, o
/// medidor de silencio do microfone e o que nao abriu. Sem microfone ou sem
/// alto-falante a ligacao segue em silencio daquele lado, com o aviso na
/// tela: recusar o atender deixaria quem liga tocando sem resposta.
struct Audios {
    fonte: Box<dyn Fonte>,
    destino: Box<dyn Destino>,
    medidor: Option<som::Medidor>,
    faltando: Faltando,
    /// O que o alto-falante tocou, para o microfone tirar o eco (e o
    /// microfone trocado no meio da ligacao tambem).
    referencia: som::eco::Referencia,
}

/// O dispositivo que nao abriu, com o motivo.
#[derive(Debug, Clone, Default)]
struct Faltando {
    microfone: Option<String>,
    alto_falante: Option<String>,
}

/// O tom que toca no alto-falante da voz e de qual ligacao. A geracao muda a
/// cada pedido: o tom que termina de abrir depois de outro pedido (atenderam
/// enquanto o chamando abria) e largado, e o que toca uma vez so se larga
/// sozinho se ninguem pediu outro no meio.
#[derive(Default)]
struct Tons {
    geracao: u64,
    /// A ligacao do ultimo tom pedido, enquanto ele vale.
    de: Option<String>,
    /// O ultimo tom pedido repete (chamando, chamada em espera).
    repete: bool,
    tocador: Option<som::toque::Tocador>,
}

/// Segundos de silencio absoluto no microfone ate avisar "nao te ouco".
const SILENCIO_PARA_AVISAR: u32 = 8;

pub struct Telefone {
    app: AppHandle,
    guarda: Guarda,
    linhas: Mutex<Vec<Linha>>,
    chamadas: Mutex<HashMap<String, Chamada>>,
    /// As duas ligacoes da conferencia a tres (`motor::conferencia`), enquanto
    /// ela durar.
    conferencia: Mutex<Option<(String, String, motor::conferencia::Controle)>>,
    notificacoes: Notificacoes,
    /// O medidor do microfone da ligacao em andamento.
    medidor: Mutex<Option<som::Medidor>>,
    /// O toque de quem liga, enquanto toca (largar devolve o volume).
    tocador: Mutex<Option<som::toque::Tocador>>,
    /// O tom da ligacao (chamando, ocupado, fim, chamada em espera).
    tons: Mutex<Tons>,
    /// O volume da voz (Ajustes -> Audio), o mesmo em todo alto-falante de
    /// ligacao aberto: mudar vale na hora, tambem no meio da ligacao.
    volume_voz: som::reforco::Volume,
    /// A agenda de ramais (so leitura), lida do endereco das preferencias.
    agenda: crate::agenda::Agenda,
    /// A presenca dos ramais da agenda que estao na tela, o `Ua` em que foram
    /// assinados e o aviso para o vigia dela (`vigia_presenca_da_agenda`).
    presencas_agenda: Mutex<crate::agenda::Presencas>,
    ua_da_agenda: Mutex<Option<std::sync::Weak<Ua>>>,
    acorda_presenca: tokio::sync::Notify,
    /// O teste do microfone (Ajustes) esta rodando.
    testando: std::sync::atomic::AtomicBool,
    /// O que a ligacao pausou (musica, video), para retomar ao desligar.
    musica: Musica,
    /// A pasta das gravacoes; None num sistema sem pasta de dados.
    gravacoes: Option<Gravacoes>,
    /// O ultimo estado de cada ramal assinado (Ramais), para a tela reaberta.
    presencas: Mutex<HashMap<String, Presenca>>,
    /// Fila, grupo de ramais, siga-me: tocaram com a presenca Offline
    /// (`Guarda::sem_presenca`).
    sem_presenca: Mutex<BTreeSet<String>>,
    /// As perdidas que ninguem viu ainda (o ponto da bandeja, `perdidas.rs`).
    perdidas: Mutex<u32>,
    /// Uma vez por vez para mostrar as perdidas (contar, zerar, reaplicar): o
    /// que sai na bandeja e na tela e sempre o numero de agora. A thread
    /// principal nunca pega esta trava (a bandeja espera por ela).
    publica: Mutex<()>,
}

/// Quantos ramais a conta principal assina, no maximo.
const RAMAIS_ASSINADOS: usize = 50;

/// O jeito curto da presenca, para a tela.
fn presenca_da_tela(p: Presenca) -> &'static str {
    match p {
        Presenca::Livre => "livre",
        Presenca::EmLigacao => "ocupado",
        Presenca::Chamando => "tocando",
        Presenca::Offline => "offline",
        Presenca::Desconhecida => "desconhecida",
    }
}

/// So digitos, ate 6: um ramal. Numero de fora nao tem presenca no PBX.
fn e_ramal(r: &str) -> bool {
    !r.is_empty() && r.len() <= 6 && r.chars().all(|c| c.is_ascii_digit())
}

/// O que a exclusao do historico tirou.
#[derive(Debug, Clone, Serialize)]
pub struct Exclusao {
    pub ligacoes: usize,
    pub gravacoes: usize,
}

struct Linha {
    conta: Conta,
    ua: Option<Arc<Ua>>,
    registro: EstadoRegistro,
    detalhe: Option<String>,
    /// A ultima falha foi de rede (sem resposta do PBX), nao uma recusa: so
    /// essa se tenta de novo sozinha. Recusa de senha repetida faz o
    /// fail2ban do PBX bloquear o IP.
    falha_de_rede: bool,
    /// A ultima resposta do PBX a sonda: em quantos ms e quando.
    pbx: Option<(u32, u64)>,
    /// Sondas seguidas sem resposta.
    sem_resposta: u32,
    /// Desde quando o PBX nao responde (sonda ou registro sem resposta); some
    /// quando a conta registra de novo.
    fora_desde: Option<u64>,
    /// Ramais com presenca assinada pelo `Ua` de agora.
    assinadas: HashSet<String>,
}

/// Sondas seguidas sem resposta (uns 10 s, com a reconferencia de 5 s) para a
/// conta aparecer "sem resposta do PBX" e subir de novo.
const SEM_RESPOSTA: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EstadoRegistro {
    Iniciando,
    Registrado,
    Falhou,
    /// A conta so liga e manda mensagem (registra = false).
    SemRegistro,
    SemSenha,
    Parada,
}

struct Chamada {
    conta: String,
    entrada: bool,
    ramal: String,
    nome: Option<String>,
    atendida: bool,
    inicio: u64,
    atendida_em: Option<u64>,
    mudo: bool,
    espera: bool,
    /// O outro lado pos em espera.
    espera_deles: bool,
    /// Microfone ou alto-falante que nao abriu nesta ligacao.
    faltando: Faltando,
    /// O arquivo da gravacao, se esta gravando.
    gravacao: Option<String>,
    /// A referencia do eco desta ligacao (o microfone trocado usa a mesma).
    referencia: Option<som::eco::Referencia>,
    /// O fim que o app decidiu (recusada pelo nao perturbe), no lugar do texto
    /// do motor no historico.
    motivo: Option<&'static str>,
}

/// O fim no historico de uma ligacao recusada pelo nao perturbe (a tela
/// reconhece por este texto).
const FIM_NAO_PERTURBE: &str = "Não perturbe";
/// O fim no historico da que chegou com outra ligacao em andamento (recusada
/// como ocupado, sem ninguem escolher): conta como perdida.
const FIM_EM_OUTRA: &str = "Em outra ligação";

/// Uma conta como a tela mostra.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContaVista {
    pub id: String,
    pub usuario: String,
    pub dominio: String,
    pub porta: u16,
    pub nome: Option<String>,
    pub registra: bool,
    pub principal: bool,
    pub registro: EstadoRegistro,
    pub detalhe: Option<String>,
    pub senha: Option<OndeASenha>,
    /// O PBX respondeu a ultima sonda em tantos ms (None: ainda nao respondeu).
    pub pbx_ms: Option<u32>,
    /// Quando respondeu pela ultima vez (segundos desde 1970).
    pub pbx_em: Option<u64>,
    /// O PBX parou de responder (duas sondas seguidas).
    pub sem_resposta: bool,
    /// A ultima falha do registro foi de rede (sem resposta), nao recusa.
    pub falha_de_rede: bool,
    /// Desde quando o PBX nao responde (segundos desde 1970).
    pub fora_desde: Option<u64>,
}

/// A ligacao em andamento, para a tela se recompor (janela reaberta).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChamadaVista {
    pub id: String,
    pub conta: String,
    pub entrada: bool,
    pub ramal: String,
    pub nome: Option<String>,
    pub atendida: bool,
    pub desde: u64,
    pub gravando: bool,
}

/// Outra entrada que esta captando som, para a tela sugerir.
#[derive(Debug, Clone, Serialize)]
pub struct Alternativa {
    pub id: String,
    pub nome: String,
}

/// Um toque de quem liga, para a lista das configuracoes.
#[derive(Debug, Clone, Serialize)]
pub struct ToqueVista {
    pub id: &'static str,
    pub nome: &'static str,
    pub forte: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Estado {
    /// O idioma da tela ("pt" ou "en"): em ingles, a `ui/idioma.js` traduz.
    pub idioma: crate::idioma::Idioma,
    pub contas: Vec<ContaVista>,
    pub chamada: Option<ChamadaVista>,
    pub historico: Vec<ItemHistorico>,
    pub conversas: Vec<ItemConversa>,
    pub preferencias: Preferencias,
    /// O arquivo de preferencias existe e nao abre: o motivo, para a tela
    /// mostrar (ai a trava fica ligada e nada se grava por cima).
    pub erro_preferencias: Option<String>,
    pub tem_chaveiro: bool,
    pub pasta: String,
    /// A pasta do registro em arquivo (registro.rs).
    pub registro: Option<String>,
    pub toques: Vec<ToqueVista>,
    /// Os nomes dados aos ramais aqui (Ramais, o lapis).
    pub apelidos: std::collections::BTreeMap<String, String>,
    /// Os numeros fixados no topo de Ramais (`favoritos.txt`).
    pub favoritos: Vec<String>,
    /// Ramal -> livre, ocupado, tocando, offline, desconhecida.
    pub presencas: HashMap<String, &'static str>,
    /// As perdidas que ninguem viu ainda (o numero em Chamadas, no menu).
    pub perdidas: u32,
    pub agenda: crate::agenda::AgendaVista,
}

/// O que chega na tela.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "tipo", rename_all = "kebab-case")]
pub enum Aviso {
    Contas {
        contas: Vec<ContaVista>,
    },
    /// A sonda do PBX de uma conta, a cada resposta (ou falta dela).
    Pbx {
        conta: String,
        #[serde(rename = "pbxMs")]
        pbx_ms: Option<u32>,
        #[serde(rename = "pbxEm")]
        pbx_em: Option<u64>,
        #[serde(rename = "semResposta")]
        sem_resposta: bool,
    },
    Recebendo {
        id: String,
        conta: String,
        ramal: String,
        nome: Option<String>,
        /// Chegou com outra ligacao atendida (chamada em espera): toca
        /// discreta, e atender poe a outra em espera.
        espera: bool,
    },
    /// A conferencia a tres comecou (`sim`) ou acabou (uma das duas saiu).
    Conferencia {
        a: String,
        b: String,
        sim: bool,
    },
    /// Nos pusemos (`sim`) ou tiramos a ligacao da espera, pela tela ou pelo
    /// telefone (ligar ou atender com outra em andamento, alternar).
    Segurada {
        id: String,
        sim: bool,
    },
    /// A que chegou foi atendida sozinha (Automacoes): a tela diz por que.
    AtendeuSozinho {
        id: String,
    },
    Tocando {
        id: String,
    },
    Atendida {
        id: String,
        codec: String,
        gravando: bool,
    },
    Espera {
        id: String,
        sim: bool,
    },
    /// O microfone so manda silencio (`silencio`) ou voltou a mandar som. Com
    /// silencio, o diagnostico: mudo no sistema, ou outras entradas captando.
    Microfone {
        id: String,
        silencio: bool,
        mudo: bool,
        alternativas: Vec<Alternativa>,
    },
    /// O teste do microfone (Ajustes): o nivel a cada 100 ms, e o fim.
    Nivel {
        db: f32,
        mudo: bool,
        fim: bool,
        erro: Option<String>,
    },
    Encerrada {
        id: String,
        item: ItemHistorico,
    },
    Mensagem {
        item: ItemConversa,
    },
    Presenca {
        ramal: String,
        estado: &'static str,
    },
    /// "Responder" no aviso da mensagem: a tela abre a conversa.
    AbreConversa {
        ramal: String,
    },
    /// A voz de cada lado na ligacao atendida, de 80 em 80 ms: o pico desde o
    /// aviso anterior, de 0 a 32767 (o favo respira com a do outro lado; a
    /// sua aparece no botao Mudo).
    Voz {
        id: String,
        eu: u16,
        ele: u16,
    },
    /// A qualidade da ligacao atendida, de 2 em 2 s (`nucleo::qualidade`).
    Qualidade {
        id: String,
        /// 3 boa, 2 fraca, 1 ruim.
        nivel: u8,
        /// A nota (MOS), de 1 a 4,5.
        mos: f32,
        /// A perda do que chega, em por cento.
        perda: u32,
        #[serde(rename = "variacaoMs")]
        variacao_ms: u32,
        /// A resposta mais lenta da sonda nos ultimos 10 s; None se faltou uma.
        #[serde(rename = "pbxMs")]
        pbx_ms: Option<u32>,
    },
    /// As perdidas que ninguem viu ainda (0: foram vistas).
    Perdidas {
        n: u32,
    },
    /// "Ligar de volta" no aviso da perdida: a tela liga, como no botao dela.
    Liga {
        ramal: String,
    },
    /// O clique no aviso da perdida: a tela vai para Chamadas.
    AbreChamadas,
    /// O microfone ou o alto-falante nao abriu: a ligacao segue em silencio
    /// daquele lado. `None` nos dois e "voltou" (trocou o microfone).
    SemAudio {
        id: String,
        microfone: Option<String>,
        #[serde(rename = "altoFalante")]
        alto_falante: Option<String>,
    },
    /// Um erro sem tela de origem (o atender pela notificacao).
    Erro {
        texto: String,
    },
    /// A agenda foi lida de novo (ou falhou).
    Agenda {
        agenda: crate::agenda::AgendaVista,
    },
}

/// O cadastro de uma conta, como vem da tela.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormConta {
    /// A conta que esta sendo editada; None e conta nova.
    pub id_antigo: Option<String>,
    pub usuario: String,
    pub dominio: String,
    pub porta: u16,
    pub nome: Option<String>,
    pub registra: bool,
    /// As ligacoes saem por ela (tira a marca das outras).
    #[serde(default)]
    pub principal: bool,
    /// Vazio mantem a senha que ja estava.
    pub senha: Option<String>,
}

fn trava<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Telefone {
    pub fn novo(app: AppHandle, guarda: Guarda) -> Arc<Self> {
        let flavor = guarda.preferencias().flavor;
        let agenda = crate::agenda::Agenda::abre(guarda.preferencias().agenda);
        let sem_presenca = guarda.sem_presenca();
        let volume_voz = som::reforco::Volume::novo(guarda.preferencias().volume_voz);
        Arc::new(Self {
            app,
            guarda,
            linhas: Mutex::new(Vec::new()),
            chamadas: Mutex::new(HashMap::new()),
            conferencia: Mutex::new(None),
            notificacoes: Notificacoes::nova(flavor),
            medidor: Mutex::new(None),
            tocador: Mutex::new(None),
            tons: Mutex::new(Tons::default()),
            volume_voz,
            agenda,
            presencas_agenda: Mutex::new(crate::agenda::Presencas::default()),
            ua_da_agenda: Mutex::new(None),
            acorda_presenca: tokio::sync::Notify::new(),
            testando: std::sync::atomic::AtomicBool::new(false),
            musica: Musica::default(),
            gravacoes: Gravacoes::abre().map_err(|e| warn!("gravacoes: {e}")).ok(),
            presencas: Mutex::new(HashMap::new()),
            sem_presenca: Mutex::new(sem_presenca),
            perdidas: Mutex::new(0),
            publica: Mutex::new(()),
        })
    }

    pub fn guarda(&self) -> &Guarda {
        &self.guarda
    }

    /// Exclui ligacoes do historico (a tela confirmou) e, se pedido, as
    /// gravacoes delas.
    pub fn exclui_historico(
        &self,
        chaves: &[ChaveHistorico],
        com_gravacoes: bool,
    ) -> Result<Exclusao, String> {
        let sairam = self.guarda.exclui_historico(chaves)?;
        let mut gravacoes = 0;
        if com_gravacoes && let Some(g) = self.gravacoes.as_ref() {
            let soltas = sairam
                .itens
                .iter()
                .filter_map(|i| i.gravacao.as_deref())
                .filter(|a| !sairam.gravacoes_em_uso.contains(*a));
            for a in soltas {
                match g.apaga(a) {
                    Ok(()) => gravacoes += 1,
                    Err(e) => warn!("excluir a gravacao: {e}"),
                }
            }
        }
        info!(
            ligacoes = sairam.itens.len(),
            gravacoes, "historico excluido"
        );
        Ok(Exclusao {
            ligacoes: sairam.itens.len(),
            gravacoes,
        })
    }

    /// Da (ou tira) o nome de um ramal; devolve todos.
    pub fn grava_nome(
        &self,
        ramal: &str,
        nome: &str,
    ) -> Result<std::collections::BTreeMap<String, String>, String> {
        self.guarda.grava_nome(ramal, nome)
    }

    /// Fixa ou tira um numero do topo de Ramais; devolve todos. O fixado ganha
    /// a presenca na hora (os favoritos vem antes dos outros nas assinaturas).
    pub fn favorita(self: &Arc<Self>, ramal: &str, sim: bool) -> Result<Vec<String>, String> {
        let favoritos = self.guarda.marca_favorito(ramal, sim)?;
        if sim {
            let principal = {
                let linhas = trava(&self.linhas);
                linhas
                    .iter()
                    .find(|l| l.conta.principal && l.registro == EstadoRegistro::Registrado)
                    .or_else(|| {
                        linhas
                            .iter()
                            .find(|l| l.registro == EstadoRegistro::Registrado)
                    })
                    .map(|l| l.conta.id())
            };
            if let Some(conta) = principal {
                self.assina_novo(&conta, ramal.trim());
            }
        }
        Ok(favoritos)
    }

    /// Assina a presenca dos favoritos e dos ramais conhecidos (historico e
    /// conversas, os mais recentes primeiro) pela conta principal, cada um uma
    /// vez por `Ua`.
    async fn assina_presencas(self: Arc<Self>, conta: String, novos: Option<Vec<String>>) {
        let (ua, meus, ja) = {
            let linhas = trava(&self.linhas);
            let principal = linhas
                .iter()
                .find(|l| l.conta.principal && l.registro == EstadoRegistro::Registrado)
                .or_else(|| {
                    linhas
                        .iter()
                        .find(|l| l.registro == EstadoRegistro::Registrado)
                });
            let Some(p) = principal.filter(|p| p.conta.id() == conta) else {
                return;
            };
            let meus: HashSet<String> = linhas.iter().map(|l| l.conta.usuario.clone()).collect();
            (p.ua.clone(), meus, p.assinadas.clone())
        };
        let Some(ua) = ua else { return };
        let candidatos = novos.unwrap_or_else(|| {
            let mut quem: Vec<(u64, String)> = self
                .guarda
                .historico()
                .into_iter()
                .map(|h| (h.quando, h.ramal))
                .chain(
                    self.guarda
                        .conversas()
                        .into_iter()
                        .map(|c| (c.quando, c.ramal)),
                )
                .collect();
            quem.sort_by_key(|q| std::cmp::Reverse(q.0));
            self.guarda
                .favoritos()
                .into_iter()
                .chain(quem.into_iter().map(|(_, r)| r))
                .collect()
        });
        let mut vistos = HashSet::new();
        let ramais: Vec<String> = candidatos
            .into_iter()
            .filter(|r| e_ramal(r) && !meus.contains(r) && vistos.insert(r.clone()))
            .take(RAMAIS_ASSINADOS)
            .filter(|r| !ja.contains(r))
            .collect();
        for ramal in ramais {
            if let Some(l) = trava(&self.linhas)
                .iter_mut()
                .find(|l| l.conta.id() == conta)
            {
                l.assinadas.insert(ramal.clone());
            }
            // A agenda ja assinou: a mesma assinatura serve (e ela nao solta
            // o que os favoritos e recentes usam).
            if trava(&self.presencas_agenda).tem(&ramal) {
                continue;
            }
            if let Err(e) = ua.assina_presenca(&ramal).await {
                debug!(%ramal, "presenca: {e}");
            }
        }
    }

    /// A tela mostra estes ramais da agenda (a filial em Ramais; nenhum: saiu
    /// de la ou escondeu a janela).
    pub fn ve_ramais(&self, ramais: Vec<String>) {
        // O proprio ramal o motor ja assina (assina_propria).
        let meus: HashSet<String> = trava(&self.linhas)
            .iter()
            .map(|l| l.conta.usuario.clone())
            .collect();
        let ramais = ramais
            .into_iter()
            .filter(|r| e_ramal(r) && !meus.contains(r))
            .collect();
        trava(&self.presencas_agenda).pede(ramais, Instant::now());
        self.acorda_presenca.notify_one();
    }

    /// Assina e solta a presenca da agenda, um passo por vez e espacado
    /// (`agenda::Presencas` decide), na conta principal registrada.
    async fn vigia_presenca_da_agenda(self: Arc<Self>) {
        use crate::agenda::{PRESENCA_ESPACO, Passo};
        loop {
            let (ua, base) = {
                let linhas = trava(&self.linhas);
                linhas
                    .iter()
                    .find(|l| l.conta.principal && l.registro == EstadoRegistro::Registrado)
                    .or_else(|| {
                        linhas
                            .iter()
                            .find(|l| l.registro == EstadoRegistro::Registrado)
                    })
                    .map_or((None, HashSet::new()), |l| {
                        (l.ua.clone(), l.assinadas.clone())
                    })
            };
            let passo = match &ua {
                Some(ua) => {
                    // Outro Ua (a conta subiu de novo, ou a principal mudou): de novo.
                    let mut era = trava(&self.ua_da_agenda);
                    let mesmo = era
                        .as_ref()
                        .and_then(std::sync::Weak::upgrade)
                        .is_some_and(|u| Arc::ptr_eq(&u, ua));
                    if !mesmo {
                        trava(&self.presencas_agenda).zera();
                        *era = Some(Arc::downgrade(ua));
                    }
                    drop(era);
                    trava(&self.presencas_agenda).passo(&base, Instant::now())
                }
                None => Passo::Espera(None),
            };
            match (passo, ua) {
                (Passo::Assina(ramal), Some(ua)) => {
                    let r = ua.assina_presenca(&ramal).await;
                    if let Err(e) = &r {
                        debug!(%ramal, "presenca da agenda: {e}");
                    }
                    trava(&self.presencas_agenda).assinou(ramal, r.is_ok(), Instant::now());
                    tokio::time::sleep(PRESENCA_ESPACO).await;
                }
                (Passo::Solta(ramal), Some(ua)) => {
                    if let Err(e) = ua.cancela_presenca(&ramal).await {
                        debug!(%ramal, "soltar a presenca da agenda: {e}");
                    }
                    tokio::time::sleep(PRESENCA_ESPACO).await;
                }
                (Passo::Espera(prazo), _) => {
                    let aviso = self.acorda_presenca.notified();
                    match prazo {
                        Some(d) => {
                            let _ = tokio::time::timeout(d, aviso).await;
                        }
                        None => aviso.await,
                    }
                }
                // Assina ou Solta sem Ua nao acontece (sem Ua, o passo e Espera).
                (_, None) => self.acorda_presenca.notified().await,
            }
        }
    }

    /// A presenca como a tela mostra: Offline de um numero que ja tocou com
    /// ela (fila, grupo, siga-me) fica sem estado, porque ligar funciona.
    fn presenca_vista(&self, ramal: &str, p: Presenca) -> &'static str {
        if p == Presenca::Offline && trava(&self.sem_presenca).contains(ramal) {
            return presenca_da_tela(Presenca::Desconhecida);
        }
        presenca_da_tela(p)
    }

    /// Uma ligacao nossa tocou para um numero que o PBX diz Offline: e fila,
    /// grupo de ramais ou siga-me, nao um aparelho so. So pelo 180: o correio
    /// de voz de um aparelho desligado atende direto, e o recado de
    /// "indisponivel" vem como 183 (audio antes de atender); nenhum dos dois
    /// pode apagar o Offline dele.
    fn tocou_sem_aparelho(&self, id: &str) {
        let Some(ramal) = trava(&self.chamadas)
            .get(id)
            .filter(|c| !c.entrada)
            .map(|c| c.ramal.clone())
        else {
            return;
        };
        if trava(&self.presencas).get(&ramal) != Some(&Presenca::Offline)
            || !trava(&self.sem_presenca).insert(ramal.clone())
        {
            return;
        }
        if let Err(e) = self.guarda.marca_sem_presenca(&ramal) {
            warn!("sem-presenca: {e}");
        }
        let estado = self.presenca_vista(&ramal, Presenca::Offline);
        self.avisa(Aviso::Presenca { ramal, estado });
    }

    /// Uma ligacao chegou e ninguem atendeu (a que o nao perturbe recusou e a
    /// que chegou com outra em andamento tambem): conta no ponto da bandeja e,
    /// fora do nao perturbe, vai para o aviso com "Ligar de volta". A recusada
    /// por quem usa nao conta: foi escolha dela. Conta mesmo com a janela na
    /// frente: quem trouxe a janela pode ter sido o proprio toque, com ninguem
    /// na mesa. Quem zera e a tela, quando alguem mexe nela em Chamadas.
    fn perdeu(&self, item: &ItemHistorico, avisar: bool) {
        let _vez = trava(&self.publica);
        let n = {
            let mut p = trava(&self.perdidas);
            *p = p.saturating_add(1);
            *p
        };
        crate::perdidas::mostra(&self.app, self.guarda.preferencias().flavor, n);
        self.avisa(Aviso::Perdidas { n });
        if avisar {
            let nome = self
                .guarda
                .nomes()
                .remove(&item.ramal)
                .or_else(|| self.agenda.nome(&item.ramal))
                .or_else(|| item.nome.clone());
            self.notificacoes
                .perdida(&self.app, &item.ramal, nome.as_deref());
        }
    }

    /// Alguem mexeu na tela de Chamadas: as perdidas foram vistas, e o ponto, o
    /// numero e os avisos delas saem.
    pub fn viu_perdidas(&self) {
        let _vez = trava(&self.publica);
        if std::mem::take(&mut *trava(&self.perdidas)) == 0 {
            return;
        }
        crate::perdidas::mostra(&self.app, self.guarda.preferencias().flavor, 0);
        self.notificacoes.fecha_perdidas();
        self.avisa(Aviso::Perdidas { n: 0 });
    }

    /// O flavor mudou pela tela: o icone e a dica da bandeja (com o ponto das
    /// perdidas, se houver) passam para o novo.
    pub fn flavor_mudou(&self) {
        let _vez = trava(&self.publica);
        let n = *trava(&self.perdidas);
        crate::perdidas::mostra(&self.app, self.guarda.preferencias().flavor, n);
    }

    /// Le a agenda agora e a cada `agenda::PERIODO` (sem endereco, nem vai a
    /// rede).
    async fn vigia_agenda(self: Arc<Self>) {
        loop {
            self.atualiza_agenda().await;
            tokio::time::sleep(crate::agenda::PERIODO).await;
        }
    }

    /// Le a agenda de novo e avisa a tela, deu certo ou nao.
    pub async fn atualiza_agenda(self: &Arc<Self>) -> crate::agenda::AgendaVista {
        let tel = Arc::clone(self);
        if let Err(e) = tauri::async_runtime::spawn_blocking(move || tel.agenda.atualiza()).await {
            warn!("agenda: {e}");
        }
        let agenda = self.agenda.vista();
        self.avisa(Aviso::Agenda {
            agenda: agenda.clone(),
        });
        agenda
    }

    /// O endereco da agenda mudou (Ajustes): a lista e a do endereco novo.
    pub async fn agenda_mudou(self: &Arc<Self>, url: Option<String>) -> crate::agenda::AgendaVista {
        if self.agenda.muda_url(url) {
            self.atualiza_agenda().await
        } else {
            self.agenda.vista()
        }
    }

    /// Mostra de novo as perdidas (a janela voltou da bandeja: no Windows o
    /// botao da barra de tarefas e outro, sem o ponto).
    pub fn reaplica_perdidas(&self) {
        let _vez = trava(&self.publica);
        let n = *trava(&self.perdidas);
        if n > 0 {
            crate::perdidas::mostra(&self.app, self.guarda.preferencias().flavor, n);
        }
    }

    /// "Ligar de volta" no aviso da perdida.
    pub fn liga_de_volta(&self, ramal: &str) {
        self.avisa(Aviso::Liga {
            ramal: ramal.to_string(),
        });
    }

    /// O clique no corpo do aviso da perdida.
    pub fn abre_chamadas(&self) {
        self.avisa(Aviso::AbreChamadas);
    }

    /// Um ramal novo (ligou ou mandou mensagem): assina a presenca dele.
    fn assina_novo(self: &Arc<Self>, conta: &str, ramal: &str) {
        let tel = Arc::clone(self);
        let (conta, ramal) = (conta.to_string(), ramal.to_string());
        tauri::async_runtime::spawn(tel.assina_presencas(conta, Some(vec![ramal])));
    }

    /// "Responder" no aviso da mensagem: a tela abre a conversa.
    pub fn abre_conversa(&self, ramal: &str) {
        self.avisa(Aviso::AbreConversa {
            ramal: ramal.to_string(),
        });
    }

    /// A janela esta na frente de quem usa: a mensagem nova nao precisa do
    /// aviso do sistema.
    fn janela_na_frente(&self) -> bool {
        self.app
            .get_webview_window("principal")
            .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
    }

    pub fn gravacoes(&self) -> Result<&Gravacoes, String> {
        self.gravacoes
            .as_ref()
            .ok_or_else(|| "sem pasta para as gravações neste sistema".into())
    }

    /// Apaga as gravacoes mais velhas que a retencao escolhida (ao abrir e a
    /// cada 6 horas). Diminuir a retencao na tela pede confirmacao antes.
    async fn vigia_gravacoes(self: Arc<Self>) {
        loop {
            match (self.gravacoes.as_ref(), self.guarda.retencao_salva()) {
                (Some(g), Some(dias)) => {
                    g.aplica_retencao(dias);
                }
                (Some(_), None) => {
                    warn!("retencao das gravacoes parada: preferencias.toml nao abre ou nao vale");
                }
                (None, _) => {}
            }
            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        }
    }

    /// Comeca a gravar a ligacao que acabou de ser atendida.
    fn comeca_gravacao(&self, id: &str) -> bool {
        let Some((inicio, entrada, ramal, nome)) = trava(&self.chamadas)
            .get(id)
            .map(|c| (c.inicio, c.entrada, c.ramal.clone(), c.nome.clone()))
        else {
            return false;
        };
        let resultado = self.gravacoes().and_then(|g| {
            let (arquivo, gravacao) = g.nova(inicio, entrada, &ramal, nome.as_deref())?;
            self.ua_da_chamada(id)?
                .grava(id, Some(Box::new(gravacao)))
                .map_err(|e| e.to_string())?;
            Ok(arquivo)
        });
        match resultado {
            Ok(arquivo) => {
                info!(%id, %arquivo, "gravando");
                if let Some(c) = trava(&self.chamadas).get_mut(id) {
                    c.gravacao = Some(arquivo);
                }
                true
            }
            Err(e) => {
                warn!(%id, "a gravacao nao comecou: {e}");
                self.avisa_erro(format!("A gravação não começou: {e}"));
                false
            }
        }
    }

    /// Le as contas do disco, liga cada uma e fica vigiando a rede.
    pub async fn comeca(self: &Arc<Self>) {
        let tel = Arc::clone(self);
        tauri::async_runtime::spawn(async move { tel.vigia_rede().await });
        let tel = Arc::clone(self);
        tauri::async_runtime::spawn(async move { tel.vigia_gravacoes().await });
        let tel = Arc::clone(self);
        tauri::async_runtime::spawn(async move { tel.vigia_agenda().await });
        let tel = Arc::clone(self);
        tauri::async_runtime::spawn(async move { tel.vigia_presenca_da_agenda().await });
        let contas = match self.guarda.contas() {
            Ok(c) => c,
            Err(e) => {
                warn!("contas: {e}");
                Vec::new()
            }
        };
        *trava(&self.linhas) = contas
            .iter()
            .map(|c| Linha {
                conta: c.clone(),
                ua: None,
                registro: EstadoRegistro::Iniciando,
                detalhe: None,
                falha_de_rede: false,
                pbx: None,
                sem_resposta: 0,
                fora_desde: None,
                assinadas: HashSet::new(),
            })
            .collect();
        self.avisa_contas();
        for conta in contas {
            self.liga_conta(conta).await;
        }
    }

    fn avisa(&self, aviso: Aviso) {
        if let Err(e) = self.app.emit("telefone", aviso) {
            warn!("aviso para a tela: {e}");
        }
    }

    /// Ha ligacao chegando, tocando ou em andamento.
    pub fn tem_chamada(&self) -> bool {
        !trava(&self.chamadas).is_empty()
    }

    /// Um erro para a tela mostrar, quando nao ha tela esperando a resposta.
    pub fn avisa_erro(&self, texto: String) {
        self.avisa(Aviso::Erro { texto });
    }

    fn avisa_contas(&self) {
        self.avisa(Aviso::Contas {
            contas: self.contas_vistas(),
        });
    }

    pub fn contas_vistas(&self) -> Vec<ContaVista> {
        trava(&self.linhas)
            .iter()
            .map(|l| ContaVista {
                id: l.conta.id(),
                usuario: l.conta.usuario.clone(),
                dominio: l.conta.dominio.clone(),
                porta: l.conta.porta,
                nome: l.conta.nome.clone(),
                registra: l.conta.registra,
                principal: l.conta.principal,
                registro: l.registro,
                detalhe: l.detalhe.clone(),
                senha: self.guarda.onde_a_senha(&l.conta.id()),
                pbx_ms: l.pbx.map(|(ms, _)| ms),
                pbx_em: l.pbx.map(|(_, em)| em),
                sem_resposta: l.sem_resposta >= SEM_RESPOSTA,
                falha_de_rede: l.falha_de_rede,
                fora_desde: l.fora_desde,
            })
            .collect()
    }

    /// O historico, sem a gravacao que a retencao ja apagou.
    fn historico(&self) -> Vec<ItemHistorico> {
        let mut h = self.guarda.historico();
        for i in &mut h {
            if i.gravacao
                .as_deref()
                .is_some_and(|a| !self.gravacoes.as_ref().is_some_and(|g| g.existe(a)))
            {
                i.gravacao = None;
            }
        }
        h
    }

    pub fn estado(&self) -> Estado {
        let (preferencias, erro_preferencias) = self.guarda.preferencias_e_erro();
        let chamada = trava(&self.chamadas)
            .iter()
            .next()
            .map(|(id, c)| ChamadaVista {
                id: id.clone(),
                conta: c.conta.clone(),
                entrada: c.entrada,
                ramal: c.ramal.clone(),
                nome: c.nome.clone(),
                atendida: c.atendida,
                desde: c.atendida_em.unwrap_or(c.inicio),
                gravando: c.gravacao.is_some(),
            });
        Estado {
            idioma: crate::idioma::atual(),
            contas: self.contas_vistas(),
            chamada,
            historico: self.historico(),
            conversas: self.guarda.conversas(),
            preferencias,
            erro_preferencias,
            apelidos: self.guarda.nomes(),
            favoritos: self.guarda.favoritos(),
            presencas: trava(&self.presencas)
                .iter()
                .map(|(r, p)| (r.clone(), self.presenca_vista(r, *p)))
                .collect(),
            perdidas: *trava(&self.perdidas),
            agenda: self.agenda.vista(),
            tem_chaveiro: Guarda::tem_chaveiro(),
            pasta: self.guarda.pasta().display().to_string(),
            registro: crate::registro::pasta().map(|p| p.display().to_string()),
            toques: som::toque::toques()
                .iter()
                .map(|t| ToqueVista {
                    id: t.id,
                    nome: t.nome,
                    forte: t.forte,
                })
                .collect(),
        }
    }

    fn marca_linha(&self, id: &str, registro: EstadoRegistro, detalhe: Option<String>) {
        self.marca_linha_com(id, registro, detalhe, false);
    }

    fn marca_linha_com(
        &self,
        id: &str,
        registro: EstadoRegistro,
        detalhe: Option<String>,
        falha_de_rede: bool,
    ) {
        if let Some(l) = trava(&self.linhas).iter_mut().find(|l| l.conta.id() == id) {
            l.registro = registro;
            l.detalhe = detalhe;
            l.falha_de_rede = falha_de_rede;
            match registro {
                EstadoRegistro::Registrado => l.fora_desde = None,
                EstadoRegistro::Falhou if falha_de_rede => {
                    l.fora_desde.get_or_insert_with(agora);
                }
                _ => {}
            }
        }
        self.avisa_contas();
    }

    /// Sobe o `Ua` da conta e fica escutando os eventos dele.
    async fn liga_conta(self: &Arc<Self>, conta: Conta) {
        let id = conta.id();
        let Some(senha) = self.guarda.senha(&id) else {
            self.marca_linha(&id, EstadoRegistro::SemSenha, None);
            return;
        };
        let opcoes = Opcoes {
            porta_sip: 0,
            registrar: conta.registra,
            ..Opcoes::default()
        };
        let registra = conta.registra;
        match Ua::inicia(conta, senha, opcoes).await {
            Ok((ua, eventos)) => {
                if let Some(l) = trava(&self.linhas).iter_mut().find(|l| l.conta.id() == id) {
                    l.ua = Some(Arc::clone(&ua));
                    l.assinadas.clear();
                    // As da agenda tambem se foram com o Ua velho.
                    trava(&self.presencas_agenda).zera();
                }
                let estado = if registra {
                    EstadoRegistro::Iniciando
                } else {
                    EstadoRegistro::SemRegistro
                };
                self.marca_linha(&id, estado, None);
                let tel = Arc::clone(self);
                tauri::async_runtime::spawn(async move { tel.escuta(id, eventos).await });
            }
            // Nem subiu: em geral, sem rede ou sem DNS (app aberto antes da rede).
            Err(e) => self.marca_linha_com(&id, EstadoRegistro::Falhou, Some(e.to_string()), true),
        }
    }

    /// Sobe a conta de novo, sem desregistrar a velha (ver `Ua::abandona`).
    async fn religa_conta(self: &Arc<Self>, id: &str) {
        let (ua, conta) = {
            let mut linhas = trava(&self.linhas);
            let Some(l) = linhas.iter_mut().find(|l| l.conta.id() == id) else {
                return;
            };
            (l.ua.take(), l.conta.clone())
        };
        if let Some(ua) = ua {
            ua.abandona().await;
        }
        if let Some(l) = trava(&self.linhas).iter_mut().find(|l| l.conta.id() == id) {
            l.sem_resposta = 0;
        }
        self.marca_linha(id, EstadoRegistro::Iniciando, None);
        self.liga_conta(conta).await;
    }

    /// A sonda do PBX respondeu (ou nao). Quem sobe a conta de novo quando o
    /// PBX some e o vigia da rede.
    fn resposta_do_pbx(&self, conta: &str, resposta: Option<Duration>) {
        let aviso = {
            let mut linhas = trava(&self.linhas);
            let Some(l) = linhas.iter_mut().find(|l| l.conta.id() == conta) else {
                return;
            };
            match resposta {
                Some(t) => {
                    l.sem_resposta = 0;
                    l.pbx = Some((u32::try_from(t.as_millis()).unwrap_or(u32::MAX), agora()));
                }
                None => l.sem_resposta = l.sem_resposta.saturating_add(1),
            }
            if l.sem_resposta >= SEM_RESPOSTA {
                l.fora_desde.get_or_insert_with(agora);
            }
            Aviso::Pbx {
                conta: conta.to_string(),
                pbx_ms: l.pbx.map(|(ms, _)| ms),
                pbx_em: l.pbx.map(|(_, em)| em),
                sem_resposta: l.sem_resposta >= SEM_RESPOSTA,
            }
        };
        self.avisa(aviso);
    }

    /// "Reconectar", na tela.
    pub async fn reconecta(self: &Arc<Self>, id: &str) -> Result<(), String> {
        if self.ua_da_conta(id).is_some_and(|ua| ua.em_ligacao()) {
            return Err("a conta está numa ligação: reconecta quando ela acabar".into());
        }
        self.religa_conta(id).await;
        Ok(())
    }

    /// A cada 5 s: o computador voltou da suspensao (o relogio do motor para
    /// enquanto ele dorme, e o registro vence no PBX), a rede mudou (o IP para
    /// chegar ao PBX nao e o anunciado), caiu e voltou, ou a conta nem subiu
    /// (app aberto antes da rede, no boot). Em qualquer caso, a conta sobe de
    /// novo; com ligacao em andamento, depois que ela acabar.
    async fn vigia_rede(self: Arc<Self>) {
        let mut antes = (SystemTime::now(), Instant::now());
        let mut sem_rota: HashSet<String> = HashSet::new();
        let mut pendentes: HashSet<String> = HashSet::new();
        let mut tentou: HashMap<String, Instant> = HashMap::new();
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let agora = (SystemTime::now(), Instant::now());
            let acordou = voltou_da_suspensao(antes, agora);
            antes = agora;
            if acordou {
                info!("o computador voltou da suspensao");
            }
            let contas: Vec<(String, Option<Arc<Ua>>, bool, bool)> = trava(&self.linhas)
                .iter()
                .map(|l| {
                    let rede = l.registro == EstadoRegistro::Falhou && l.falha_de_rede;
                    // Registrada, mas o PBX nao responde a sonda: o registro
                    // que ele guarda pode nem valer mais.
                    let sumiu =
                        l.registro == EstadoRegistro::Registrado && l.sem_resposta >= SEM_RESPOSTA;
                    (l.conta.id(), l.ua.clone(), rede, sumiu)
                })
                .collect();
            for (id, ua, falha_de_rede, pbx_sumiu) in contas {
                // Falha de rede (nem subiu, ou o PBX nao respondeu): de novo a
                // cada 30 s, se nao houver ligacao.
                if falha_de_rede && ua.as_ref().is_none_or(|u| !u.em_ligacao()) {
                    let vez = tentou
                        .get(&id)
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(30));
                    if vez {
                        tentou.insert(id.clone(), Instant::now());
                        info!(conta = %id, "sem resposta do PBX: tentando de novo");
                        self.religa_conta(&id).await;
                    }
                    continue;
                }
                let Some(ua) = ua else { continue };
                let motivo = match ua.ip_para_o_pbx() {
                    None => {
                        sem_rota.insert(id);
                        continue;
                    }
                    Some(ip) if ip != ua.ip() => Some("a rede mudou"),
                    Some(_) if sem_rota.remove(&id) => Some("a rede voltou"),
                    Some(_) if acordou => Some("voltou da suspensao"),
                    Some(_) if pbx_sumiu => Some("o PBX parou de responder"),
                    Some(_) if pendentes.contains(&id) => Some("pendente"),
                    Some(_) => None,
                };
                let Some(motivo) = motivo else { continue };
                if ua.em_ligacao() {
                    pendentes.insert(id);
                    continue;
                }
                pendentes.remove(&id);
                info!(conta = %id, "{motivo}: registrando de novo");
                self.religa_conta(&id).await;
            }
        }
    }

    async fn desliga_conta(&self, id: &str) {
        let ua = trava(&self.linhas)
            .iter_mut()
            .find(|l| l.conta.id() == id)
            .and_then(|l| l.ua.take());
        if let Some(ua) = ua {
            ua.encerra().await;
        }
    }

    /// Desregistra todas (ao sair do app).
    pub async fn encerra(&self) {
        self.notificacoes.fecha_todas();
        let uas: Vec<Arc<Ua>> = trava(&self.linhas)
            .iter_mut()
            .filter_map(|l| l.ua.take())
            .collect();
        for ua in uas {
            ua.encerra().await;
        }
    }

    async fn escuta(self: Arc<Self>, conta: String, mut eventos: UnboundedReceiver<Evento>) {
        while let Some(e) = eventos.recv().await {
            match e {
                Evento::Registro(Registro::Registrado { .. }) => {
                    self.marca_linha(&conta, EstadoRegistro::Registrado, None);
                    // A cada registro (e renovacao): so assina quem falta.
                    let tel = Arc::clone(&self);
                    tauri::async_runtime::spawn(tel.assina_presencas(conta.clone(), None));
                    self.acorda_presenca.notify_one();
                }
                Evento::Registro(Registro::Falhou { codigo, motivo }) => {
                    // 408: o REGISTER ficou sem resposta (o rsipstack responde
                    // isso sozinho quando o PBX some). E falta de rede, nao
                    // recusa: tenta de novo a cada 30 s, como sem codigo.
                    let de_rede = matches!(codigo, None | Some(408));
                    let detalhe = match codigo {
                        Some(408) => "o PBX não respondeu".to_string(),
                        Some(c) => format!("{c} {motivo}"),
                        None => motivo,
                    };
                    self.marca_linha_com(&conta, EstadoRegistro::Falhou, Some(detalhe), de_rede);
                }
                Evento::Registro(Registro::Desregistrado) => {
                    self.marca_linha(&conta, EstadoRegistro::Parada, None);
                }
                Evento::Mensagem { de, nome, texto } => {
                    let item = ItemConversa {
                        quando: agora(),
                        conta: conta.clone(),
                        ramal: de,
                        recebida: true,
                        nome,
                        texto,
                    };
                    if let Err(e) = self.guarda.acrescenta_conversa(&item) {
                        warn!("conversa: {e}");
                    }
                    if !self.janela_na_frente() {
                        let quem = self
                            .guarda
                            .nomes()
                            .remove(&item.ramal)
                            .or_else(|| item.nome.clone());
                        self.notificacoes.mensagem(
                            &self.app,
                            &item.ramal,
                            quem.as_deref(),
                            &item.texto,
                        );
                    }
                    self.assina_novo(&conta, &item.ramal);
                    self.avisa(Aviso::Mensagem { item });
                }
                Evento::Recebendo {
                    id,
                    de,
                    nome,
                    atender_em,
                } => self.chegando(&conta, id, de, nome, atender_em).await,
                Evento::Tocando { id, codigo } => {
                    // 180 ou 183 fica no log: o 183 pode trazer o som do PBX antes de atender.
                    info!(%id, codigo, "tocando do outro lado");
                    if codigo == 180 {
                        self.tocou_sem_aparelho(&id);
                    }
                    if trava(&self.chamadas).get(&id).is_some_and(|c| !c.atendida) {
                        self.toca_tom(&id, Tom::Chamando);
                    }
                    self.avisa(Aviso::Tocando { id });
                }
                Evento::Atendida { id, codec } => {
                    self.notificacoes.fecha(&id);
                    self.para_o_toque();
                    // Qualquer tom: o chamando ou a espera desta, e o fim ou o
                    // ocupado da anterior, que tocaria por cima da conversa.
                    self.para_o_tom(None);
                    if self.guarda.preferencias().pausar_musica {
                        self.musica.pausa();
                    }
                    if let Some(c) = trava(&self.chamadas).get_mut(&id) {
                        c.atendida = true;
                        c.atendida_em = Some(agora());
                    }
                    let gravando = self.guarda.preferencias().gravar && self.comeca_gravacao(&id);
                    let tel = Arc::clone(&self);
                    let vigiada = id.clone();
                    tauri::async_runtime::spawn(async move { tel.vigia_microfone(vigiada).await });
                    let tel = Arc::clone(&self);
                    let falando = id.clone();
                    tauri::async_runtime::spawn(async move { tel.mostra_a_voz(falando).await });
                    let tel = Arc::clone(&self);
                    let medida = id.clone();
                    tauri::async_runtime::spawn(async move { tel.mede_qualidade(medida).await });
                    let faltando = trava(&self.chamadas)
                        .get(&id)
                        .map(|c| c.faltando.clone())
                        .unwrap_or_default();
                    self.avisa(Aviso::Atendida {
                        id: id.clone(),
                        codec: codec.nome().to_string(),
                        gravando,
                    });
                    if faltando.microfone.is_some() || faltando.alto_falante.is_some() {
                        self.avisa(Aviso::SemAudio {
                            id,
                            microfone: faltando.microfone,
                            alto_falante: faltando.alto_falante,
                        });
                    }
                }
                Evento::Espera { id, sim } => {
                    if let Some(c) = trava(&self.chamadas).get_mut(&id) {
                        c.espera_deles = sim;
                    }
                    self.avisa(Aviso::Espera { id, sim });
                }
                Evento::Encerrada { id, fim, .. } => {
                    self.notificacoes.fecha(&id);
                    if trava(&self.chamadas)
                        .get(&id)
                        .is_some_and(|c| c.entrada && !c.atendida)
                    {
                        self.para_o_toque();
                    }
                    let Some(c) = trava(&self.chamadas).remove(&id) else {
                        continue;
                    };
                    self.para_o_tom(Some(&id));
                    self.desfaz_conferencia(&id);
                    let (sobra_atendida, sobra_tocando) = {
                        let chamadas = trava(&self.chamadas);
                        (
                            chamadas.values().any(|c| c.atendida),
                            chamadas.len() == 1
                                && chamadas.values().all(|c| c.entrada && !c.atendida),
                        )
                    };
                    if c.atendida && !sobra_atendida {
                        self.musica.retoma();
                    }
                    // A chamada em espera tocava discreta: sem a outra, toca o toque de verdade
                    // (no lugar do tom do fim).
                    if c.atendida && sobra_tocando {
                        self.para_o_tom(None);
                        self.toca_o_toque(&self.guarda.preferencias()).await;
                    } else if let Some(tom) = tom_do_fim(&c, fim, !trava(&self.chamadas).is_empty())
                        && !self.tom_de_outra(&id)
                    {
                        self.toca_tom(&id, tom);
                    }
                    let item = ItemHistorico {
                        quando: c.inicio,
                        conta: c.conta,
                        entrada: c.entrada,
                        ramal: c.ramal,
                        nome: c.nome,
                        atendida: c.atendida,
                        duracao: c.atendida_em.map_or(0, |t| agora().saturating_sub(t)),
                        fim: c.motivo.map_or_else(|| fim.texto(), str::to_string),
                        gravacao: c.gravacao,
                    };
                    if let Err(e) = self.guarda.acrescenta_historico(&item) {
                        warn!("historico: {e}");
                    }
                    let nao_perturbe = c.motivo == Some(FIM_NAO_PERTURBE);
                    let em_outra = c.motivo == Some(FIM_EM_OUTRA);
                    if c.entrada && !c.atendida && (nao_perturbe || em_outra || fim == Fim::Perdida)
                    {
                        self.perdeu(&item, !nao_perturbe);
                    }
                    self.assina_novo(&conta, &item.ramal);
                    self.avisa(Aviso::Encerrada { id, item });
                }
                Evento::TransferenciaFalhou { codigo, .. } => {
                    self.avisa_erro(format!(
                        "A transferência não se completou ({codigo}). A ligação continua com você."
                    ));
                }
                Evento::Pbx { resposta } => self.resposta_do_pbx(&conta, resposta),
                Evento::Presenca { ramal, presenca } => {
                    trava(&self.presencas).insert(ramal.clone(), presenca);
                    let estado = self.presenca_vista(&ramal, presenca);
                    self.avisa(Aviso::Presenca { ramal, estado });
                }
                Evento::PresencaEncerrada { ramal } => {
                    // O PBX encerrou: na proxima renovacao do registro, assina de novo.
                    if let Some(l) = trava(&self.linhas)
                        .iter_mut()
                        .find(|l| l.conta.id() == conta)
                    {
                        l.assinadas.remove(&ramal);
                    }
                    trava(&self.presencas_agenda).encerrada(&ramal);
                    trava(&self.presencas).insert(ramal.clone(), Presenca::Desconhecida);
                    self.avisa(Aviso::Presenca {
                        ramal,
                        estado: presenca_da_tela(Presenca::Desconhecida),
                    });
                }
            }
        }
    }

    /// Avisa a tela quando o microfone so manda silencio por um tempo (sem
    /// mudo e sem espera), e quando volta a mandar som.
    async fn vigia_microfone(self: Arc<Self>, id: String) {
        let mut avisado = false;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let Some((mudo, espera)) = trava(&self.chamadas).get(&id).map(|c| (c.mudo, c.espera))
            else {
                return;
            };
            let segundos = trava(&self.medidor)
                .as_ref()
                .map_or(0, som::Medidor::segundos_em_silencio);
            let silencio = !mudo && !espera && segundos >= SILENCIO_PARA_AVISAR;
            if silencio != avisado {
                avisado = silencio;
                let (mudo, alternativas) = if silencio {
                    self.diagnostica_microfone().await
                } else {
                    (false, Vec::new())
                };
                self.avisa(Aviso::Microfone {
                    id: id.clone(),
                    silencio,
                    mudo,
                    alternativas,
                });
            }
        }
    }

    /// A qualidade da ligacao, de 2 em 2 s, enquanto ela durar: o que chegou do
    /// outro lado na janela e a sonda do PBX (um OPTIONS, que vai e volta pelo
    /// caminho do audio ate ele). Na espera, de qualquer lado, nao mede: o audio
    /// para de proposito.
    async fn mede_qualidade(self: Arc<Self>, id: String) {
        use nucleo::qualidade::{JANELAS, Janela, avalia};
        let mut janelas: std::collections::VecDeque<Janela> = std::collections::VecDeque::new();
        let mut antes: Option<motor::midia::Chegada> = None;
        loop {
            let ciclo = Instant::now();
            let Ok(ua) = self.ua_da_chamada(&id) else {
                return;
            };
            let pbx_ms = ua
                .sonda(Duration::from_millis(1500))
                .await
                .ok()
                .map(|t| u32::try_from(t.as_millis()).unwrap_or(u32::MAX));
            tokio::time::sleep(Duration::from_secs(2).saturating_sub(ciclo.elapsed())).await;
            let Some(em_espera) = trava(&self.chamadas)
                .get(&id)
                .map(|c| c.espera || c.espera_deles)
            else {
                return;
            };
            let Ok(agora) = ua.chegada(&id) else {
                return;
            };
            let Some(anterior) = antes.replace(agora) else {
                continue;
            };
            if em_espera {
                janelas.clear();
                continue;
            }
            janelas.push_back(Janela {
                esperados: agora.esperados.wrapping_sub(anterior.esperados),
                recebidos: agora.recebidos.wrapping_sub(anterior.recebidos),
                variacao_ms: agora.variacao_ms,
                pbx_ms,
            });
            while janelas.len() > JANELAS {
                janelas.pop_front();
            }
            let Some(a) = avalia(janelas.make_contiguous()) else {
                continue;
            };
            if a.nivel < 3 {
                debug!(%id, ?a, "qualidade da ligacao");
            }
            self.avisa(Aviso::Qualidade {
                id: id.clone(),
                nivel: a.nivel,
                mos: f32::from(a.mos_x10) / 10.0,
                perda: a.perda,
                variacao_ms: a.variacao_ms,
                pbx_ms: a.pbx_ms,
            });
        }
    }

    /// A voz dos dois lados para a tela, enquanto a ligacao durar. Com a janela
    /// escondida, nada sai (a visibilidade e conferida a cada segundo).
    async fn mostra_a_voz(self: Arc<Self>, id: String) {
        let mut visivel = true;
        for volta in 0u32.. {
            tokio::time::sleep(Duration::from_millis(80)).await;
            if !trava(&self.chamadas).contains_key(&id) {
                return;
            }
            if volta % 12 == 0 {
                visivel = self
                    .app
                    .get_webview_window("principal")
                    .is_some_and(|w| w.is_visible().unwrap_or(false));
            }
            if !visivel {
                continue;
            }
            let Ok((eu, ele)) = self
                .ua_da_chamada(&id)
                .and_then(|ua| ua.niveis(&id).map_err(|e| e.to_string()))
            else {
                continue;
            };
            self.avisa(Aviso::Voz {
                id: id.clone(),
                eu,
                ele,
            });
        }
    }

    /// Por que nao ha som: primeiro, a entrada esta muda no sistema? Se nao,
    /// outra entrada esta captando? (so quando a principal nao capta.)
    async fn diagnostica_microfone(&self) -> (bool, Vec<Alternativa>) {
        let microfone = self.guarda.preferencias().microfone;
        let feito = tauri::async_runtime::spawn_blocking(move || {
            if som::diagnostico::muda_no_sistema(microfone.as_deref()) == Some(true) {
                return (true, Vec::new());
            }
            let outras = som::diagnostico::outras_captando(
                microfone.as_deref(),
                Duration::from_millis(1500),
            );
            let alternativas = outras
                .into_iter()
                .map(|c| Alternativa {
                    id: c.id,
                    nome: c.nome,
                })
                .collect();
            (false, alternativas)
        })
        .await;
        feito.unwrap_or_default()
    }

    /// "Tirar do mudo", no aviso ou no teste do microfone.
    pub fn tira_do_mudo(&self) -> Result<(), String> {
        let microfone = self.guarda.preferencias().microfone;
        som::diagnostico::tira_do_mudo(microfone.as_deref()).map_err(|e| e.to_string())
    }

    /// O teste do microfone das configuracoes: 10 s mandando o nivel para a
    /// tela (a cada 100 ms), com o aviso de mudo no sistema.
    pub fn testa_microfone(self: &Arc<Self>, microfone: Option<String>) -> Result<(), String> {
        use std::sync::atomic::Ordering;
        if !trava(&self.chamadas).is_empty() {
            return Err("durante a ligação, não".into());
        }
        if self.testando.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let tel = Arc::clone(self);
        std::thread::spawn(move || {
            let m = microfone.as_deref();
            let mudo = som::diagnostico::muda_no_sistema(m) == Some(true);
            let mut erro = None;
            match som::Microfone::abre(m) {
                Ok(mut mic) => {
                    let fim = Instant::now() + Duration::from_secs(10);
                    let mut quadro = [0i16; motor::midia::AMOSTRAS];
                    let (mut maior, mut n) = (-120.0f32, 0u32);
                    while Instant::now() < fim && tel.testando.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(20));
                        mic.le(&mut quadro);
                        maior = maior.max(som::diagnostico::nivel_db(&quadro));
                        n += 1;
                        if n % 5 == 0 {
                            tel.avisa(Aviso::Nivel {
                                db: maior,
                                mudo,
                                fim: false,
                                erro: None,
                            });
                            maior = -120.0;
                        }
                    }
                }
                Err(e) => erro = Some(e.to_string()),
            }
            tel.testando.store(false, Ordering::SeqCst);
            tel.avisa(Aviso::Nivel {
                db: -120.0,
                mudo,
                fim: true,
                erro,
            });
        });
        Ok(())
    }

    /// Liga ou desliga o nao perturbe. Com `permitirNaoPerturbe = 0` no
    /// arquivo, nao liga.
    pub fn nao_perturbe(&self, sim: bool) -> Result<(), String> {
        self.guarda.muda_preferencias(|p| {
            if sim && !p.permitir_nao_perturbe {
                return Err("Neste computador, o não perturbe não está disponível.".into());
            }
            p.nao_perturbe = sim;
            Ok(())
        })?;
        info!(sim, "nao perturbe");
        Ok(())
    }

    pub fn para_teste_microfone(&self) {
        self.testando
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }

    async fn chegando(
        self: &Arc<Self>,
        conta: &str,
        id: String,
        ramal: String,
        nome: Option<String>,
        pedido: Option<u32>,
    ) {
        // Chamada em espera (28/11): com uma ligacao so, ja atendida, a nova
        // toca discreta. Com duas, ou com a outra ainda tocando, recusa.
        let (ocupado, espera) = {
            let chamadas = trava(&self.chamadas);
            let espera = chamadas.len() == 1 && chamadas.values().all(|c| c.atendida);
            (!chamadas.is_empty(), espera)
        };
        debug!(%id, ocupado, espera, "chegando");
        trava(&self.chamadas).insert(
            id.clone(),
            Chamada {
                conta: conta.to_string(),
                entrada: true,
                ramal: ramal.clone(),
                nome: nome.clone(),
                atendida: false,
                inicio: agora(),
                atendida_em: None,
                mudo: false,
                espera: false,
                espera_deles: false,
                faltando: Faltando::default(),
                gravacao: None,
                referencia: None,
                motivo: None,
            },
        );
        let preferencias = self.guarda.preferencias();
        let nao_perturbe = (!ocupado || espera) && preferencias.em_nao_perturbe();
        if (ocupado && !espera) || nao_perturbe {
            if nao_perturbe {
                info!(%id, "nao perturbe: recusando a que chegou");
                if let Some(c) = trava(&self.chamadas).get_mut(&id) {
                    c.motivo = Some(FIM_NAO_PERTURBE);
                }
            } else {
                info!(%id, "ja tem ligacao: recusando a que chegou");
                if let Some(c) = trava(&self.chamadas).get_mut(&id) {
                    c.motivo = Some(FIM_EM_OUTRA);
                }
            }
            if let Some(ua) = self.ua_da_conta(conta) {
                let _ = ua.desliga(&id).await;
            }
            return;
        }
        if preferencias.trazer_para_frente {
            crate::mostra(&self.app);
        }
        let quem = nome
            .clone()
            .or_else(|| self.agenda.nome(&ramal))
            .unwrap_or_else(|| ramal.clone());
        self.notificacoes.chegando(&self.app, &id, &quem, &ramal);
        // Em espera, o toque cheio atrapalharia a ligacao: bipes baixos no fone.
        if espera {
            self.toca_tom(&id, Tom::Espera);
        } else {
            self.toca_o_toque(&preferencias).await;
        }
        self.avisa(Aviso::Recebendo {
            id: id.clone(),
            conta: conta.to_string(),
            ramal,
            nome,
            espera,
        });
        // Atender sozinho a chamada em espera tiraria a atual do ar sem aviso.
        if espera {
            return;
        }
        if let Some(segundos) = quando_atender_sozinho(&preferencias, pedido) {
            let tel = Arc::clone(self);
            tauri::async_runtime::spawn(async move { tel.atende_sozinho(id, segundos).await });
        }
    }

    /// Atende sozinho depois de `segundos`, se ainda estiver tocando (quem usa
    /// pode ter atendido ou recusado antes).
    async fn atende_sozinho(self: Arc<Self>, id: String, segundos: u32) {
        tokio::time::sleep(Duration::from_secs(u64::from(segundos))).await;
        let tocando = trava(&self.chamadas)
            .get(&id)
            .is_some_and(|c| c.entrada && !c.atendida);
        if !tocando {
            return;
        }
        info!(%id, segundos, "atendendo sozinho");
        self.avisa(Aviso::AtendeuSozinho { id: id.clone() });
        if let Err(e) = self.atende(&id).await {
            warn!(%id, "nao atendi sozinho: {e}");
        }
    }

    /// Toca o toque de quem liga como as preferencias pedem (abrir as saidas e
    /// mexer no volume bloqueia um pouco: fora da tarefa do telefone).
    async fn toca_o_toque(&self, p: &Preferencias) {
        let toque = p.toque.clone();
        let onde = onde_tocar(p);
        let intensidade = intensidade(p.volume_toque);
        let maximo = p.toque_no_maximo;
        let aberto = tauri::async_runtime::spawn_blocking(move || {
            som::toque::Tocador::toca(&toque, &onde, intensidade, maximo)
        })
        .await;
        match aberto {
            Ok(Ok(t)) => *trava(&self.tocador) = Some(t),
            Ok(Err(e)) => warn!("o toque nao tocou: {e}"),
            Err(e) => warn!("o toque nao tocou: {e}"),
        }
    }

    fn para_o_toque(&self) {
        let tocador = trava(&self.tocador).take();
        if let Some(t) = tocador {
            // Devolver o volume roda o pactl: fora da tarefa do telefone.
            std::thread::spawn(move || drop(t));
        }
    }

    /// Toca o toque por 3 s, para escolher nas configuracoes.
    pub async fn ouve_toque(&self, toque: String) -> Result<(), String> {
        if !trava(&self.chamadas).is_empty() {
            return Err("durante a ligação, não".into());
        }
        let p = self.guarda.preferencias();
        let onde = onde_tocar(&p);
        let intensidade = intensidade(p.volume_toque);
        let maximo = p.toque_no_maximo;
        tauri::async_runtime::spawn_blocking(move || {
            let tocador = som::toque::Tocador::toca(&toque, &onde, intensidade, maximo)?;
            std::thread::sleep(std::time::Duration::from_secs(3));
            drop(tocador);
            Ok::<(), som::ErroSom>(())
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
    }

    /// Toca um tom da ligacao `id` no alto-falante da voz, no estilo dos sons
    /// (Toques e sons), no lugar do que estiver tocando. Abrir a saida
    /// bloqueia um pouco: numa thread.
    fn toca_tom(self: &Arc<Self>, id: &str, tom: Tom) {
        let (geracao, velho) = {
            let mut t = trava(&self.tons);
            t.geracao = t.geracao.wrapping_add(1);
            t.de = Some(id.to_string());
            t.repete = tom.repete();
            (t.geracao, t.tocador.take())
        };
        let p = self.guarda.preferencias();
        let estilo = estilo_dos_sons(p.sons);
        let saida = p.alto_falante;
        let tel = Arc::clone(self);
        std::thread::spawn(move || {
            drop(velho);
            let tocador = match som::toque::Tocador::tom(tom, estilo, saida.as_deref()) {
                Ok(t) => t,
                Err(e) => {
                    warn!("o tom nao tocou: {e}");
                    return;
                }
            };
            let sobrou = {
                let mut t = trava(&tel.tons);
                if t.geracao == geracao {
                    t.tocador = Some(tocador);
                    None
                } else {
                    Some(tocador)
                }
            };
            drop(sobrou);
            if let Some(dura) = tom.duracao(estilo) {
                std::thread::sleep(dura);
                let acabou = {
                    let mut t = trava(&tel.tons);
                    if t.geracao == geracao {
                        t.de = None;
                        t.tocador.take()
                    } else {
                        None
                    }
                };
                drop(acabou);
            }
        });
    }

    /// Toca o tom que repete de outra ligacao (o chamando da consulta, a
    /// chamada em espera): o fim desta nao toma o lugar dele.
    fn tom_de_outra(&self, id: &str) -> bool {
        let t = trava(&self.tons);
        t.repete && t.de.as_deref().is_some_and(|de| de != id)
    }

    /// Para o tom, se for da ligacao `id` (None: qualquer um), mesmo o que
    /// ainda esta abrindo.
    fn para_o_tom(&self, id: Option<&str>) {
        let largado = {
            let mut t = trava(&self.tons);
            let dela =
                t.de.as_deref()
                    .is_some_and(|de| id.is_none_or(|id| id == de));
            if !dela {
                return;
            }
            t.geracao = t.geracao.wrapping_add(1);
            t.de = None;
            t.tocador.take()
        };
        if let Some(tocador) = largado {
            std::thread::spawn(move || drop(tocador));
        }
    }

    /// Toca o tom uma vez, para escolher o estilo nas configuracoes: o que
    /// repete, so o som de um periodo.
    pub async fn ouve_tom(&self, tom: String) -> Result<(), String> {
        if !trava(&self.chamadas).is_empty() {
            return Err("durante a ligação, não".into());
        }
        let tom = Tom::pelo_nome(&tom).ok_or_else(|| format!("não conheço o tom {tom}"))?;
        let p = self.guarda.preferencias();
        let estilo = estilo_dos_sons(p.sons);
        let saida = p.alto_falante;
        tauri::async_runtime::spawn_blocking(move || {
            let tocador = som::toque::Tocador::tom(tom, estilo, saida.as_deref())?;
            let dura = som::tom::fim_do_som(&som::tom::toque(tom, estilo)) + 0.2;
            std::thread::sleep(Duration::from_secs_f32(dura));
            drop(tocador);
            Ok::<(), som::ErroSom>(())
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
    }

    fn ua_da_conta(&self, conta: &str) -> Option<Arc<Ua>> {
        trava(&self.linhas)
            .iter()
            .find(|l| l.conta.id() == conta)
            .and_then(|l| l.ua.clone())
    }

    fn ua_da_chamada(&self, id: &str) -> Result<Arc<Ua>, String> {
        let conta = trava(&self.chamadas)
            .get(id)
            .map(|c| c.conta.clone())
            .ok_or("essa ligação já acabou")?;
        self.ua_da_conta(&conta)
            .ok_or_else(|| "a conta dessa ligação parou".into())
    }

    /// A conta pedida, ou a primeira registrada, ou a primeira que estiver no ar.
    fn ua_para_ligar(&self, conta: Option<&str>) -> Result<(String, Arc<Ua>), String> {
        let linhas = trava(&self.linhas);
        // A pedida; senao a principal; senao a primeira registrada; senao a
        // primeira no ar.
        let escolhida = match conta {
            Some(id) => linhas.iter().find(|l| l.conta.id() == id),
            None => linhas
                .iter()
                .find(|l| l.conta.principal && l.ua.is_some())
                .or_else(|| {
                    linhas
                        .iter()
                        .find(|l| l.registro == EstadoRegistro::Registrado && l.ua.is_some())
                })
                .or_else(|| linhas.iter().find(|l| l.ua.is_some())),
        };
        let l = escolhida.ok_or("nenhuma conta no ar: cadastre uma nas configurações")?;
        let ua = l.ua.clone().ok_or("essa conta não está no ar")?;
        Ok((l.conta.id(), ua))
    }

    fn limpeza(p: &Preferencias) -> som::eco::Limpeza {
        som::eco::Limpeza {
            eco: p.cancelar_eco,
            ruido: p.reduzir_ruido,
            nitida: p.voz_nitida,
        }
    }

    fn audio(&self) -> Audios {
        let (p, erro) = self.guarda.preferencias_e_erro();
        let limpeza = Self::limpeza(&p);
        // O arquivo pode ter mudado por fora (quem administra). Com erro (ou
        // lido no meio de uma regravacao), vale o padrao: fica o de agora, em
        // vez de derrubar para 100% a ligacao que ja esta reforcada.
        if erro.is_none() {
            self.volume_voz.muda(p.volume_voz);
        }
        let referencia = som::eco::Referencia::nova();
        let mut faltando = Faltando::default();
        let (fonte, medidor): (Box<dyn Fonte>, _) =
            match som::Microfone::abre_limpo(p.microfone.as_deref(), limpeza, Some(&referencia)) {
                Ok(mic) => {
                    let medidor = mic.medidor();
                    (Box::new(mic), Some(medidor))
                }
                Err(e) => {
                    warn!("a ligacao segue sem microfone: {e}");
                    faltando.microfone = Some(e.to_string());
                    (Box::new(Silencio), None)
                }
            };
        let destino: Box<dyn Destino> = match som::AltoFalante::abre_limpo(
            p.alto_falante.as_deref(),
            limpeza,
            Some(&referencia),
        ) {
            Ok(fone) => Box::new(fone.com_volume(self.volume_voz.clone())),
            Err(e) => {
                warn!("a ligacao segue sem alto-falante: {e}");
                faltando.alto_falante = Some(e.to_string());
                Box::new(Silencio)
            }
        };
        Audios {
            fonte,
            destino,
            medidor,
            faltando,
            referencia,
        }
    }

    /// O volume da voz, na hora: o controle da tela enquanto se arrasta e o
    /// que ficou gravado. Gravar e com as preferencias.
    pub fn muda_volume_voz(&self, por_cento: u32) {
        self.volume_voz.muda(por_cento);
    }

    /// Troca o microfone da ligacao em andamento (o aviso "nao te ouco"
    /// oferece) e guarda a escolha para as proximas.
    pub fn troca_microfone(&self, microfone: Option<String>) -> Result<(), String> {
        if trava(&self.conferencia).is_some() {
            return Err("durante a conferência, não".into());
        }
        let id = trava(&self.chamadas)
            .iter()
            .find(|(_, c)| c.atendida && !c.espera)
            .map(|(id, _)| id.clone())
            .ok_or("nenhuma ligação em andamento")?;
        let referencia = trava(&self.chamadas)
            .get(&id)
            .and_then(|c| c.referencia.clone());
        let limpeza = Self::limpeza(&self.guarda.preferencias());
        let mic = som::Microfone::abre_limpo(microfone.as_deref(), limpeza, referencia.as_ref())
            .map_err(|e| format!("não abri esse microfone: {e}"))?;
        let medidor = mic.medidor();
        self.ua_da_chamada(&id)?
            .troca_fonte(&id, Box::new(mic))
            .map_err(|e| e.to_string())?;
        *trava(&self.medidor) = Some(medidor);
        let voltou = trava(&self.chamadas).get_mut(&id).and_then(|c| {
            c.faltando
                .microfone
                .take()
                .map(|_| c.faltando.alto_falante.clone())
        });
        if let Some(alto_falante) = voltou {
            self.avisa(Aviso::SemAudio {
                id: id.clone(),
                microfone: None,
                alto_falante,
            });
        }
        self.guarda.muda_preferencias(|p| {
            p.microfone = microfone;
            Ok(())
        })
    }

    /// Liga. Com uma ligacao atendida, ela vai para a espera antes (a
    /// consulta antes de transferir, 28/11); com duas, ou uma ainda tocando,
    /// nao.
    pub async fn liga(&self, destino: &str, conta: Option<&str>) -> Result<String, String> {
        let segurar = {
            let chamadas = trava(&self.chamadas);
            match chamadas.len() {
                0 => None,
                1 => Some(
                    chamadas
                        .iter()
                        .find(|(_, c)| c.atendida)
                        .map(|(id, c)| (id.clone(), c.espera))
                        .ok_or("a outra ligação ainda não foi atendida")?,
                ),
                _ => return Err("já tem duas ligações: desligue uma antes de ligar".into()),
            }
        };
        if let Some((outra, false)) = segurar {
            self.espera(&outra, true).await?;
        }
        let (conta, ua) = self.ua_para_ligar(conta)?;
        let a = self.audio();
        let id = ua
            .liga(destino, a.fonte, a.destino)
            .await
            .map_err(|e| e.to_string())?;
        *trava(&self.medidor) = a.medidor;
        trava(&self.chamadas).insert(
            id.clone(),
            Chamada {
                conta,
                entrada: false,
                ramal: destino.to_string(),
                nome: None,
                atendida: false,
                inicio: agora(),
                atendida_em: None,
                mudo: false,
                espera: false,
                espera_deles: false,
                faltando: a.faltando,
                gravacao: None,
                referencia: Some(a.referencia),
                motivo: None,
            },
        );
        Ok(id)
    }

    pub async fn atende(&self, id: &str) -> Result<(), String> {
        let ua = self.ua_da_chamada(id)?;
        // A chamada em espera: a atual vai para a espera antes.
        let no_ar = trava(&self.chamadas)
            .iter()
            .find(|(outra, c)| outra.as_str() != id && c.atendida && !c.espera)
            .map(|(outra, _)| outra.clone());
        if let Some(outra) = no_ar {
            self.espera(&outra, true).await?;
        }
        // O toque sai antes de abrir o audio da ligacao (pode ser a mesma saida).
        self.para_o_toque();
        let a = self.audio();
        // Antes de atender: o motor avisa "atendida" logo, e o aviso do que
        // faltou sai junto com ele.
        if let Some(c) = trava(&self.chamadas).get_mut(id) {
            c.faltando = a.faltando;
            c.referencia = Some(a.referencia.clone());
        }
        ua.atende(id, a.fonte, a.destino)
            .await
            .map_err(|e| e.to_string())?;
        *trava(&self.medidor) = a.medidor;
        Ok(())
    }

    pub async fn desliga(&self, id: &str) -> Result<(), String> {
        let ua = self.ua_da_chamada(id)?;
        ua.desliga(id).await.map_err(|e| e.to_string())
    }

    pub fn mudo(&self, id: &str, sim: bool) -> Result<(), String> {
        // Na conferencia, o mudo e da mesa (so o microfone), e vale para as duas.
        if let Some((a, b, controle)) = trava(&self.conferencia).as_ref()
            && (a == id || b == id)
        {
            controle.mudo(sim);
            for c in trava(&self.chamadas).values_mut().filter(|c| c.atendida) {
                c.mudo = sim;
            }
            return Ok(());
        }
        self.ua_da_chamada(id)?
            .mudo(id, sim)
            .map_err(|e| e.to_string())?;
        if let Some(c) = trava(&self.chamadas).get_mut(id) {
            c.mudo = sim;
        }
        Ok(())
    }

    pub fn tons(&self, id: &str, teclas: &str) -> Result<(), String> {
        self.ua_da_chamada(id)?
            .tons(id, teclas)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub async fn transfere(&self, id: &str, destino: &str) -> Result<(), String> {
        let ua = self.ua_da_chamada(id)?;
        ua.transfere(id, destino).await.map_err(|e| e.to_string())
    }

    pub async fn espera(&self, id: &str, sim: bool) -> Result<(), String> {
        if sim && trava(&self.conferencia).is_some() {
            return Err("durante a conferência, não: tire alguém dela antes".into());
        }
        let ua = self.ua_da_chamada(id)?;
        ua.espera(id, sim).await.map_err(|e| e.to_string())?;
        if let Some(c) = trava(&self.chamadas).get_mut(id) {
            c.espera = sim;
        }
        self.avisa(Aviso::Segurada {
            id: id.to_string(),
            sim,
        });
        Ok(())
    }

    /// Com duas ligacoes: a que esta no ar vai para a espera e `id` volta.
    pub async fn alterna(&self, id: &str) -> Result<(), String> {
        let no_ar = trava(&self.chamadas)
            .iter()
            .find(|(outra, c)| outra.as_str() != id && c.atendida && !c.espera)
            .map(|(outra, _)| outra.clone());
        if let Some(outra) = no_ar {
            self.espera(&outra, true).await?;
        }
        self.espera(id, false).await
    }

    /// A conferencia a tres (28/11): com duas ligacoes atendidas, a que estava
    /// em espera volta e as duas passam a se ouvir, misturadas aqui
    /// (`motor::conferencia`), com o microfone e o alto-falante abertos de novo.
    pub async fn conferencia(&self) -> Result<(), String> {
        if trava(&self.conferencia).is_some() {
            return Ok(());
        }
        let (a, b) = {
            let chamadas = trava(&self.chamadas);
            let atendidas: Vec<(&String, &Chamada)> =
                chamadas.iter().filter(|(_, c)| c.atendida).collect();
            let [(x, cx), (y, _)] = atendidas.as_slice() else {
                return Err("a conferência precisa de duas ligações atendidas".into());
            };
            // A do ar e a perna A (le o microfone e toca no alto-falante).
            if cx.espera {
                ((*y).clone(), (*x).clone())
            } else {
                ((*x).clone(), (*y).clone())
            }
        };
        let em_espera = trava(&self.chamadas)
            .iter()
            .filter(|(_, c)| c.espera)
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for id in em_espera {
            self.espera(&id, false).await?;
        }
        let ua_a = self.ua_da_chamada(&a)?;
        let ua_b = self.ua_da_chamada(&b)?;
        let au = self.audio();
        let (perna_a, perna_b, controle) = motor::conferencia::monta(au.fonte, au.destino);
        // O mudo que ja estava continua valendo, agora na mesa.
        let mudo = trava(&self.chamadas).values().any(|c| c.atendida && c.mudo);
        controle.mudo(mudo);
        let troca = |ua: &Ua, id: &str, (fonte, destino): motor::conferencia::Perna| {
            ua.troca_fonte(id, fonte)
                .and_then(|()| ua.troca_destino(id, destino))
                .map_err(|e| e.to_string())
        };
        troca(&ua_a, &a, perna_a)?;
        troca(&ua_b, &b, perna_b)?;
        *trava(&self.medidor) = au.medidor;
        for id in [&a, &b] {
            if let Some(c) = trava(&self.chamadas).get_mut(id) {
                c.referencia = Some(au.referencia.clone());
            }
        }
        // O mudo de cada ligacao calaria tambem a voz da outra: sai de cada uma.
        for (ua, id) in [(&ua_a, &a), (&ua_b, &b)] {
            if let Err(e) = ua.mudo(id, false) {
                warn!(%id, "tirar o mudo da ligacao na conferencia: {e}");
            }
        }
        for c in trava(&self.chamadas).values_mut().filter(|c| c.atendida) {
            c.mudo = mudo;
        }
        *trava(&self.conferencia) = Some((a.clone(), b.clone(), controle));
        info!(%a, %b, "conferencia a tres");
        self.avisa(Aviso::Conferencia { a, b, sim: true });
        Ok(())
    }

    /// Uma perna da conferencia acabou: a que sobrou volta ao microfone e ao
    /// alto-falante de sempre.
    fn desfaz_conferencia(&self, saiu: &str) {
        let Some((a, b, _)) = trava(&self.conferencia).take_if(|(a, b, _)| a == saiu || b == saiu)
        else {
            return;
        };
        let sobrou = if a == saiu { b.clone() } else { a.clone() };
        if let Ok(ua) = self.ua_da_chamada(&sobrou) {
            let au = self.audio();
            if let Err(e) = ua
                .troca_fonte(&sobrou, au.fonte)
                .and_then(|()| ua.troca_destino(&sobrou, au.destino))
            {
                warn!(%sobrou, "a volta da conferencia: {e}");
            }
            // O mudo da mesa volta a ser o da ligacao.
            let mudo = trava(&self.chamadas).get(&sobrou).is_some_and(|c| c.mudo);
            if mudo && let Err(e) = ua.mudo(&sobrou, true) {
                warn!(%sobrou, "o mudo depois da conferencia: {e}");
            }
            *trava(&self.medidor) = au.medidor;
            if let Some(c) = trava(&self.chamadas).get_mut(&sobrou) {
                c.referencia = Some(au.referencia);
            }
        }
        info!(%saiu, %sobrou, "fim da conferencia");
        self.avisa(Aviso::Conferencia { a, b, sim: false });
    }

    /// A transferencia com consulta: quem esta em `id` (em espera) passa a
    /// falar com quem esta na `consulta`, e as duas pernas daqui saem.
    pub async fn transfere_para(&self, id: &str, consulta: &str) -> Result<(), String> {
        let (conta, destino) = {
            let chamadas = trava(&self.chamadas);
            let a = chamadas.get(id).ok_or("essa ligação já acabou")?;
            let b = chamadas.get(consulta).ok_or("a outra ligação já acabou")?;
            if !(a.atendida && b.atendida) {
                return Err("as duas ligações precisam estar atendidas".into());
            }
            if a.conta != b.conta {
                return Err("as duas ligações precisam ser da mesma conta".into());
            }
            (a.conta.clone(), b.ramal.clone())
        };
        let ua = self.ua_da_conta(&conta).ok_or("a conta parou")?;
        ua.transfere_para(id, consulta, &destino)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn mensagem(
        &self,
        destino: &str,
        texto: &str,
        conta: Option<&str>,
    ) -> Result<ItemConversa, String> {
        let (conta, ua) = self.ua_para_ligar(conta)?;
        ua.mensagem(destino, texto)
            .await
            .map_err(|e| e.to_string())?;
        let item = ItemConversa {
            quando: agora(),
            conta,
            ramal: destino.to_string(),
            recebida: false,
            nome: None,
            texto: texto.to_string(),
        };
        if let Err(e) = self.guarda.acrescenta_conversa(&item) {
            warn!("conversa: {e}");
        }
        Ok(item)
    }

    /// Cadastra ou edita: grava o arquivo, a senha, e sobe a conta de novo.
    pub async fn salva_conta(self: &Arc<Self>, f: FormConta) -> Result<(), String> {
        let mut conta = Conta::nova(f.usuario.trim(), f.dominio.trim());
        conta.porta = f.porta;
        conta.nome = f
            .nome
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty());
        conta.registra = f.registra;
        conta.principal = f.principal;
        conta.valida().map_err(|e| e.to_string())?;
        let id = conta.id();
        let senha = f.senha.filter(|s| !s.is_empty());
        if f.id_antigo.is_none() && senha.is_none() {
            return Err("digite a senha da conta".into());
        }
        let nova = Linha {
            conta: conta.clone(),
            ua: None,
            registro: EstadoRegistro::Iniciando,
            detalhe: None,
            falha_de_rede: false,
            pbx: None,
            sem_resposta: 0,
            fora_desde: None,
            assinadas: HashSet::new(),
        };
        let ua_antigo = {
            let mut linhas = trava(&self.linhas);
            let repetida = linhas
                .iter()
                .any(|l| l.conta.id() == id && f.id_antigo.as_deref() != Some(id.as_str()));
            if repetida {
                return Err(format!("a conta {id} já está cadastrada"));
            }
            // Editando, a conta fica no mesmo lugar da lista.
            let antiga = f
                .id_antigo
                .as_ref()
                .and_then(|a| linhas.iter_mut().find(|l| &l.conta.id() == a));
            let ua_antigo = match antiga {
                Some(l) => std::mem::replace(l, nova).ua,
                None => {
                    linhas.push(nova);
                    None
                }
            };
            if conta.principal {
                for l in linhas.iter_mut().filter(|l| l.conta.id() != id) {
                    l.conta.principal = false;
                }
            }
            let contas: Vec<Conta> = linhas.iter().map(|l| l.conta.clone()).collect();
            self.guarda.grava_contas(&contas)?;
            ua_antigo
        };
        if let Some(ua) = ua_antigo {
            ua.encerra().await;
        }
        if let Some(antigo) = f.id_antigo.as_deref().filter(|a| *a != id) {
            // Trocou o ramal ou o PBX: a senha vai junto para o id novo.
            if let (None, Some(s)) = (&senha, self.guarda.senha(antigo)) {
                self.guarda.grava_senha(&id, &s)?;
            }
            self.guarda.apaga_senha(antigo)?;
        }
        if let Some(s) = senha {
            self.guarda.grava_senha(&id, &s)?;
        }
        self.avisa_contas();
        self.liga_conta(conta).await;
        Ok(())
    }

    pub async fn remove_conta(&self, id: &str) -> Result<(), String> {
        self.desliga_conta(id).await;
        let contas: Vec<Conta> = {
            let mut linhas = trava(&self.linhas);
            linhas.retain(|l| l.conta.id() != id);
            linhas.iter().map(|l| l.conta.clone()).collect()
        };
        self.guarda.grava_contas(&contas)?;
        self.guarda.apaga_senha(id)?;
        self.avisa_contas();
        Ok(())
    }
}

/// Em quantos segundos atender sozinho a que chegou (None: nao atende). O
/// tempo pedido pelo PBX vale mais que o das preferencias.
fn quando_atender_sozinho(p: &Preferencias, pedido: Option<u32>) -> Option<u32> {
    match p.atender_sozinho {
        AtenderSozinho::Nunca => None,
        AtenderSozinho::QuandoPedir => pedido,
        AtenderSozinho::Sempre => Some(pedido.unwrap_or(u32::from(p.atender_depois.min(60)))),
    }
}

fn estilo_dos_sons(sons: Sons) -> Estilo {
    match sons {
        Sons::Modernos => Estilo::Moderno,
        Sons::Classicos => Estilo::Classico,
    }
}

/// O tom de quando a ligacao acaba: nenhum na que chegou e ninguem atendeu
/// aqui (perdida, recusada, atendida em outro ramal), nem na que estava na
/// espera enquanto outra segue; ocupado na que fizemos e nao completou; o do
/// fim nas outras (desligaram, desistimos de chamar, transferida).
fn tom_do_fim(c: &Chamada, fim: Fim, sobra_outra: bool) -> Option<Tom> {
    if (c.entrada && !c.atendida) || (c.espera && sobra_outra) {
        return None;
    }
    Some(if c.atendida || fim == Fim::Cancelada {
        Tom::Fim
    } else {
        Tom::Ocupado
    })
}

fn onde_tocar(p: &Preferencias) -> som::toque::Onde {
    if p.toque_em_todos {
        som::toque::Onde::Todas
    } else {
        let um = p.alto_falante_toque.as_ref().or(p.alto_falante.as_ref());
        som::toque::Onde::Um(um.cloned())
    }
}

/// O volume do toque (0 a 100) na amplitude: em curva, como o ouvido sente.
/// 50 da o volume do toque aprovado em 26/11.
fn intensidade(volume: u8) -> f32 {
    let v = f32::from(volume.min(100)) / 100.0;
    0.25 * v * v
}

/// O relogio da parede andou bem mais que o do motor (que para enquanto o
/// computador dorme): voltou da suspensao. 15 s de folga para acerto de hora.
fn voltou_da_suspensao(antes: (SystemTime, Instant), agora: (SystemTime, Instant)) -> bool {
    let parede = agora.0.duration_since(antes.0).unwrap_or_default();
    let motor = agora.1.saturating_duration_since(antes.1);
    parede.saturating_sub(motor) > Duration::from_secs(15)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn atende_sozinho_so_quando_pedido() {
        let mut p = Preferencias::default();
        assert_eq!(quando_atender_sozinho(&p, Some(0)), None);
        p.atender_sozinho = AtenderSozinho::QuandoPedir;
        assert_eq!(quando_atender_sozinho(&p, None), None);
        assert_eq!(quando_atender_sozinho(&p, Some(2)), Some(2));
        p.atender_sozinho = AtenderSozinho::Sempre;
        assert_eq!(quando_atender_sozinho(&p, None), Some(3));
        assert_eq!(quando_atender_sozinho(&p, Some(0)), Some(0));
        p.atender_depois = 200;
        assert_eq!(quando_atender_sozinho(&p, None), Some(60));
    }

    #[test]
    fn o_toque_sai_onde_foi_pedido() {
        use som::toque::Onde;
        let mut p = Preferencias {
            alto_falante: Some("headset".into()),
            ..Preferencias::default()
        };
        assert_eq!(onde_tocar(&p), Onde::Um(Some("headset".into())));
        p.alto_falante_toque = Some("caixas".into());
        assert_eq!(onde_tocar(&p), Onde::Um(Some("caixas".into())));
        p.toque_em_todos = true;
        assert_eq!(onde_tocar(&p), Onde::Todas);
    }

    #[test]
    fn suspensao_e_o_relogio_da_parede_pulando() {
        let (p, m) = (SystemTime::now(), Instant::now());
        let normal = (p + Duration::from_secs(5), m + Duration::from_secs(5));
        assert!(!voltou_da_suspensao((p, m), normal));
        let acerto_de_hora = (p + Duration::from_secs(12), m + Duration::from_secs(5));
        assert!(!voltou_da_suspensao((p, m), acerto_de_hora));
        let dormiu = (p + Duration::from_secs(3600), m + Duration::from_secs(5));
        assert!(voltou_da_suspensao((p, m), dormiu));
        // Hora voltando para tras nao e suspensao.
        let para_tras = (p - Duration::from_secs(600), m + Duration::from_secs(5));
        assert!(!voltou_da_suspensao((p, m), para_tras));
    }

    fn chamada(entrada: bool, atendida: bool, espera: bool) -> Chamada {
        Chamada {
            conta: "1001@pbx.exemplo.com.br".into(),
            entrada,
            ramal: "1002".into(),
            nome: None,
            atendida,
            inicio: 0,
            atendida_em: atendida.then_some(0),
            mudo: false,
            espera,
            espera_deles: false,
            faltando: Faltando::default(),
            gravacao: None,
            referencia: None,
            motivo: None,
        }
    }

    #[test]
    fn o_tom_do_fim_de_cada_ligacao() {
        // Atendida, de entrada ou de saida: o do fim, desligue quem desligar.
        for entrada in [true, false] {
            for fim in [Fim::Desligou, Fim::OutroDesligou, Fim::Transferida] {
                let c = chamada(entrada, true, false);
                assert_eq!(tom_do_fim(&c, fim, false), Some(Tom::Fim));
            }
        }
        // A que fizemos e nao completou: ocupado; desistir de chamar, o do fim.
        for fim in [
            Fim::Ocupado,
            Fim::Recusada,
            Fim::Offline,
            Fim::NaoExiste,
            Fim::SemResposta,
            Fim::Falha(503),
        ] {
            assert_eq!(
                tom_do_fim(&chamada(false, false, false), fim, false),
                Some(Tom::Ocupado)
            );
        }
        assert_eq!(
            tom_do_fim(&chamada(false, false, false), Fim::Cancelada, false),
            Some(Tom::Fim)
        );
        // A que chegou e nao foi atendida aqui: calada (o toque ja parou).
        for fim in [Fim::Perdida, Fim::AtendidaEmOutro, Fim::Recusada] {
            assert_eq!(tom_do_fim(&chamada(true, false, false), fim, false), None);
        }
        // A da espera, com outra no ar: calada; sozinha, o do fim.
        assert_eq!(
            tom_do_fim(&chamada(false, true, true), Fim::OutroDesligou, true),
            None
        );
        assert_eq!(
            tom_do_fim(&chamada(false, true, true), Fim::OutroDesligou, false),
            Some(Tom::Fim)
        );
    }
}
