// Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli). Licenca GNU GPL 3 ou posterior.
//
// A varredura do ingles (varre.sh): com o idioma "en", passa pelas cenas da tela (ligacao, conferencia, ramais,
// cada secao dos ajustes, os avisos...) e junta o texto e os atributos lidos que ainda parecem portugues. O que sair
// e o que falta no dicionario da janela/ui/idioma.js (ou um nome dos dados de exemplo).
'use strict'
const PT = /[áàâãéêíóôõúçÁÉÍÓÚÇ]|\b(da|dos|das|para|com|sem|não|você|seu|sua|uma|um|em|na|nos|nas|ao|pelo|pela|ou|que|ligação|ligações|ligar|ramal|ramais|conta|contas|senha|mensagem|mensagens|conversa|conversas|chamada|chamadas|perdida|perdidas|atender|recusar|desligar|mudo|espera|teclado|transferir|ajustes|sobre|janela|tocar|toque|toques|gravar|aqui|agora|hoje|ontem|todas|todos|nenhum|nenhuma|salvar|cancelar|voltar|excluir|remover|editar|ouvir|abrir|fechar|tocando|chamando|atendida|recebida|feita|recusada|cancelada|desligou|ligou|minutos|dias|ano|vezes|segundos|nome|marcar|desmarcar|tema|claro|escuro|sistema|padrão|alto-falante|microfone|versão|licença|arquivos|pasta|buscar|ninguém|digite|cadastrar|conectando|registrado|falhou|parada|livre|ocupado)\b/i
const achados = new Map()
const zona = '.bub, .citem .pv, .mono, pre, [translate="no"], #varredura'
function junta (cena) {
  const passeio = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT)
  // Os dominios e enderecos (pbx.exemplo.com.br, github.com/...) ficam de fora: o "com" deles nao e portugues.
  const semDominio = t => t.replace(/\S*[\w-]+(\.[\w-]+)+\S*/g, '')
  const ve = t => { t = t.trim(); if (t && PT.test(semDominio(t)) && !achados.has(t)) achados.set(t, cena) }
  for (let n = passeio.nextNode(); n; n = passeio.nextNode()) {
    if (n.nodeType === 3) { if (n.parentElement && !n.parentElement.closest(zona) && !n.parentElement.closest('[hidden]')) ve(n.data) }
    else if (!n.closest(zona)) for (const a of ['title', 'aria-label', 'placeholder']) { const v = n.getAttribute(a); if (v) ve(v) }
  }
}
const espera = ms => new Promise(r => setTimeout(r, ms))
const clica = sel => { const e = document.querySelector(sel); if (e) e.click(); return !!e }
const conta = window.__falso.conta
const CENAS = [
  ['discador', async () => { go('chamadas') }],
  ['discador-agenda', async () => { state.dial = 'dock'; renderMatch(); await espera(30); junta('discador-agenda'); state.dial = ''; renderMatch() }],
  ['perdidas', async () => { clica('[data-act="hseg"][data-v="perdidas"]'); await espera(50); clica('[data-act="hseg"][data-v="all"]') }],
  ['selecao', async () => { clica('[data-act="sel-entra"]'); await espera(50); clica('[data-act="marca"]'); await espera(50); junta('selecao'); clica('[data-act="exclui-hist"]'); await espera(50); junta('selecao-confirma'); clica('[data-act="exclui-nao"]'); clica('[data-act="sel-sai"]') }],
  ['chegando', async () => { recebe({ tipo: 'recebendo', id: 'c1', ramal: '1002', conta, nome: null }) }],
  ['faixa', async () => { go('conversas'); await espera(50); junta('faixa'); go('chamadas') }],
  ['atendida', async () => { recebe({ tipo: 'atendida', id: 'c1', codec: 'PCMA', gravando: true }); recebe({ tipo: 'qualidade', id: 'c1', nivel: 2, mos: 3.8, perda: 5, variacaoMs: 20, pbxMs: 40 }) }],
  ['sem-audio', async () => { recebe({ tipo: 'sem-audio', id: 'c1', microfone: 'x', altoFalante: null }); await espera(30); junta('sem-mic'); recebe({ tipo: 'sem-audio', id: 'c1', microfone: null, altoFalante: 'x' }); await espera(30); junta('sem-fone'); state.call.semFone = null; state.call.semMic = null; recebe({ tipo: 'microfone', id: 'c1', silencio: true, mudo: true, alternativas: [] }); await espera(30); junta('mic-mudo'); recebe({ tipo: 'microfone', id: 'c1', silencio: true, mudo: false, alternativas: [{ id: 'm2', nome: 'USB' }] }); await espera(30); junta('nao-ouco'); recebe({ tipo: 'microfone', id: 'c1', silencio: false, mudo: false, alternativas: [] }) }],
  ['espera-deles', async () => { recebe({ tipo: 'espera', id: 'c1', sim: true }); await espera(30); junta('espera-deles'); go('ramais'); await espera(30); junta('faixa-ativa'); go('chamadas'); recebe({ tipo: 'espera', id: 'c1', sim: false }) }],
  ['teclado', async () => { clica('[data-act="panel"][data-v="dtmf"]') }],
  ['transferir', async () => { clica('[data-act="panel"][data-v="call"]'); await espera(30); clica('[data-act="panel"][data-v="transfer"]') }],
  ['outra-chega', async () => { clica('[data-act="panel"][data-v="call"]'); recebe({ tipo: 'recebendo', id: 'c2', ramal: '1005', conta, nome: null, espera: true }) }],
  ['outra-espera', async () => { recebe({ tipo: 'segurada', id: 'c1', sim: true }); recebe({ tipo: 'atendida', id: 'c2', codec: 'PCMA', gravando: false }); await espera(30); junta('outra-espera'); clica('[data-act="panel"][data-v="transfer"]'); await espera(30); junta('transferir-com-outra'); clica('[data-act="panel"][data-v="call"]') }],
  ['conferencia', async () => { recebe({ tipo: 'conferencia', a: 'c2', b: 'c1', sim: true }) }],
  ['fim', async () => { recebe({ tipo: 'conferencia', a: 'c2', b: 'c1', sim: false }); recebe({ tipo: 'encerrada', id: 'c1', item: { quando: Math.round(Date.now() / 1000), conta, entrada: true, ramal: '1002', nome: null, atendida: true, duracao: 75, fim: 'O outro lado desligou', gravacao: null } }); recebe({ tipo: 'encerrada', id: 'c2', item: { quando: Math.round(Date.now() / 1000), conta, entrada: true, ramal: '1005', nome: null, atendida: true, duracao: 30, fim: 'A ligação falhou: o PBX parou de responder', gravacao: null } }) }],
  ['perdida', async () => { await espera(2100); recebe({ tipo: 'recebendo', id: 'c3', ramal: '1007', conta, nome: null }); recebe({ tipo: 'encerrada', id: 'c3', item: { quando: Math.round(Date.now() / 1000), conta, entrada: true, ramal: '1007', nome: null, atendida: false, duracao: 0, fim: 'Ligação perdida', gravacao: null } }) }],
  ['conversas', async () => { go('conversas'); await espera(30); clica('[data-act="open"]') }],
  ['ramais', async () => { go('ramais'); await espera(30); junta('ramais'); clica('[data-act="nome-edita"]') }],
  ['busca-ramal', async () => { clica('[data-act="nome-nao"]'); state.rq = '4321'; renderDlist(); await espera(30); junta('busca-ramal'); state.rq = 'zzzz'; renderDlist() }],
  ['filtro-agenda', async () => { state.rq = ''; renderRamais(); await espera(30); clica('[data-act="filtro-agenda"]'); await espera(30); junta('filtro-agenda'); clica('[data-act="filtrou"][data-v="*"]'); await espera(30); junta('agenda-todos') }],
  ['agenda-rodape', async () => { for (const a of [{ configurada: false, grupos: [], atualizada: null, erro: null }, { configurada: true, grupos: [], atualizada: null, erro: null }, { configurada: true, grupos: [], atualizada: null, erro: 'o servidor respondeu 502' }]) { mudouAgenda(a); await espera(30); junta('agenda-rodape') } mudouAgenda(window.__falso.estado.agenda) }],
  ['ajustes', async () => { state.rq = ''; go('ajustes') }],
  ['conta-form', async () => { clica('[data-act="edita-conta"]'); await espera(30); junta('conta-form'); clica('[data-act="form-cancela"]'); await espera(30); clica('[data-act="remove-conta"]'); await espera(30); junta('remove-conta'); clica('[data-act="remove-cancela"]'); clica('[data-act="nova-conta"]') }],
  ['agenda', async () => { clica('[data-act="form-cancela"]'); clica('[data-act="secao"][data-v="agenda"]'); await espera(30); junta('agenda'); state.confirmaAgenda = true; renderView(); await espera(30); junta('agenda-confirma'); state.confirmaAgenda = false; state.agenda = { ...state.agenda, erro: 'o servidor respondeu 502' }; renderView(); await espera(30); junta('agenda-erro'); state.agenda = { configurada: false, grupos: [], atualizada: null, erro: null }; indexaAgenda(); renderView(); await espera(30); junta('agenda-sem'); mudouAgenda(window.__falso.estado.agenda) }],
  ['audio', async () => { clica('[data-act="form-cancela"]'); clica('[data-act="secao"][data-v="audio"]'); await espera(100); junta('audio'); clica('[data-act="testa-mic"]'); await espera(30); junta('teste-mic'); mostraNivel({ db: -30, mudo: true }); await espera(30); junta('mic-mudo-teste') }],
  ['toques', async () => { clica('[data-act="secao"][data-v="toques"]'); await espera(60); junta('toques'); clica('[data-k="altoFalanteToque"]') }],
  ['automacoes', async () => { closePop(); for (const v of ['nunca', 'quando-pedir', 'sempre']) { state.prefs.atenderSozinho = v; clica('[data-act="secao"][data-v="automacoes"]'); await espera(30); junta('automacoes-' + v) } }],
  ['aparencia', async () => { clica('[data-act="secao"][data-v="aparencia"]'); await espera(30); junta('aparencia'); clica('[data-k="flavor"]'); await espera(30); junta('flavor'); closePop(); state.prefs.permitirFlavor = false; renderView(); await espera(30); junta('flavor-travado'); state.prefs.permitirFlavor = true; renderView() }],
  ['janela', async () => { clica('[data-act="secao"][data-v="janela"]') }],
  ['sobre', async () => { clica('[data-act="secao"][data-v="sobre"]') }],
  ['status', async () => { clica('[data-act="status"]') }],
  ['atualizacao', async () => { closePop(); for (const f of [{ tipo: 'disponivel', release: { tag: 'v9.9.9' } }, { tipo: 'baixando', fracao: 0.4 }, { tipo: 'instalando' }, { tipo: 'erro', mensagem: 'x' }]) { recebeAtualizacao(f); await espera(30); junta('atualizacao-' + f.tipo) } }],
  ['boas-vindas', async () => { state.contas = []; go('chamadas') }]
]
async function varre () {
  await espera(1200)
  for (const [nome, f] of CENAS) {
    try { await f() } catch (e) { achados.set('ERRO na cena ' + nome + ': ' + e.message, nome) }
    await espera(80)
    junta(nome)
  }
  const pre = document.createElement('pre'); pre.id = 'varredura'
  pre.textContent = JSON.stringify([...achados.entries()])
  document.body.appendChild(pre)
}
varre()
