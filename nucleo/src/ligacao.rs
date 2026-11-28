//! Por que uma ligacao acabou, em palavras de quem usa. O codigo SIP vai
//! junto (o suporte reconhece 480 e 486), mas a frase vem primeiro.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fim {
    /// Quem usa o app desligou.
    Desligou,
    /// O outro lado desligou.
    OutroDesligou,
    /// Desistimos antes de atenderem.
    Cancelada,
    /// O outro lado desistiu antes de atendermos, ou ninguem atendeu.
    Perdida,
    /// Tocava aqui e em outros aparelhos (grupo de ramais, fila) e outro
    /// atendeu: o CANCEL veio com o motivo de atendida em outro lugar.
    AtendidaEmOutro,
    Recusada,
    Ocupado,
    Offline,
    NaoExiste,
    SemResposta,
    /// Transferida para outro ramal.
    Transferida,
    Falha(u16),
}

/// O fim de uma ligacao que nao chegou a ser atendida, pela resposta final.
pub const fn fim_por_status(codigo: u16) -> Fim {
    match codigo {
        404 | 484 | 604 => Fim::NaoExiste,
        408 => Fim::SemResposta,
        480 => Fim::Offline,
        486 | 600 => Fim::Ocupado,
        487 => Fim::Cancelada,
        603 => Fim::Recusada,
        _ => Fim::Falha(codigo),
    }
}

/// O cabecalho Reason (RFC 3326) de um CANCEL diz que a ligacao foi atendida
/// em outro lugar: `SIP;cause=200` (o Asterisk manda com o texto "Call
/// completed elsewhere") ou `Q.850;cause=26`. Podem vir varios motivos
/// separados por virgula, e o texto entre aspas pode ter virgula.
pub fn atendida_em_outro_lugar(reason: &str) -> bool {
    fora_das_aspas(reason, ',').into_iter().any(|motivo| {
        let mut campos = fora_das_aspas(motivo, ';').into_iter();
        let protocolo = campos
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_uppercase();
        let causa = campos.find_map(|campo| {
            let (nome, valor) = campo.split_once('=')?;
            nome.trim()
                .eq_ignore_ascii_case("cause")
                .then(|| valor.trim().trim_matches('"').parse::<u16>().ok())
                .flatten()
        });
        matches!(
            (protocolo.as_str(), causa),
            ("SIP", Some(200)) | ("Q.850", Some(26))
        )
    })
}

/// Divide `texto` em `separador`, menos dentro de aspas (com `\"` escapado).
fn fora_das_aspas(texto: &str, separador: char) -> Vec<&str> {
    let mut partes = Vec::new();
    let (mut inicio, mut aspas, mut escapado) = (0, false, false);
    for (i, c) in texto.char_indices() {
        if escapado {
            escapado = false;
        } else if aspas && c == '\\' {
            escapado = true;
        } else if c == '"' {
            aspas = !aspas;
        } else if c == separador && !aspas {
            partes.push(texto.get(inicio..i).unwrap_or_default());
            inicio = i + c.len_utf8();
        }
    }
    partes.push(texto.get(inicio..).unwrap_or_default());
    partes
}

/// O codigo do sipfrag que vem no NOTIFY de uma transferencia (RFC 3515):
/// "SIP/2.0 200 OK" -> 200. A primeira linha basta; o resto, quando vem, sao
/// cabecalhos da resposta.
pub fn codigo_do_sipfrag(corpo: &str) -> Option<u16> {
    let mut partes = corpo.lines().next()?.split_whitespace();
    if !partes.next()?.eq_ignore_ascii_case("SIP/2.0") {
        return None;
    }
    partes
        .next()?
        .parse()
        .ok()
        .filter(|c| (100..700).contains(c))
}

impl Fim {
    pub fn texto(self) -> String {
        match self {
            Self::Desligou => "Você desligou".into(),
            Self::OutroDesligou => "O outro lado desligou".into(),
            Self::Cancelada => "Ligação cancelada".into(),
            Self::Perdida => "Ligação perdida".into(),
            Self::AtendidaEmOutro => "Atendida em outro ramal".into(),
            Self::Recusada => "Ligação recusada".into(),
            Self::Ocupado => "Ocupado: o ramal está em outra ligação (486)".into(),
            // O 480 vem do aparelho desligado e tambem da fila sem ninguem livre:
            // "offline" enganava no segundo caso.
            Self::Offline => "Indisponível agora (480)".into(),
            Self::NaoExiste => "Esse ramal ou número não existe (404)".into(),
            Self::SemResposta => "Ninguém respondeu: o PBX desistiu (408)".into(),
            Self::Transferida => "Ligação transferida".into(),
            // 0: a falha nao veio do PBX (rede, resposta que nao chegou).
            Self::Falha(0) => "A ligação falhou".into(),
            Self::Falha(codigo) => format!("A ligação falhou ({codigo})"),
        }
    }

    /// Se a ligacao chegou a ser atendida.
    pub const fn foi_atendida(self) -> bool {
        matches!(
            self,
            Self::Desligou | Self::OutroDesligou | Self::Transferida
        )
    }
}

/// O Refer-To da transferencia com consulta (RFC 5589): o destino com o
/// Replaces do dialogo da consulta (RFC 3891), escapado como cabecalho da URI.
/// Quem recebe (o PBX) compara o to-tag com a tag dele e o from-tag com a
/// nossa: o to-tag e a tag do outro lado do dialogo.
pub fn refer_to_com_consulta(uri: &str, call_id: &str, tag_dele: &str, tag_nossa: &str) -> String {
    let replaces = format!("{call_id};to-tag={tag_dele};from-tag={tag_nossa}");
    format!("<{uri}?Replaces={}>", escapa_na_uri(&replaces))
}

/// Escapa (%XX) tudo o que nao e "unreserved" da RFC 3261 (o @ do Call-ID, o
/// ; e o = do Replaces).
fn escapa_na_uri(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len() * 3);
    for b in texto.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            saida.push(char::from(b));
        } else {
            saida.push_str(&format!("%{b:02X}"));
        }
    }
    saida
}

/// O PBX pede para atender sozinho (o interfone): `X-AUTOANSWER: true`,
/// `Call-Info` com `answer-after=N` ou "auto answer" (os do MicroSIP) e
/// `Alert-Info` com `alert-autoanswer`, "auto answer" ou `intercom` (o de
/// outros telefones). Recebe os cabecalhos do INVITE (nome, valor); devolve em
/// quantos segundos atender (ate 60), ou None se nao pediu.
pub fn pede_para_atender<'a>(
    cabecalhos: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Option<u32> {
    cabecalhos
        .into_iter()
        .filter_map(|(nome, valor)| {
            let v = valor.to_ascii_lowercase();
            if nome.eq_ignore_ascii_case("X-AUTOANSWER") {
                matches!(v.trim(), "true" | "1").then_some(0)
            } else if nome.eq_ignore_ascii_case("Call-Info") {
                answer_after(&v).or_else(|| v.contains("auto answer").then_some(0))
            } else if nome.eq_ignore_ascii_case("Alert-Info") {
                ["alert-autoanswer", "auto answer", "autoanswer", "intercom"]
                    .iter()
                    .any(|p| v.contains(p))
                    .then_some(0)
            } else {
                None
            }
        })
        .min()
}

/// O N de `answer-after=N` (ja em minusculas), ate 60.
fn answer_after(valor: &str) -> Option<u32> {
    let (_, resto) = valor.split_once("answer-after")?;
    let digitos: String = resto
        .trim_start()
        .strip_prefix('=')?
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .take(4)
        .collect();
    digitos.parse::<u32>().ok().map(|n| n.min(60))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_refer_to_da_consulta_leva_o_replaces_escapado() {
        assert_eq!(
            refer_to_com_consulta(
                "sip:1003@pbx.exemplo.com.br",
                "a1b2@192.0.2.10",
                "as-77",
                "nos 9"
            ),
            "<sip:1003@pbx.exemplo.com.br?Replaces=a1b2%40192.0.2.10%3Bto-tag%3Das-77%3Bfrom-tag%3Dnos%209>"
        );
    }

    #[test]
    fn o_pbx_pede_para_atender_de_varios_jeitos() {
        assert_eq!(pede_para_atender([("X-AUTOANSWER", "TRUE")]), Some(0));
        assert_eq!(pede_para_atender([("x-autoanswer", "0")]), None);
        assert_eq!(
            pede_para_atender([("Call-Info", "<sip:pbx.exemplo.com.br>;answer-after=3")]),
            Some(3)
        );
        assert_eq!(
            pede_para_atender([("Call-Info", ";Answer-After = 0")]),
            Some(0)
        );
        assert_eq!(
            pede_para_atender([("Call-Info", "answer-after=600")]),
            Some(60)
        );
        assert_eq!(
            pede_para_atender([("Call-Info", "<http://x/a.png>;purpose=icon")]),
            None
        );
        assert_eq!(pede_para_atender([("Call-Info", "Auto Answer")]), Some(0));
        assert_eq!(
            pede_para_atender([("Alert-Info", "<http://127.0.0.1>;info=alert-autoanswer")]),
            Some(0)
        );
        assert_eq!(pede_para_atender([("Alert-Info", "intercom")]), Some(0));
        assert_eq!(
            pede_para_atender([("Alert-Info", "<http://x>;info=Bellcore-dr2")]),
            None
        );
        // O menor tempo pedido vale.
        assert_eq!(
            pede_para_atender([("Call-Info", "answer-after=5"), ("X-AUTOANSWER", "1")]),
            Some(0)
        );
        assert_eq!(pede_para_atender([("Subject", "answer-after=0")]), None);
        assert_eq!(pede_para_atender(std::iter::empty()), None);
    }

    #[test]
    fn os_codigos_que_o_pbx_manda() {
        assert_eq!(fim_por_status(480), Fim::Offline);
        assert_eq!(fim_por_status(486), Fim::Ocupado);
        assert_eq!(fim_por_status(600), Fim::Ocupado);
        assert_eq!(fim_por_status(603), Fim::Recusada);
        assert_eq!(fim_por_status(404), Fim::NaoExiste);
        assert_eq!(fim_por_status(487), Fim::Cancelada);
        assert_eq!(fim_por_status(408), Fim::SemResposta);
        assert_eq!(fim_por_status(503), Fim::Falha(503));
    }

    #[test]
    fn o_sipfrag_do_notify_da_transferencia() {
        assert_eq!(codigo_do_sipfrag("SIP/2.0 100 Trying\r\n"), Some(100));
        assert_eq!(codigo_do_sipfrag("SIP/2.0 200 OK"), Some(200));
        assert_eq!(
            codigo_do_sipfrag("SIP/2.0 503 Service Unavailable\r\nRetry-After: 5\r\n"),
            Some(503)
        );
        assert_eq!(codigo_do_sipfrag(""), None);
        assert_eq!(codigo_do_sipfrag("<presence/>"), None);
        assert_eq!(codigo_do_sipfrag("SIP/2.0 OK"), None);
        assert_eq!(codigo_do_sipfrag("SIP/2.0 99 Baixo"), None);
    }

    #[test]
    fn o_reason_de_atendida_em_outro_lugar() {
        // O que o chan_sip e o chan_pjsip mandam.
        assert!(atendida_em_outro_lugar(
            r#"SIP;cause=200;text="Call completed elsewhere""#
        ));
        assert!(atendida_em_outro_lugar("Q.850;cause=26"));
        assert!(atendida_em_outro_lugar(" sip ; CAUSE = 200 "));
        // Mais de um motivo, e virgula e aspas escapadas dentro do texto.
        assert!(atendida_em_outro_lugar(
            r#"Q.850;cause=16;text="a, \"b\", c", SIP;cause=200"#
        ));
        assert!(!atendida_em_outro_lugar("Q.850;cause=16"));
        assert!(!atendida_em_outro_lugar(r#"SIP;text="cause=200""#));
        assert!(!atendida_em_outro_lugar("SIP;cause=487"));
        assert!(!atendida_em_outro_lugar(""));
        assert!(!Fim::AtendidaEmOutro.foi_atendida());
    }

    #[test]
    fn a_frase_leva_o_codigo_quando_ajuda() {
        assert_eq!(Fim::Offline.texto(), "Indisponível agora (480)");
        assert_eq!(Fim::Falha(503).texto(), "A ligação falhou (503)");
        assert!(Fim::Desligou.foi_atendida());
        assert!(!Fim::Ocupado.foi_atendida());
    }
}
