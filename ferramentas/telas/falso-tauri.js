// Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli). Licenca GNU GPL 3 ou posterior.
//
// Um Tauri de mentira para a tela de verdade (janela/ui) rodar no navegador, com dados de exemplo: os prints do
// README e da loja (tira.sh) e a varredura do ingles (varredura.html). `?idioma=en` troca os dados e o idioma.
// Os nomes e ramais sao de exemplo (o repositorio e publico).
'use strict'
;(() => {
  const en = new URLSearchParams(location.search).get('idioma') === 'en'
  const agora = () => Math.round(Date.now() / 1000)
  const hoje = (h, m) => { const d = new Date(); d.setHours(h, m, 0, 0); return Math.round(d / 1000) }
  const conta = '1001@pbx.exemplo.com.br'
  const NOMES = en
    ? { 1002: 'Reception', 1003: 'Finance', 1004: null, 1005: 'Support', 1006: 'Board', 1007: 'Purchasing' }
    : { 1002: 'Recepção', 1003: 'Financeiro', 1004: null, 1005: 'Suporte TI', 1006: 'Diretoria', 1007: 'Compras' }
  const H = (quando, ramal, entrada, atendida, duracao, fim, gravacao) =>
    ({ quando, conta, entrada, ramal, nome: NOMES[ramal] || null, atendida, duracao, fim, gravacao: gravacao || null })
  // As horas do dia passam do momento do print: ficam todas no passado.
  const historico = [
    H(hoje(8, 12) - 86400, '1006', false, true, 312, 'Você desligou'),
    H(hoje(8, 12), '1002', true, true, 95, 'O outro lado desligou', 'r1.opus'),
    H(hoje(8, 40), '1005', true, false, 0, 'Atendida em outro ramal'),
    H(hoje(9, 12), '1003', true, false, 0, 'Ligação perdida'),
    H(hoje(9, 26), '1003', true, false, 0, 'Ligação perdida'),
    H(hoje(9, 41), '1004', false, true, 48, 'Você desligou'),
    H(hoje(9, 58), '1003', true, false, 0, 'Ligação perdida'),
    H(hoje(10, 18), '1007', false, true, 201, 'Você desligou', 'r2.opus')
  ].map(h => h.quando > agora() ? { ...h, quando: h.quando - 86400 } : h).sort((a, b) => a.quando - b.quando)
  const M = (quando, ramal, recebida, texto) => ({ quando, conta, ramal, recebida, nome: recebida ? NOMES[ramal] : null, texto })
  const conversas = en
    ? [M(hoje(9, 50), '1002', true, 'The client at desk 3 is waiting on the line.'), M(hoje(9, 51), '1002', false, 'Calling them now.'),
        M(hoje(9, 52), '1002', true, 'Thanks!'), M(hoje(10, 5), '1005', true, 'The printer on the 2nd floor is back online.')]
    : [M(hoje(9, 50), '1002', true, 'O cliente da mesa 3 está esperando na linha.'), M(hoje(9, 51), '1002', false, 'Já ligo pra ele.'),
        M(hoje(9, 52), '1002', true, 'Obrigada!'), M(hoje(10, 5), '1005', true, 'A impressora do 2º andar voltou.')]
  // A agenda de exemplo (04/12): grupos como as filiais do portal de ramais, com "Setor - Pessoa".
  const G = (nome, itens) => ({ nome, itens: itens.map(([numero, n]) => ({ numero, nome: n })) })
  const agenda = {
    configurada: true,
    atualizada: agora() - 1500,
    erro: null,
    grupos: en
      ? [G('MAIN STORE', [['1001', 'IT - Alex'], ['1002', 'Reception'], ['1003', 'Finance'], ['1005', 'Support'], ['1006', 'Board'], ['1007', 'Purchasing'],
          ['1008', 'Purchasing - Sam'], ['1009', 'Finance - Robin'], ['1010', 'HR - Casey'], ['1011', 'Marketing - Jordan']]),
        G('NORTH STORE', [['2001', 'Front desk'], ['2002', 'Manager - Taylor'], ['2003', 'Bakery'], ['2004', 'Butcher'], ['2005', 'Checkout supervisor']]),
        G('DISTRIBUTION CENTER', [['3001', 'Dock'], ['3002', 'Inventory - Morgan'], ['3003', 'Logistics - Riley'], ['3004', 'Cold storage']])]
      : [G('LOJA CENTRO', [['1001', 'TI - Jurandir'], ['1002', 'Recepção'], ['1003', 'Financeiro'], ['1005', 'Suporte TI'], ['1006', 'Diretoria'], ['1007', 'Compras'],
          ['1008', 'Compras - Bruno'], ['1009', 'Financeiro - Carla'], ['1010', 'RH - Dênis'], ['1011', 'Marketing - Elisa']]),
        G('LOJA DO NORTE', [['2001', 'Atendimento'], ['2002', 'Gerência - Fábio'], ['2003', 'Padaria'], ['2004', 'Açougue'], ['2005', 'Fiscal de caixa']]),
        G('CENTRO DE DISTRIBUIÇÃO', [['3001', 'Doca'], ['3002', 'Estoque - Gabriel'], ['3003', 'Logística - Helena'], ['3004', 'Câmara fria']])]
  }
  const estado = {
    idioma: en ? 'en' : 'pt',
    agenda,
    contas: [{ id: conta, usuario: '1001', dominio: 'pbx.exemplo.com.br', porta: 5060, nome: en ? 'Alex' : 'Jurandir', registra: true, principal: true, registro: 'registrado', detalhe: null, senha: 'chaveiro', pbxMs: 18, pbxEm: agora() - 8, semResposta: false, falhaDeRede: false, foraDesde: null }],
    chamada: null,
    historico: historico.filter(h => h.quando < agora()),
    conversas: conversas.filter(c => c.quando < agora()),
    preferencias: { flavor: 'hexagon', tema: 'sistema', microfone: null, altoFalante: null, volumeVoz: 100, trazerParaFrente: true, sons: 'modernos', toque: 'colmeia', volumeToque: 50, toqueEmTodos: false, toqueNoMaximo: false, pausarMusica: true, atenderSozinho: 'nunca', atenderDepois: 3, gravar: true, guardarGravacoes: 30, cancelarEco: true, reduzirRuido: true, vozNitida: true, permitirNaoPerturbe: true, naoPerturbe: false, permitirFlavor: true, agenda: 'http://pbx.exemplo.com.br/agenda.json' },
    temChaveiro: true,
    pasta: en ? '/home/alex/.config/hexagon-call' : '/home/usuario/.config/hexagon-call',
    registro: (en ? '/home/alex' : '/home/usuario') + '/.local/share/hexagon-call/registro',
    toques: [{ id: 'colmeia', nome: en ? 'Hive' : 'Colmeia' }, { id: 'marimba', nome: 'Marimba' }, { id: 'sino', nome: en ? 'Bell' : 'Sino' }, { id: 'alerta', nome: en ? 'Alert' : 'Alerta', forte: true }],
    apelidos: {},
    favoritos: ['1002', '1005'],
    presencas: { 1002: 'livre', 1003: 'livre', 1004: 'offline', 1005: 'ocupado', 1006: 'tocando', 1007: 'livre' },
    perdidas: 3
  }

  const ouvintes = {}
  const avisa = a => (ouvintes.telefone || []).forEach(f => f({ payload: a }))
  const respostas = {
    estado: () => estado,
    atualizacao: () => ({ versao: '1.4.0', suportado: true, pendente: null }),
    abrir_com_o_sistema: () => true,
    dispositivos: () => ({
      microfones: [{ id: '', nome: en ? 'System default' : 'Padrão do sistema', padrao: false }, { id: 'usb', nome: 'USB Headset', padrao: true }],
      altoFalantes: [{ id: '', nome: en ? 'System default' : 'Padrão do sistema', padrao: false }, { id: 'usb', nome: 'USB Headset', padrao: true }, { id: 'hdmi', nome: 'HDMI', padrao: false }]
    }),
    gravacoes: () => ({ pasta: estado.pasta.replace('.config', '.local/share') + '/gravacoes', quantidade: 2, bytes: 2_400_000 }),
    gravacoes_mais_velhas: () => 0,
    salva_preferencias: () => null,
    nao_perturbe: () => estado,
    favorita: a => { const f = estado.favoritos.filter(r => r !== a.ramal); if (a.sim) f.push(a.ramal); estado.favoritos = f; return f },
    salva_nome: a => ({ ...estado.apelidos, [a.ramal]: a.nome }),
    viu_perdidas: () => null,
    salva_agenda: a => { estado.agenda = a.url ? { ...agenda, atualizada: agora() } : { configurada: false, grupos: [], atualizada: null, erro: null }; return estado.agenda },
    atualiza_agenda: () => { estado.agenda = { ...estado.agenda, atualizada: agora() }; return estado.agenda },
    muda_flavor: a => { estado.preferencias.flavor = a.flavor; return null },
    // A presenca da agenda: guarda cada pedido, para a conferencia da tela.
    ve_ramais: a => { pedidosPresenca.push(a.ramais); return null }
  }
  const pedidosPresenca = []
  window.__falso = { estado, avisa, conta, NOMES, pedidosPresenca }
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => { const f = respostas[cmd]; if (!f) return null; const r = f(args || {}); return r == null ? r : JSON.parse(JSON.stringify(r)) } },
    event: { listen: async (nome, f) => { (ouvintes[nome] = ouvintes[nome] || []).push(f); return () => {} } },
    window: { getCurrentWindow: () => ({ minimize () {}, close () {}, setFocus () {}, startDragging () {} }) }
  }
})()
