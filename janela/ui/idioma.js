// Hexagon Call - Copyright (c) 2026 Jurandir Moratelli (@JJMoratelli). Licenca GNU GPL 3 ou posterior.
//
// O ingles da tela (28/11, para o AppImageHub, que testa com o sistema em ingles). A tela e escrita em portugues
// (app.js) e assim fica: com o idioma "en" vindo do telefone (o do sistema, `src/idioma.rs`), este tradutor troca
// cada texto quando ele e desenhado: o texto inteiro pelo dicionario EN, as frases montadas pelos padroes, e as
// partes separadas por " · " uma a uma. Vale para os textos e para os atributos que se leem (title, aria-label,
// placeholder). O que a pessoa escreveu (mensagens, caminhos, erros em <pre>) fica como esta. Em portugues, nada
// daqui roda. A varredura das telas em ingles (docs/estado.md, "Ingles") acha o que ficou sem traducao.
'use strict'

// O texto em portugues (ja sem os espacos das pontas) e o ingles. Depois, as frases montadas com numeros, nomes e
// tempos: [padrao, como fica]. O padrao casa o texto inteiro; `tr` traduz um pedaco pelo dicionario (o que nao
// estiver la fica como esta), e um "como fica" que da null deixa o proximo padrao tentar.
const EN = {
  // A barra, o trilho e as regioes
  Seções: 'Sections', Chamadas: 'Calls', Conversas: 'Messages', Ramais: 'Extensions', Ajustes: 'Settings',
  Atualização: 'Update', 'Ligação em andamento': 'Call in progress', Gravação: 'Recording', Opções: 'Options',
  Minimizar: 'Minimize', 'Fechar (continua na bandeja)': 'Close (keeps running in the tray)',
  'Sem conta': 'No account', 'Cadastre o seu ramal': 'Add your extension', 'Conta com problema': 'Account with a problem',
  Registrado: 'Registered', Conectando: 'Connecting', Falhou: 'Failed', 'Sem registro': 'Not registered', 'Sem senha': 'No password',
  Parada: 'Stopped', 'Sem resposta do PBX': 'No answer from the PBX', 'Sem conexão com o PBX': 'No connection to the PBX',
  conectando: 'connecting', falhou: 'failed', 'sem senha': 'no password', parada: 'stopped', 'sem resposta': 'no answer',
  reconectando: 'reconnecting', 'não perturbe': 'do not disturb', Status: 'Status', Conexão: 'Connection',
  Disponível: 'Available', 'Recebe as ligações.': 'Takes calls.', 'Não perturbe': 'Do not disturb',
  'Recusa as ligações como ocupado; elas ficam no histórico.': 'Declines calls as busy; they stay in the history.',
  Reconectar: 'Reconnect', principal: 'main',
  // O discador e a ligacao
  Teclado: 'Keypad', 'Ramal, número ou nome': 'Extension, number or name', 'Apagar o último': 'Delete the last one', Apagar: 'Delete',
  'Digite o ramal ou o número.': 'Type the extension or the number.', 'liga.': 'to call.', Ligar: 'Call', 'Ligar por outra conta': 'Call from another account',
  'Ninguém com esse nome por aqui. Digite o ramal.': 'No one by that name here. Type the extension.',
  'Chamada recebida': 'Incoming call', Recusar: 'Decline', Atender: 'Answer', 'Chamando…': 'Calling…', 'Tocando…': 'Ringing…',
  Cancelar: 'Cancel', Mudo: 'Mute', Espera: 'Hold', Transferir: 'Transfer', Desligar: 'Hang up', Abrir: 'Open', Voltar: 'Back',
  'chamando você': 'calling you', 'tocando…': 'ringing…', 'chamando…': 'calling…', 'em espera': 'on hold', 'não te ouço': "can't hear you",
  mudo: 'muted', gravando: 'recording', conferência: 'conference', 'Medindo a qualidade': 'Measuring quality',
  'Sem microfone': 'No microphone', 'Sem alto-falante': 'No speaker', 'Sem microfone e sem alto-falante': 'No microphone and no speaker',
  'Nenhum microfone abriu: o outro lado não te ouve. Conecte um e escolha aqui.': "No microphone opened: the other side can't hear you. Plug one in and pick it here.",
  'Nenhuma saída de som abriu: você não ouve o outro lado.': "No sound output opened: you can't hear the other side.",
  'Nenhum dispositivo de som abriu: ninguém se ouve. Conecte um headset e escolha o microfone.': 'No sound device opened: nobody can hear anyone. Plug in a headset and pick the microphone.',
  'Seu microfone está mudo': 'Your microphone is muted', 'Está mudo no sistema (ou com o volume em zero).': 'It is muted in the system (or the volume is at zero).',
  'Tirar do mudo': 'Unmute', 'Não te ouço': "Can't hear you", 'O microfone está mandando silêncio. Quer testar outro?': 'The microphone is sending silence. Want to try another one?',
  Microfone: 'Microphone', Trocar: 'Change', Outro: 'Other', Usar: 'Use',
  'Tons vão para a ligação': 'Tones go to the call', 'Tons enviados': 'Tones sent',
  'Para menu de atendimento, senha ou ramal de destino. O teclado do computador também envia.': "For phone menus, passwords or the destination extension. The computer's keyboard sends them too.",
  'Ramal para transferir': 'Extension to transfer to', 'Ramal ou número': 'Extension or number', 'Falar antes': 'Talk first',
  'A ligação vai direto para o ramal digitado, e a sua sai.': 'The call goes straight to the extension you typed, and you drop off.',
  Alternar: 'Swap', Conferência: 'Conference', 'Em espera': 'On hold', 'Em espera ·': 'On hold ·', 'Na linha': 'On the line', 'Na linha ·': 'On the line ·',
  'Na conferência': 'In conference', 'Na conferência ·': 'In conference ·', 'Sair e deixar os dois': 'Leave them talking',
  Ligando: 'Calling', 'chamada em espera': 'call waiting', 'em outra ligação': 'on another call',
  'A ligação caiu': 'The call dropped', Fechar: 'Close', 'Ligar de novo': 'Call again',
  'Ligação encerrada': 'Call ended', 'Não completou': 'Did not connect', 'Ligação transferida': 'Call transferred',
  // O fim de cada ligacao (o texto do historico, gravado em portugues)
  'O outro lado desligou': 'The other side hung up', 'Você desligou': 'You hung up', 'Ligação perdida': 'Missed call',
  'Ligação recusada': 'Call declined', 'Ligação cancelada': 'Call cancelled', 'Atendida em outro ramal': 'Answered on another extension',
  'Em outra ligação': 'On another call', 'A ligação falhou': 'The call failed', 'Ninguém respondeu: o PBX desistiu': 'No one answered: the PBX gave up',
  'Esse ramal ou número não existe': "That extension or number doesn't exist", 'Indisponível agora': 'Unavailable right now',
  'Ocupado: o ramal está em outra ligação': 'Busy: the extension is on another call', 'O ramal está offline': 'The extension is offline',
  'Recusada pelo não perturbe': 'Declined by do not disturb',
  // O historico
  'Últimas chamadas': 'Recent calls', Todas: 'All', Perdidas: 'Missed', Perdida: 'Missed', Recusada: 'Declined', Recusadas: 'Declined',
  Filtro: 'Filter', 'Selecionar para excluir': 'Select to delete', 'Toque nas ligações': 'Tap the calls', 'Marcar todas': 'Select all',
  Desmarcar: 'Deselect', Excluir: 'Delete', Hoje: 'Today', Ontem: 'Yesterday', Feita: 'Outgoing', Recebida: 'Incoming',
  Transferida: 'Transferred', 'Não completada': 'Not completed', 'Ouvir a gravação': 'Play the recording', 'Fechar a gravação': 'Close the recording',
  Mensagem: 'Message', 'Nenhuma ligação ainda': 'No calls yet', 'As ligações feitas e recebidas neste computador aparecem aqui.': 'Calls made and received on this computer show up here.',
  'Nenhuma perdida': 'No missed calls', 'Quando alguém ligar e você não atender, aparece aqui.': "When someone calls and you don't answer, it shows up here.",
  ligação: 'call', ligações: 'calls', selecionada: 'selected', selecionadas: 'selected', gravação: 'recording', gravações: 'recordings',
  'gravação apagada': 'recording deleted', 'gravações apagadas': 'recordings deleted', 'ligação excluída': 'call deleted', 'ligações excluídas': 'calls deleted',
  'Apagar também a gravação dela': 'Also delete its recording', 'Nenhuma gravação apagada.': 'No recording deleted.',
  // Conversas
  'Buscar conversa ou digitar um ramal': 'Search messages or type an extension', 'Buscar ou ramal novo': 'Search or extension',
  'Conversa nova': 'New conversation', 'Enter abre': 'Enter opens', 'Você:': 'You:', 'Nenhuma conversa': 'No messages',
  'Digite um ramal na busca para começar uma.': 'Type an extension in the search to start one.',
  'Escolha uma conversa, ou digite um ramal na busca.': 'Pick a conversation, or type an extension in the search.',
  'O PBX aceitou a mensagem (202). O SIP não confirma a entrega.': "The PBX accepted the message (202). SIP doesn't confirm delivery.",
  aceita: 'accepted', Enviar: 'Send', 'Enviar (Enter)': 'Send (Enter)',
  // Ramais
  'Buscar nome ou ramal': 'Search name or extension', Favoritos: 'Favorites', Recentes: 'Recent', 'Em ligação': 'On a call', Livre: 'Free',
  Tocando: 'Ringing', Offline: 'Offline', 'Tirar dos favoritos': 'Unpin', 'Fixar no topo': 'Pin to the top', 'Editar o nome': 'Rename',
  'sem nome ainda': 'no name yet', 'Ninguém com essa busca': 'No one matches that search',
  'Digite o número do ramal para ligar ou mandar mensagem.': 'Type the extension number to call or send a message.',
  'Ninguém por aqui ainda': 'No one here yet', 'Ligue ou mande uma mensagem pela aba Chamadas ou Conversas.': 'Call or send a message from the Calls or Messages tab.',
  'A lista completa, com o nome cadastrado no PBX, vem numa próxima versão. Por enquanto aparece quem já ligou ou mandou mensagem.': 'The full list, with the names from the PBX, comes in a future version. For now it shows who has called or sent a message.',
  'o nome fica só neste computador': 'the name stays on this computer only', Salvar: 'Save', 'Nome salvo.': 'Name saved.', 'Nome tirado.': 'Name removed.',
  // Ajustes
  'Seções das configurações': 'Settings sections', Contas: 'Accounts', Áudio: 'Audio', 'Toques e sons': 'Sounds', Automações: 'Automations',
  Aparência: 'Appearance', Janela: 'Window', Sobre: 'About',
  'Os ramais deste computador. Alguns aparelhos usam mais de um.': 'The extensions on this computer. Some desks use more than one.',
  'senha no chaveiro': 'password in the keyring', 'senha no arquivo': 'password in a file', Editar: 'Edit', Remover: 'Remove',
  'Adicionar outra conta': 'Add another account', 'Cadastrar conta': 'Add account', 'Nova conta': 'New account', Principal: 'Main',
  Ramal: 'Extension', 'O usuário SIP: em geral, o número do ramal.': 'The SIP user: usually the extension number.',
  'Nome que o outro lado vê': 'Name the other side sees', Opcional: 'Optional', 'Servidor do PBX': 'PBX server', Porta: 'Port',
  'UDP. A padrão do SIP é 5060.': 'UDP. The SIP default is 5060.', 'A porta vai de 1 a 65535.': 'The port goes from 1 to 65535.', Senha: 'Password',
  'Deixe vazio para manter a de agora': 'Leave empty to keep the current one', 'Fica no chaveiro do sistema.': "It's kept in the system keyring.",
  'Esta máquina não tem chaveiro: fica num arquivo só seu.': 'This machine has no keyring: it goes in a file only you can read.',
  'Registrar a conta': 'Register the account',
  'Registrar no PBX (para receber ligações e mensagens). Registrar tira o ramal de outro aparelho que esteja nele.': 'Register with the PBX (to receive calls and messages). Registering takes the extension away from any other device using it.',
  'Conta principal': 'Main account',
  'Conta principal: as ligações e mensagens saem por ela. No teclado, a setinha do Ligar troca na hora.': 'Main account: calls and messages go out through it. On the keypad, the arrow next to Call switches it on the spot.',
  'Preencha o ramal e o servidor.': 'Fill in the extension and the server.', 'Salvando…': 'Saving…', 'Remover a conta': 'Remove the account',
  '? Ela sai do registro e a senha é apagada. O histórico fica.': '? It gets unregistered and its password is deleted. The history stays.',
  'Conta removida.': 'Account removed.', 'Conta salva. Conectando ao PBX…': 'Account saved. Connecting to the PBX…',
  'Por onde você fala e ouve nas ligações. "Padrão do sistema" segue o que está escolhido no computador.': 'What you talk and listen through on calls. "System default" follows what is set on the computer.',
  'O que vai para o outro lado.': 'What goes to the other side.', 'Padrão do sistema': 'System default', 'Testar o microfone': 'Test the microphone',
  'Fale alguma coisa: a barra mostra o que ele capta, por 10 segundos.': 'Say something: the bar shows what it picks up, for 10 seconds.',
  'Testar microfone': 'Test microphone', Parar: 'Stop', silêncio: 'silence', 'Voz da ligação': 'Call audio',
  'Onde se ouve quem está do outro lado.': 'Where you hear the other side.',
  'Volume da voz': 'Call volume', 'Acima de 100%, reforça a voz para headset baixo, sem estourar. Vale na hora, até durante a ligação.': 'Above 100%, boosts the voice for a quiet headset, without clipping. Applies right away, even during a call.',
  'Pausar música e vídeo': 'Pause music and video',
  'Ao atender, pausa o que estiver tocando; ao desligar, volta a tocar só o que foi pausado.': 'When you answer, pauses whatever is playing; when you hang up, resumes only what was paused.',
  'Pausar música e vídeo durante a ligação': 'Pause music and video during calls',
  'Este microfone está mudo no sistema': 'This microphone is muted in the system', 'Ou com o volume em zero.': 'Or its volume is at zero.',
  'As outras opções deste computador são definidas pelo administrador.': 'The other options on this computer are set by the administrator.',
  'O arquivo de preferências tem um erro, e nada do que se muda aqui fica gravado até ele ser corrigido ou apagado:': 'The preferences file has an error, and nothing changed here is saved until it is fixed or deleted:',
  'Qualidade da voz': 'Voice quality', 'Cancelar o eco': 'Cancel echo',
  'Com caixa de som em vez de headset, o outro lado não ouve a própria voz de volta.': "With speakers instead of a headset, the other side doesn't hear their own voice back.",
  'Reduzir o ruído do microfone': 'Reduce microphone noise',
  'Tira o ruído constante daqui (ventilador, ar-condicionado) do que vai para o outro lado.': 'Removes steady noise here (fan, air conditioning) from what goes to the other side.',
  'Voz mais nítida': 'Clearer voice', 'Limpa o ruído do que chega do outro lado. Vale a partir da próxima ligação, como as outras.': 'Cleans the noise from what comes from the other side. Applies from the next call on, like the others.',
  'Gravar as ligações': 'Record calls', 'As duas vozes de cada ligação atendida, em Opus: uns 5 MB por hora de conversa.': 'Both voices of every answered call, in Opus: about 5 MB per hour of talk.',
  'Guardar por': 'Keep for', 'As mais antigas se apagam sozinhas.': 'Older ones are deleted on their own.', 'Guardar as gravações por': 'Keep recordings for',
  '1 ano': '1 year', Sempre: 'Always', Pasta: 'Folder', 'Nenhuma gravação ainda.': 'No recordings yet.',
  'O toque de quem liga e os sons da janela.': 'The ringtone for incoming calls and the window sounds.', 'Toques discretos': 'Subtle ringtones',
  'Toques fortes, para sala com barulho': 'Loud ringtones, for noisy rooms', Ouvir: 'Play', 'Como toca': 'How it rings', 'Volume do toque': 'Ringtone volume',
  'Com o volume máximo ligado, o toque vai cheio.': 'With maximum volume on, the ringtone plays at full volume.',
  'Onde o toque sai': 'Where the ringtone plays',
  'Um alto-falante só, ou todos ao mesmo tempo (headset e caixas de som), para ouvir de longe.': 'One speaker, or all of them at once (headset and speakers), to hear it from afar.',
  'O mesmo da voz': 'Same as the call audio', 'Todos os alto-falantes': 'All speakers', 'Um que não está conectado': 'One that is not connected',
  'Volume máximo enquanto toca': 'Maximum volume while ringing',
  'Sobe a saída a 100% e tira o mudo enquanto toca. Quando para, volta ao volume de antes.': 'Raises the output to 100% and unmutes it while ringing. When it stops, the volume goes back to what it was.',
  'Sons da ligação': 'Call sounds', Estilo: 'Style',
  'Chamando, ocupado, fim da ligação e chamada em espera, no alto-falante da voz. Também as teclas e a mensagem.': 'Ringback, busy, call end and call waiting, on the voice speaker. Also the keys and the message.',
  'Estilo dos sons': 'Sound style', Modernos: 'Modern', Clássicos: 'Classic', Chamando: 'Ringback', Ocupado: 'Busy',
  'Fim da ligação': 'Call end', 'Ouvir: Chamando': 'Play: Ringback', 'Ouvir: Ocupado': 'Play: Busy', 'Ouvir: Fim da ligação': 'Play: Call end',
  'O que o app faz sozinho, sem ninguém tocar nele.': 'What the app does on its own, without anyone touching it.',
  'Atender sozinho': 'Auto-answer', Nunca: 'Never', 'Quando o PBX pedir': 'When the PBX asks',
  'O PBX pede no convite da ligação, como num interfone: Call-Info com answer-after, Alert-Info de atendimento automático ou X-AUTOANSWER. No Asterisk, é o SIPAddHeader no plano de discagem.': 'The PBX asks in the call invite, like an intercom: Call-Info with answer-after, an auto-answer Alert-Info or X-AUTOANSWER. In Asterisk, it is SIPAddHeader in the dialplan.',
  'Toda ligação que chegar é atendida, com o microfone aberto. Use só onde isso é esperado, como numa mesa de atendimento com headset.': 'Every incoming call is answered, with the microphone open. Use it only where that is expected, like a support desk with a headset.',
  'Depois de': 'After', 'Quanto tempo toca antes de atender.': 'How long it rings before answering.', 'Atender depois de': 'Answer after', 'Na hora': 'Right away',
  Tema: 'Theme', 'Sistema acompanha o claro ou escuro do computador.': "System follows the computer's light or dark mode.",
  Sistema: 'System', Claro: 'Light', Escuro: 'Dark', Visual: 'Look', 'Muda no arquivo de preferências:': 'Change it in the preferences file:',
  'liga o M Calls.': 'turns on M Calls.',
  'Fechar a janela leva para a bandeja: o app continua recebendo ligação.': 'Closing the window sends it to the tray: the app keeps taking calls.',
  'Trazer para a frente': 'Bring to front',
  'Quando chega ligação, a janela aparece na frente das outras. O aviso no canto da tela aparece sempre.': 'When a call comes in, the window shows up in front of the others. The notification in the corner always shows.',
  'Trazer a janela para a frente': 'Bring the window to the front', 'Abrir com o sistema': 'Open at login',
  'Abre só na bandeja ao entrar no computador, pronto para receber ligação.': 'Opens in the tray only when you log in, ready to take calls.',
  'Softphone SIP para o computador, com ligações e mensagens.': 'SIP softphone for the computer, with calls and messages.',
  'Feito por': 'Made by', Versão: 'Version', 'As versões novas chegam sozinhas: o app avisa e instala quando você mandar.': 'New versions arrive on their own: the app lets you know and installs when you say so.',
  'Procurar atualização': 'Check for updates', 'Procurando…': 'Checking…', Licença: 'License', 'Código aberto: github.com/JMoratelli/HexagonCall': 'Open source: github.com/JMoratelli/HexagonCall', 'voip.empresa.com.br': 'pbx.example.com',
  Arquivos: 'Files', 'Contas, preferências, histórico e conversas, em texto. A senha fica no chaveiro do sistema.': 'Accounts, preferences, history and messages, as text. The password stays in the system keyring.',
  Gravações: 'Recordings', 'As ligações gravadas (Ajustes → Áudio).': 'The recorded calls (Settings → Audio).',
  Registro: 'Log', 'O que o app foi fazendo, para achar a causa de um problema. Fica só neste computador.': 'What the app has been doing, to find the cause of a problem. It stays on this computer.',
  // A atualizacao
  'Atualizar agora': 'Update now', Depois: 'Later', 'Download da atualização': 'Update download', 'O app fecha e abre de novo sozinho.': 'The app closes and opens again on its own.',
  'A atualização não foi instalada': 'The update was not installed', 'Tentar de novo': 'Try again', 'Você já está na versão mais nova.': 'You already have the newest version.',
  // As boas-vindas
  'Cadastre o seu ramal para começar': 'Add your extension to get started',
  'O ramal, o servidor do PBX e a senha. A senha fica no chaveiro do sistema.': 'The extension, the PBX server and the password. The password stays in the system keyring.',
  'O ramal, o servidor do PBX e a senha. A senha fica no chaveiro do sistema (nesta máquina não há chaveiro: ela fica num arquivo só seu).': 'The extension, the PBX server and the password. The password stays in the system keyring (this machine has no keyring: it goes in a file only you can read).',
  // Os avisos
  'Ainda conectando, tente de novo em um instante.': 'Still connecting, try again in a moment.', 'Cadastre uma conta antes de ligar.': 'Add an account before calling.',
  'Conectando de novo ao PBX…': 'Connecting to the PBX again…', 'Digite o número do ramal.': 'Type the extension number.',
  'Digite o ramal com quem falar antes.': 'Type the extension to talk to first.', 'Digite o ramal para onde transferir.': 'Type the extension to transfer to.',
  'Digite um ramal ou número.': 'Type an extension or number.', 'Durante a ligação, não.': 'Not during a call.',
  'Microfone fora do mudo. Fale alguma coisa.': 'Microphone unmuted. Say something.', 'Microfone trocado. Fale alguma coisa.': 'Microphone changed. Say something.',
  'Termine a ligação antes de atualizar.': 'Finish the call before updating.', 'Termine a ligação para discar outro número.': 'Finish the call to dial another number.',
  'Já tem duas ligações. Desligue uma antes.': 'There are already two calls. Hang one up first.',
  'Já tem uma ligação. Desligue antes de ligar de novo.': 'There is already a call. Hang up before calling again.',
  'Não perturbe: as ligações serão recusadas.': 'Do not disturb: calls will be declined.', 'Disponível: as ligações voltam a tocar.': 'Available: calls ring again.',
  'Atendida sozinha (Ajustes → Automações).': 'Auto-answered (Settings → Automations).',
  'A mensagem não saiu': "The message wasn't sent", 'Não abri a gravação': "Couldn't open the recording", 'Não abri a pasta': "Couldn't open the folder",
  'Não apaguei': "Couldn't delete", 'Não conferi as gravações': "Couldn't check the recordings", 'Não consegui procurar': "Couldn't check",
  'Não excluí': "Couldn't delete", 'Não liguei': "Couldn't call", 'Não li o estado': "Couldn't read the state", 'Não mudei': "Couldn't change it",
  'Não removi': "Couldn't remove", 'Não salvei': "Couldn't save", 'Não testei': "Couldn't test", 'Não tocou': "Couldn't play", 'Não troquei': "Couldn't change",
  'O teste não abriu o microfone': "The test couldn't open the microphone", 'O tom não saiu': "The tone wasn't sent",
  'A conferência não começou': "The conference didn't start", 'A espera não funcionou': "Hold didn't work", 'Não alternei': "Couldn't swap",
  'Não atendi': "Couldn't answer", 'Não desliguei': "Couldn't hang up", 'Não mudei o mudo': "Couldn't change mute", 'Não reconectei': "Couldn't reconnect",
  'Não recusei': "Couldn't decline", 'Não tirei do mudo': "Couldn't unmute", 'Não transferi': "Couldn't transfer",
  // Os erros que vem do telefone (Rust)
  'A atualização já está em andamento.': 'The update is already in progress.', 'a conferência precisa de duas ligações atendidas': 'a conference needs two answered calls',
  'a conta dessa ligação parou': "that call's account stopped", 'a conta está numa ligação: reconecta quando ela acabar': 'the account is on a call: it reconnects when the call ends',
  'a conta parou': 'the account stopped', 'a outra ligação ainda não foi atendida': "the other call hasn't been answered yet",
  'a outra ligação já acabou': 'the other call already ended', 'as duas ligações precisam estar atendidas': 'both calls must be answered',
  'as duas ligações precisam ser da mesma conta': 'both calls must be on the same account',
  'as preferências salvas não abriram: nada foi apagado': "the saved preferences didn't open: nothing was deleted",
  'digite a senha da conta': "type the account's password", 'durante a conferência, não': 'not during a conference',
  'durante a conferência, não: tire alguém dela antes': 'not during a conference: remove someone from it first', 'durante a ligação, não': 'not during a call',
  'essa conta não está no ar': "that account isn't online", 'essa ligação já acabou': 'that call already ended',
  'já tem duas ligações: desligue uma antes de ligar': 'there are already two calls: hang one up before calling',
  'nenhuma conta no ar: cadastre uma nas configurações': 'no account online: add one in the settings', 'nenhuma ligação em andamento': 'no call in progress',
  'Neste computador, isso é definido pelo administrador.': 'On this computer, that is set by the administrator.',
  'Neste computador, o não perturbe não está disponível.': 'On this computer, do not disturb is not available.',
  'número inválido': 'invalid number', 'ramal inválido': 'invalid extension', 'sem pasta de configuração no sistema': 'no configuration folder on this system', 'o sistema de som não respondeu': "the sound system didn't respond",
  'sem pasta para as gravações neste sistema': 'no folder for recordings on this system', 'o PBX nao respondeu': "the PBX didn't answer",
  'o outro lado nao aceita tons do teclado (telephone-event)': "the other side doesn't accept keypad tones (telephone-event)",
  // A agenda (04/12) e o flavor pela tela
  Agenda: 'Directory', 'Buscar nome, setor ou ramal': 'Search name, department or extension', 'Mostrar na agenda': 'Show in the directory', Todos: 'All',
  'Lendo a agenda…': 'Reading the directory…', 'Lendo…': 'Reading…', 'Endereço da lista': 'List address', Situação: 'Status', Atualizar: 'Refresh', Tirar: 'Remove',
  'Os ramais de todos, lidos de um endereço e agrupados (por filial, por setor). No app a agenda é só leitura: o que muda, muda na origem.':
    "Everyone's extensions, read from an address and grouped (by branch, by department). In the app the directory is read-only: changes are made at the source.",
  'Uma lista em JSON, em grupos (como a do portal de ramais) ou plana. É lida ao abrir e a cada hora, e fica guardada para quando a rede faltar.':
    'A JSON list, in groups (like an extensions portal) or flat. It is read when the app opens and every hour, and kept for when the network is down.',
  'http://servidor/api/ramais': 'http://server/api/extensions',
  'Tirar a agenda? Ramais volta a mostrar só quem já ligou.': 'Remove the directory? Extensions goes back to showing only who has called.',
  'Sem endereço: Ramais mostra só quem já ligou.': 'No address: Extensions shows only who has called.',
  'Aparece quem já ligou ou mandou mensagem.': 'Shows who has called or sent a message.',
  'Aparece quem já ligou ou mandou mensagem. Para ver todos os ramais, ponha o endereço da agenda em Ajustes → Agenda.':
    'Shows who has called or sent a message. To see every extension, add the directory address in Settings → Directory.',
  'Agenda salva.': 'Directory saved.', 'Agenda tirada.': 'Directory removed.', 'Agenda atualizada.': 'Directory refreshed.',
  'Não atualizou': "Couldn't refresh", 'Não atualizou agora': "Couldn't refresh now",
  'Hexagon Call, em verde, ou M Calls, em vermelho. A janela e a bandeja mudam na hora; as notificações, quando o app abrir de novo.':
    'Hexagon Call, in green, or M Calls, in red. The window and the tray change right away; the notifications, the next time the app opens.',
  'Definido neste computador por quem administra.': 'Set on this computer by the administrator.',
  'o endereço da agenda começa com http:// ou https://': 'the directory address starts with http:// or https://',
  'a agenda não está num formato conhecido (uma lista em JSON, em grupos ou plana)': "the directory isn't in a known format (a JSON list, in groups or flat)",
  'a agenda não tem nenhum número que se disque': 'the directory has no number that can be dialed', 'o endereço da agenda mudou': 'the directory address changed',
  'o servidor da agenda não respondeu a tempo': "the directory server didn't answer in time", 'a resposta é grande demais para uma agenda': 'the answer is too big for a directory'
}

const BOA = { boa: 'Good', fraca: 'Weak', ruim: 'Poor' }
// "às 14:32" ou "em 03/12 às 14:32" (quandoFoi, na app.js).
const quando = t => t.replace(/^em (\d\d\/\d\d) às /, 'on $1 at ').replace(/^às /, 'at ')
const qtd = (n, um, varios) => n + ' ' + (n === '1' ? um : varios)
const EN_PADROES = [
  // A agenda (04/12)
  [/^Agenda: (\d+) ramai?s? em (\d+) grupos?(?: · lida (.+?))?\.(?: Não atualizou agora: (.+)\.)?$/, m =>
    `Directory: ${qtd(m[1], 'extension', 'extensions')} in ${qtd(m[2], 'group', 'groups')}${m[3] ? ' · read ' + quando(m[3]) : ''}.${m[4] ? " Couldn't refresh now: " + tr(m[4]) + '.' : ''}`],
  [/^(\d+) ramai?s? em (\d+) grupos?(?:, lida (.+?))?\.$/, m => `${qtd(m[1], 'extension', 'extensions')} in ${qtd(m[2], 'group', 'groups')}${m[3] ? ', read ' + quando(m[3]) : ''}.`],
  [/^A agenda não carregou: (.+)\.$/, m => `The directory didn't load: ${tr(m[1])}.`],
  [/^Não atualizou: (.+)$/, m => `Couldn't refresh: ${tr(m[1])}`],
  [/^Endereço salvo, mas a lista não veio: (.+)$/, m => `Address saved, but the list didn't come: ${tr(m[1])}`],
  [/^o servidor respondeu (\d+)$/, m => `the server answered ${m[1]}`],
  [/^a agenda tem (\d+) contatos, mais que os (\d+) que o app aceita$/, m => `the directory has ${m[1]} contacts, more than the ${m[2]} the app takes`],
  // O que o PBX respondeu (a pilula da conta e o status)
  [/^o PBX respondeu em (\d+) ms, há (\d+) (s|min)$/, m => `the PBX answered in ${tr(m[1])} ms, ${tr(m[2])} ${tr(m[3])} ago`],
  [/^sem resposta desde (\d\d:\d\d); tenta de novo sozinho a cada 30 s$/, m => `no answer since ${tr(m[1])}; retrying on its own every 30 s`],
  [/^o PBX respondeu (\d{3}) (.*)$/, m => `the PBX answered ${tr(m[1])} ${tr(m[2])}`],
  // A qualidade
  [/^Qualidade (boa|fraca|ruim) \(nota ([\d,]+) de 5\)$/, m => `${BOA[m[1]]} quality (score ${m[2].replace(',', '.')} of 5)`],
  [/^perda (\d+)%$/, m => `loss ${tr(m[1])}%`], [/^variação (\d+) ms$/, m => `jitter ${tr(m[1])} ms`], [/^PBX sem resposta$/, 'PBX not answering'],
  // Quem: ligar, mensagem, ouvir, editar
  [/^Pôr (.+) no campo$/, m => `Put ${tr(m[1])} in the field`], [/^Ligar para (.+)$/, m => `Call ${tr(m[1])}`], [/^Mensagem para (.+)$/, m => `Message ${tr(m[1])}`],
  [/^Mensagens com (.+)$/, m => `Messages with ${tr(m[1])}`], [/^Conversa com (.+)$/, m => `Conversation with ${tr(m[1])}`],
  [/^Ouvir a gravação com (.+)$/, m => `Play the recording with ${tr(m[1])}`], [/^Ouvir (.+)$/, m => `Play ${tr(m[1])}`],
  [/^Tirar (.+) dos favoritos$/, m => `Unpin ${tr(m[1])}`], [/^Fixar (.+) no topo$/, m => `Pin ${tr(m[1])} to the top`],
  [/^Editar o nome de (.+)$/, m => `Rename ${tr(m[1])}`], [/^Editar (.+)$/, m => `Edit ${tr(m[1])}`], [/^Remover (.+)$/, m => `Remove ${tr(m[1])}`],
  [/^Nome do ramal (.+)$/, m => `Name of extension ${tr(m[1])}`], [/^Nome para o (.+)$/, m => `Name for ${tr(m[1])}`], [/^Ramal (.+)$/, m => `Extension ${tr(m[1])}`],
  [/^liga para (.+)\.$/, m => `calls ${tr(m[1])}.`], [/^Ligar por (.+)$/, m => `Call from ${tr(m[1])}`], [/^para (.+)$/, m => `to ${tr(m[1])}`],
  [/^desde (\d\d:\d\d)$/, m => `since ${tr(m[1])}`],
  [/^Nenhuma mensagem com (.+) ainda\. O PBX não guarda mensagens: o que vocês trocarem fica neste computador\.$/, m => `No messages with ${tr(m[1])} yet. The PBX doesn't keep messages: what you exchange stays on this computer.`],
  // A ligacao
  [/^(.+) pôs em espera$/, m => `${tr(m[1])} put you on hold`], [/^(.+) está captando som\. Usar esse\?$/, m => `${tr(m[1])} is picking up sound. Use it?`],
  [/^Teclado · (.+)$/, m => `Keypad · ${tr(m[1])}`], [/^Transferir (.+) para$/, m => `Transfer ${tr(m[1])} to`],
  [/^Transferir vai direto, e a sua sai\. Falar antes deixa (.+) em espera enquanto você fala com o ramal\.$/, m => `Transfer goes straight through, and you drop off. Talk first puts ${tr(m[1])} on hold while you talk to the extension.`],
  [/^Falar com (.+) \((.+) vai para a espera\)$/, m => `Talk to ${tr(m[1])} (${tr(m[2])} goes on hold)`],
  [/^Você, (.+) e (.+) na mesma conversa$/, m => `You, ${tr(m[1])} and ${tr(m[2])} in the same conversation`],
  [/^Passar (.+) para (.+) e sair das duas ligações$/, m => `Hand ${tr(m[1])} over to ${tr(m[2])} and leave both calls`],
  [/^Só (.+) sai da conferência$/, m => `Only ${tr(m[1])} leaves the conference`], [/^Desligar (.+)$/, m => `Hang up ${tr(m[1])}`],
  [/^(.+) e (.+) continuam conversando, e você sai$/, m => `${tr(m[1])} and ${tr(m[2])} keep talking, and you leave`],
  [/^Aos ([\d:]+) de ligação\.$/, m => `After ${tr(m[1])} on the call.`], [/^Aos ([\d:]+) de ligação, com a qualidade ruim\.$/, m => `After ${tr(m[1])} on the call, with poor quality.`],
  [/^(.+) desligou$/, m => `${tr(m[1])} hung up`],
  [/^Transferindo para (.+)…$/, m => `Transferring to ${tr(m[1])}…`], [/^Transferindo (.+) para (.+)…$/, m => `Transferring ${tr(m[1])} to ${tr(m[2])}…`],
  [/^(.+) está ligando \(chamada em espera, na aba Chamadas\)\.$/, m => `${tr(m[1])} is calling (call waiting, in the Calls tab).`],
  [/^Ligação de (.+) recusada: não perturbe\.$/, m => `Call from ${tr(m[1])} declined: do not disturb.`], [/^Ligação perdida de (.+)\.$/, m => `Missed call from ${tr(m[1])}.`],
  [/^Ligação de (.+) atendida em outro ramal\.$/, m => `Call from ${tr(m[1])} answered on another extension.`],
  [/^A ligação falhou: (.+)$/, m => `The call failed: ${tr(m[1])}`], [/^o PBX parou de responder$/, 'the PBX stopped answering'],
  // O historico: as contas, a exclusao, a retencao
  [/^Excluir (\d+) (ligação|ligações) do histórico\?$/, m => `Delete ${tr(m[1])} ${m[1] === '1' ? 'call' : 'calls'} from the history?`],
  [/^Apagar também as (\d+) gravações delas$/, m => `Also delete their ${tr(m[1])} recordings`],
  [/^Guardar por (.+) apaga agora$/, m => `Keeping for ${tr(m[1])} deletes now`], [/^com mais tempo que isso\.$/, 'older than that.'],
  [/^(\d+) (dias)$/, m => `${tr(m[1])} days`],
  // A atualizacao
  [/^Versão (.+) disponível$/, m => `Version ${tr(m[1])} available`],
  [/^Você tem a (.+)\. Para atualizar, o app fecha e abre de novo\.$/, m => `You have ${tr(m[1])}. To update, the app closes and opens again.`],
  [/^Baixando a versão (.+)…$/, m => `Downloading version ${tr(m[1])}…`], [/^Instalando a versão (.+)…$/, m => `Installing version ${tr(m[1])}…`],
  // Os genericos, por ultimo: "3 gravações", "Texto (486)", "Não liguei: o motivo"
  [/^(\d+) (\D.*)$/, m => Object.hasOwn(EN, m[2]) ? `${tr(m[1])} ${EN[m[2]]}` : null],
  [/^(.+) \((\d{3})\)$/, m => Object.hasOwn(EN, m[1]) ? `${EN[m[1]]} (${tr(m[2])})` : null],
  [/^([^:]{3,60}): (.+)$/, m => Object.hasOwn(EN, m[1]) ? `${EN[m[1]]}: ${tr(m[2])}` : null]
]

const NAO_TRADUZ = '.bub, .mono, pre, [translate="no"]'
const ATRIBUTOS = ['title', 'aria-label', 'placeholder']

/** O texto em ingles, ou null quando nao ha traducao (ou ele ja esta em ingles). */
function emIngles (texto) {
  const t = texto.trim()
  if (!t || !/\p{L}/u.test(t)) return null
  let novo = null
  if (Object.hasOwn(EN, t)) novo = EN[t]
  else {
    for (const [padrao, como] of EN_PADROES) {
      const m = t.match(padrao)
      if (m) { novo = typeof como === 'function' ? como(m) : como; if (novo != null) break }
    }
  }
  // O separador numa ponta (" · desde 09:12", "Em espera · "): o resto se traduz sozinho.
  if (novo == null && /^· ./.test(t)) { const resto = tr(t.slice(2)); if (resto !== t.slice(2)) novo = '· ' + resto }
  if (novo == null && /. ·$/.test(t)) { const resto = tr(t.slice(0, -2)); if (resto !== t.slice(0, -2)) novo = resto + ' ·' }
  if (novo == null && t.includes(' · ')) {
    const partes = t.split(' · '), trocadas = partes.map(tr)
    if (trocadas.some((p, i) => p !== partes[i])) novo = trocadas.join(' · ')
  }
  return novo == null || novo === t ? null : texto.replace(t, novo)
}
const tr = x => emIngles(x) ?? x

function traduzNo (no) {
  if (no.nodeType === Node.TEXT_NODE) {
    const pai = no.parentElement
    if (!pai || pai.closest(NAO_TRADUZ) || pai.closest('script, style')) return
    const novo = emIngles(no.data)
    if (novo != null) no.data = novo
  } else if (no.nodeType === Node.ELEMENT_NODE) {
    if (no.closest(NAO_TRADUZ)) return
    for (const a of ATRIBUTOS) {
      const v = no.getAttribute(a)
      if (v == null) continue
      const novo = emIngles(v)
      if (novo != null) no.setAttribute(a, novo)
    }
  }
}
function traduzTudo (raiz) {
  traduzNo(raiz)
  const passeio = document.createTreeWalker(raiz, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT)
  for (let no = passeio.nextNode(); no; no = passeio.nextNode()) traduzNo(no)
}

let tradutorLigado = false
/** Liga o tradutor (uma vez): traduz o que ja esta na tela e, dai em diante, tudo o que for desenhado. */
function ligaTradutor () {
  if (tradutorLigado) return
  tradutorLigado = true
  document.documentElement.lang = 'en'
  traduzTudo(document.documentElement)
  new MutationObserver(registros => {
    for (const r of registros) {
      if (r.type === 'childList') r.addedNodes.forEach(traduzTudo)
      else if (r.type === 'characterData') traduzNo(r.target)
      else if (r.type === 'attributes') traduzNo(r.target)
    }
  }).observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATRIBUTOS })
}
