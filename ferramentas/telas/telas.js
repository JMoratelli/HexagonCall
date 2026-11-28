// Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli). Licenca GNU GPL 3 ou posterior.
//
// As cenas dos prints: a do hash (#chamadas, #ligacao, #chegando, #ramais, #conversas, #ajustes) monta a tela com
// os avisos que o telefone mandaria. O tira.sh abre uma por vez e tira o print.
'use strict'
;(() => {
  const { avisa, conta } = window.__falso
  const espera = ms => new Promise(r => setTimeout(r, ms))
  const CENAS = {
    async chamadas () { go('chamadas') },
    async ligacao () {
      // Uma ligacao com a Recepcao em espera e o Suporte no ar, com as barras da qualidade.
      avisa({ tipo: 'recebendo', id: 'c1', ramal: '1002', conta, nome: null })
      avisa({ tipo: 'atendida', id: 'c1', codec: 'PCMA', gravando: true })
      avisa({ tipo: 'recebendo', id: 'c2', ramal: '1005', conta, nome: null, espera: true })
      avisa({ tipo: 'segurada', id: 'c1', sim: true })
      avisa({ tipo: 'atendida', id: 'c2', codec: 'PCMA', gravando: true })
      await espera(1200)
      state.call.t0 = Date.now() - 95_000
      state.outra.t0 = Date.now() - 161_000
      avisa({ tipo: 'qualidade', id: 'c2', nivel: 3, mos: 4.4, perda: 0, variacaoMs: 9, pbxMs: 38 })
      renderLeft()
    },
    async chegando () {
      avisa({ tipo: 'recebendo', id: 'c3', ramal: '1006', conta, nome: null })
      // Depois da entrada (o painel aparece aos poucos), desenha de novo: o print sai com ele inteiro.
      await espera(900); renderLeft()
    },
    async ramais () { go('ramais') },
    async conversas () { go('conversas'); await espera(50); const b = document.querySelector('[data-act="open"][data-v="1002"]'); if (b) b.click() },
    async ajustes () {
      state.prefs.tema = 'escuro'; renderChrome()
      go('ajustes'); await espera(50)
      const b = document.querySelector('[data-act="secao"][data-v="audio"]'); if (b) b.click()
    }
  }
  setTimeout(async () => {
    const cena = CENAS[location.hash.slice(1)] || CENAS.chamadas
    await cena()
    // O foco do campo pisca o cursor no print: sai.
    if (document.activeElement) document.activeElement.blur()
  }, 500)
})()
