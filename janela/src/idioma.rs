//! O idioma do app (pedido de 28/11, para o AppImageHub, que testa com o
//! sistema em ingles): o do sistema. Portugues quando o sistema esta em
//! portugues, ingles nos outros; `idioma = "pt"` ou `"en"` no
//! `preferencias.toml` fixa um dos dois. A tela e escrita em portugues e, em
//! ingles, a `ui/idioma.js` traduz; aqui ficam so os textos que nao passam
//! pela tela (avisos do sistema e o menu da bandeja).

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Idioma {
    #[default]
    Pt,
    En,
}

/// O idioma de um locale (`pt_BR.UTF-8`, `pt-BR`, `en_US`, `C`).
pub fn de_locale(locale: &str) -> Idioma {
    if locale.trim().to_ascii_lowercase().starts_with("pt") {
        Idioma::Pt
    } else {
        Idioma::En
    }
}

/// O do sistema. No Linux, as variaveis do locale na ordem do gettext
/// (`LANGUAGE` so vale com um locale que nao seja o C); no Windows, o
/// `LocaleName` do usuario no registro.
pub fn do_sistema() -> Idioma {
    #[cfg(windows)]
    {
        windows_registry::CURRENT_USER
            .open(r"Control Panel\International")
            .and_then(|k| k.get_string("LocaleName"))
            .map_or(Idioma::En, |l| de_locale(&l))
    }
    #[cfg(not(windows))]
    {
        let var = |n: &str| std::env::var(n).ok().filter(|v| !v.trim().is_empty());
        let locale = var("LC_ALL")
            .or_else(|| var("LC_MESSAGES"))
            .or_else(|| var("LANG"));
        let c = locale
            .as_deref()
            .is_none_or(|l| l == "C" || l.starts_with("C.") || l == "POSIX");
        if !c
            && let Some(primeiro) = var("LANGUAGE")
                .and_then(|l| l.split(':').find(|x| !x.is_empty()).map(str::to_string))
        {
            return de_locale(&primeiro);
        }
        locale.map_or(Idioma::En, |l| de_locale(&l))
    }
}

static ATUAL: OnceLock<Idioma> = OnceLock::new();

/// Decide uma vez, ao abrir: o das preferencias, ou o do sistema.
pub fn escolhe(preferido: Option<Idioma>) -> Idioma {
    *ATUAL.get_or_init(|| preferido.unwrap_or_else(do_sistema))
}

pub fn atual() -> Idioma {
    ATUAL.get().copied().unwrap_or_default()
}

/// O texto no idioma do app: em portugues, ele mesmo.
pub fn tr(pt: &'static str) -> &'static str {
    if atual() == Idioma::Pt {
        return pt;
    }
    em_ingles(pt).unwrap_or(pt)
}

/// "3 ligações perdidas".
pub fn ligacoes_perdidas(n: u32) -> String {
    match (atual(), n) {
        (Idioma::Pt, 1) => "1 ligação perdida".into(),
        (Idioma::Pt, n) => format!("{n} ligações perdidas"),
        (Idioma::En, 1) => "1 missed call".into(),
        (Idioma::En, n) => format!("{n} missed calls"),
    }
}

/// "Abrir o Hexagon Call", no menu da bandeja.
pub fn abrir_o(nome: &str) -> String {
    match atual() {
        Idioma::Pt => format!("Abrir o {nome}"),
        Idioma::En => format!("Open {nome}"),
    }
}

/// Os textos do Rust que aparecem para quem usa fora da tela.
fn em_ingles(pt: &str) -> Option<&'static str> {
    Some(match pt {
        "Abrir" => "Open",
        "Sair" => "Quit",
        "Atender" => "Answer",
        "Recusar" => "Decline",
        "Responder" => "Reply",
        "Ligar de volta" => "Call back",
        "Ligação de" => "Call from",
        "Ligação perdida" => "Missed call",
        "chamando você" => "calling you",
        _ => return None,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_idioma_vem_do_locale() {
        assert_eq!(de_locale("pt_BR.UTF-8"), Idioma::Pt);
        assert_eq!(de_locale("pt-PT"), Idioma::Pt);
        assert_eq!(de_locale("PT"), Idioma::Pt);
        assert_eq!(de_locale("en_US.UTF-8"), Idioma::En);
        assert_eq!(de_locale("C"), Idioma::En);
        assert_eq!(de_locale("es_ES"), Idioma::En);
        assert_eq!(de_locale(""), Idioma::En);
    }
}
