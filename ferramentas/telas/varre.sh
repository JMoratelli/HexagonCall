#!/usr/bin/env bash
# Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli).
# Licenca GNU GPL 3 ou posterior.
#
# varre.sh - a varredura do ingles: abre a varredura.html no Chrome sem janela,
# com o idioma "en", e lista o que ainda parece portugues, com a cena em que
# apareceu. Vazio (ou so nomes dos dados de exemplo) e o esperado.
#
#   ferramentas/telas/varre.sh
set -euo pipefail
aqui="$(cd "$(dirname "$0")" && pwd)"
chrome="${CHROME:-$(command -v google-chrome-stable || command -v chromium || command -v chromium-browser || true)}"
[ -n "$chrome" ] || { echo "sem o Chrome (CHROME=...)" >&2; exit 1; }
"$chrome" --headless=new --disable-gpu --no-sandbox --allow-file-access-from-files --virtual-time-budget=25000 \
    --dump-dom "file://$aqui/varredura.html?idioma=en" 2>/dev/null | python3 -I -c '
import html, json, re, sys
m = re.search(r"<pre id=\"varredura\">(.*?)</pre>", sys.stdin.read(), re.S)
if not m:
    sys.exit("a varredura nao terminou")
achados = json.loads(html.unescape(m.group(1)))
for texto, cena in achados:
    print(cena, "|", texto)
print(len(achados), "textos que parecem portugues", file=sys.stderr)
'
