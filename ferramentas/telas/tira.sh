#!/usr/bin/env bash
# Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli).
# Licenca GNU GPL 3 ou posterior.
#
# tira.sh - os prints do README e da loja (a ficha em pacote/*.metainfo.xml):
# a tela de verdade (janela/ui) no Chrome sem janela, com os dados de exemplo
# do falso-tauri.js, em portugues (docs/telas/pt) e em ingles (docs/telas/en),
# no tamanho da janela do app (780x600) em dobro; e a logo do README
# (docs/telas/logo-claro.png e logo-escuro.png, com o fundo transparente).
#
#   ferramentas/telas/tira.sh
#
# Precisa do Chrome (google-chrome-stable ou chromium; CHROME=... escolhe).
set -euo pipefail
aqui="$(cd "$(dirname "$0")" && pwd)"
raiz="$(cd "$aqui/../.." && pwd)"
saida="$raiz/docs/telas"
chrome="${CHROME:-$(command -v google-chrome-stable || command -v chromium || command -v chromium-browser || true)}"
[ -n "$chrome" ] || { echo "sem o Chrome (CHROME=...)" >&2; exit 1; }

# foto URL ARQUIVO LARGURA ALTURA [opcoes do Chrome]
foto() {
    "$chrome" --headless=new --disable-gpu --no-sandbox --allow-file-access-from-files --hide-scrollbars \
        --force-device-scale-factor=2 --window-size="$3,$4" --virtual-time-budget=6000 "${@:5}" \
        --screenshot="$2" "$1" >/dev/null 2>&1
    echo "${2#"$raiz"/}"
}

for idioma in pt en; do
    mkdir -p "$saida/$idioma"
    for cena in chamadas ligacao chegando ramais conversas ajustes; do
        foto "file://$aqui/telas.html?idioma=$idioma#$cena" "$saida/$idioma/$cena.png" 780 600
    done
done
for tema in claro escuro; do
    foto "file://$aqui/logo.html?tema=$tema" "$saida/logo-$tema.png" 520 130 --default-background-color=00000000
done
