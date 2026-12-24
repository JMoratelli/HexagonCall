# Estado

O que está validado, o que falta e as decisões tomadas. Atualizar ao fim de cada etapa.

## Decisões (26/11/2026)

- Só **computador**, sem app de celular. Linux e Windows.
- **GNU GPL 3 ou posterior**. Não é para vender.
- Mensagens pelo próprio SIP (MESSAGE). As limitações são conhecidas: o PBX aceita (202), não confirma entrega nem
  leitura, e não guarda para quem está offline. No máximo um aviso de "offline".
- **Janela pequena** (uns 780 × 600), não tela cheia. Abre em Chamadas, no teclado, com o campo em foco e as últimas
  chamadas ao lado. Abas: Chamadas, Conversas, Ramais; configurações na engrenagem.
- **Ligação chegando**: uma notificação pequena no canto da tela, que não se desliga. Trazer a janela principal para a
  frente é opcional nas configurações.
- **Toques discretos**, para não irritar.
- Fechar a janela leva para a **bandeja** (o app continua recebendo ligação).
- **Várias contas** no mesmo aparelho (alguns usam mais de uma). No motor, cada conta é um `Ua`, com porta e registro
  próprios.
- **Distribuição e atualização** (decisão de 26/11): no Linux, **AppImage** publicada nas releases do GitHub, o que
  simplifica a atualização. No Windows, o comportamento de atualização do Atalaia Acessos, código nosso
  (`JMoratelli/acessos`, `internal/atualizador`):
  - varre a **lista** de releases, e não a marcada como "latest", e fica com a mais nova que tenha pacote para a
    plataforma;
  - baixa e confere o sha256 (pelo `SHA256SUMS.txt` da release);
  - instala por cima e reabre o app.
  No Linux, o mesmo caminho com a AppImage: baixar, conferir e trocar o arquivo. A "loja" do Linux é a release do
  GitHub (decisão de 26/11, em vez do Flathub): o app se atualiza sozinho de lá, e a AppImage leva a informação de
  atualização do GitHub (`gh-releases-zsync`) para o Gear Lever e o AppImageLauncher acharem a versão nova. No
  Discover e na Central do GNOME só entraria como Flatpak.
- Base SIP: **rsipstack** (MIT), sem as features de TLS e WebSocket, que o PBX não usa. G.711, RTP, jitter, SDP e
  presença ficam no `nucleo`, nossos e testados.

## Decisões (27/11/2026)

- **AppImageHub por último**, quando o resto estiver pronto. É o catálogo das lojas de AppImage (AppImagePool e outras;
  o Discover e a Central do GNOME não mostram AppImage): um PR em `AppImage/appimage.github.io` com o arquivo
  `data/Hexagon_Call` e a linha `https://github.com/JMoratelli/HexagonCall/`. O teste deles roda a AppImage da release
  mais nova no Ubuntu LTS mais antigo com suporte (a nossa já é feita no 22.04), sem rede, e exige a **interface em
  inglês** por padrão: antes do PR, traduzir a tela (português quando o `LANG` for `pt_*`). Depois de aceito, as
  releases novas entram sozinhas.
- **Atendida em outro ramal**: o grupo de ramais ou a fila que tocou aqui e outro atendeu não é perdida. O Asterisk
  derruba as outras pernas com um CANCEL que leva `Reason: SIP;cause=200;text="Call completed elsewhere"` (ou
  `Q.850;cause=26`); o rsipstack responde o CANCEL sozinho, então o motor lê o `Reason` antes, num `MessageInspector`
  (`motor/src/ua.rs`). No histórico, em âmbar (pedido de 27/11), fora das "Perdidas".
- **Gravação das ligações** (Ajustes → Áudio): Opus num `.opus` (Ogg), as duas vozes misturadas, mono a 8 kHz e
  12 kbit/s (uns 5 MB por hora). O codificador é o `opus-rs` (o libopus 1.6 portado para Rust, BSD-3): sem C para
  compilar no Windows nem na AppImage. Grava do atendimento ao fim, quando a opção está ligada. Retenção de 7, 30 ou
  90 dias, 1 ano ou sempre (90 de padrão), aplicada ao abrir e a cada 6 horas; escolher um prazo que apagaria alguma
  gravação agora pede confirmação. O "Ouvir" no histórico toca dentro do app.
- **Só a interface do app**: o menu do navegador (Inspecionar, Recarregar) e os atalhos dele (F5, Ctrl+R, Ctrl+P,
  Ctrl+F, o inspetor) desligados pela tela, nos dois sistemas; nos campos de texto o menu de copiar e colar fica (no
  Linux; no Windows não, ver abaixo). O WebView2 tem uma opção própria para os atalhos, mas o Tauri não a expõe, e
  chamá-la direto pediria `unsafe`.
- **No Windows, sem o botão direito também nos campos** (pedido dele em 27/11): o menu do WebView2 nos campos de uma
  linha trazia o "Importar Senhas" do Edge, que abria uma janela solta do Edge com erro
  (`edge://settings/autofill/passwords`, ERR_INVALID_URL). Não sai com `autocomplete="off"`, com
  `generalAutofillEnabled: false` nem desligando as features do Edge; o `ContextMenuRequested` do WebView2, que tiraria
  só o item, pede `unsafe`. Copiar e colar seguem pelo teclado (Ctrl+C, Ctrl+V).
- **O offline do próprio ramal faz registrar de novo** (visto num PC com Windows e a 1.0.0, em 27/11): o chan_sip guarda
  um contato por ramal, e outro aparelho do mesmo ramal que sai manda Expires 0, que apaga o registro do ramal inteiro.
  O PBX passava a dar o ramal como offline (480 "Temporarily Unavailable" para quem liga, ligações de saída
  funcionando) com o app verde, que só renovaria aos 450 s; fechar e abrir resolvia. Agora o motor assina a presença
  do próprio ramal depois do primeiro registro (`Ua::assina_propria`, fora da tela) e, quando o PBX a dá como offline
  com a conta registrada, registra de novo na hora (no máximo uma vez a cada 30 s; a renovação a 75% do prazo
  segue). O laço do registro passou a ser nosso: o `keep_alive` do rsipstack não acorda antes da hora. PBX sem hint
  para o ramal recusa o SUBSCRIBE, e fica só a renovação. Na bancada, contra o PBX (27/11, na VM com Windows): a A
  registrada; a B entra no mesmo ramal e sai com Expires 0; o PBX manda o offline e a A registra de novo no mesmo
  segundo; a C liga para o ramal e a A atende, com áudio nos dois sentidos e nenhum pacote perdido. No fim, a A sai
  com um desregistro só. No motor, `o_pbx_da_o_ramal_como_offline_e_a_conta_registra_de_novo`.

### Mais decisões de 27/11

- **Toques fortes** (pedido dele em 27/11, para o callcenter): Recepção (o trinado do telefone de mesa, em duas
  rajadas), Alerta (três bipes por segundo) e Insistente (duas notas alternando, quase sem pausa). Cheios a nota
  inteira e com o timbre áspero de uma onda quadrada (até o 5º harmônico), em vez de subir e sumir como os discretos:
  cada um tem mais que o dobro da força do mais forte dos discretos (`som/src/toque.rs`, teste). Na tela, num grupo à
  parte, "Toques fortes, para sala com barulho".
- **`ocultaConfig`** (pedido dele em 27/11, para instalar em massa): só pelo `preferencias.toml`, `0` de padrão (vale
  também `true`/`false`). Com `1`, somem Contas, Toques e sons e Janela, e Áudio fica só com o primeiro bloco
  (microfone, testar, alto-falante, pausar música). Sem conta, a tela inicial diz "Nenhum ramal neste computador" em
  vez do cadastro. O Rust também recusa pela tela: `salva_conta`, `remove_conta` e ligar ou desligar o abrir com o
  sistema dão erro, e `salva_preferencias` só aceita o que a tela mostra. A senha vem do `senhas.toml`, que o app já
  lia quando o chaveiro não tem a senha. Com `ocultaConfig`, `abrirComOSistema = true/false` no arquivo manda no abrir
  com o sistema a cada abertura. Ao abrir, o app acrescenta no fim do arquivo as chaves que faltam, no padrão, para
  quem administra ver o que existe; um arquivo que não é TOML ou tem seção não se toca.
  Da revisão adversarial (27/11), corrigido antes do commit: completar o arquivo com o `marca` de antes acrescentava o
  `flavor` (chave repetida: tudo voltava ao padrão, destravado) e um `[[seção]]` passava pela guarda; agora o texto
  novo só se grava se valer o mesmo que o velho. Um arquivo que existe e não abre (erro de digitação, UTF-16 do
  `Out-File`) destravava a tela e era regravado com o padrão no primeiro clique: agora o UTF-16 se lê, e o que não
  abre deixa a tela travada, mostra o erro em Áudio e não se grava por cima. Só `0`/`false` destravam (um valor que
  não vale trava). As outras opções de ligar e desligar aceitam `0`/`1` (o `gravar = 1` caía no padrão calado). Com a
  trava, a conta parada se reconecta pelo próprio indicador (a tela Contas some). O completar roda depois da trava de
  instância única. Fica como está: mudar uma opção pela tela regrava o arquivo sem os comentários; com a trava, apagar
  gravações pelo histórico continua liberado (não foi pedido travar).
- **A AppImage caía ao procurar atualização** (achado por ele em 27/11, com a 1.1.0 publicada): o atualizador do
  Linux falava com o GitHub pelo libsoup do WebKitGTK, e o libsoup 3.0 que vai na AppImage (o do Ubuntu 22.04) abortava
  no HTTP/2 (`io_read: runtime check failed`, `nghttp2_rcbuf_decref: rcbuf->ref > 0`, SIGABRT e SIGSEGV). Como a
  checagem roda 30 s depois de abrir, o app caía a cada abertura assim que havia versão nova. Os testes de ponta a
  ponta usavam um servidor local em HTTP/1.1, e o caminho do HTTP/2 nunca rodou. Esse libsoup não tem como forçar o
  HTTP/1.1 (o `set_force_http1` é do 3.4). Correção (1.1.1): o atualizador do Linux passou para o `ureq` (Rust puro,
  só HTTP/1.1, rustls com os certificados da Mozilla, gzip, proxy pelo `HTTPS_PROXY`), conferido contra o GitHub de
  verdade (lista, `SHA256SUMS`, a AppImage de 97 MB em 6 s, sha256 certo). Quem tem a 1.0.0 ou a 1.1.0 no Linux
  precisa trocar a AppImage à mão uma vez: a velha cai antes de se atualizar. O Windows usa o `Windows.Web.Http`;
  a atualização contra o GitHub de verdade foi conferida por ele numa máquina, à mão (28/11).
- **Release 1.1.0** (pedido dele em 27/11, menor e não 1.0.1 porque traz função nova): os toques fortes, o
  `ocultaConfig`, o status com não perturbe e a correção do registro que o offline do próprio ramal derrubava.
- **A primeira conta com `ocultaConfig`** (pedido dele em 27/11, para o LinuxMachines instalar o M Calls): sem conta
  nenhuma, o app abre no cadastro mesmo com a trava, e o Rust aceita a primeira conta nova (`salva_conta` sem
  `idAntigo` e com o `contas.toml` vazio); depois dela, Contas some e a tela vai para o teclado. Assim o ramal e a
  senha (no chaveiro) entram no primeiro uso, como parte da instalação, e o resto vem do arquivo.
- **Status e não perturbe** (pedido dele em 27/11): o indicador da conta, no alto, vira o botão do status. Abre
  "Disponível" e "Não perturbe", a conexão de cada conta (com o Reconectar quando ela parou) e o atalho para Contas
  (fora do `ocultaConfig`). No não perturbe, a ligação que chega é recusada como ocupado (486, o mesmo de quando já há
  ligação): no grupo de ramais o PBX segue tocando nos outros, na fila passa para o próximo. Ela entra no histórico
  como "Não perturbe" e conta em Perdidas, para retornar depois. O indicador fica vermelho, "1001 · não perturbe", e o
  ponto ganha uma barrinha (que fica mesmo quando um problema da conta tem a vez no texto). Fica gravado
  (`naoPerturbe`), muda só pelo botão (comando `nao_perturbe`, também com `ocultaConfig`, porque é de uso), e
  `permitirNaoPerturbe = 0`, só pelo arquivo, tira a opção dos setores que não a teriam (o `naoPerturbe` gravado deixa
  de valer). Os outros ramais não veem o não perturbe na presença: o chan_sip mostra o estado do aparelho, e o app
  não publica presença.
- **Release 1.0.0** (pedido dele em 27/11): sai com o que está pronto e validado no Linux e no Windows, antes da
  transferência com consulta, da outra ligação no meio de uma e do inglês, que entram nas próximas versões. O
  AppImageHub continua esperando o inglês.
- Na busca do teclado, **um clique no achado já liga**.
- **Estado da conexão claro**: a sonda do PBX (OPTIONS a cada 30 s e, depois de uma sem resposta, de novo em 5 s;
  `motor::Sonda`) diz se o PBX está lá e em quanto tempo responde. Na barra, a conta fica verde só com o nome
  (passando o mouse, "o PBX respondeu em 12 ms, há 8 s"); sem resposta, âmbar com "· sem resposta" ou
  "· reconectando" e "sem resposta desde HH:MM; tenta de novo sozinho a cada 30 s"; vermelho só quando o PBX recusa
  (senha errada). O vigia da rede sobe a conta de novo quando o PBX some com ela registrada (fora de ligação; com
  ligação, depois). O registro que fica sem resposta (o 408 que o rsipstack dá) conta como falta de rede: tenta de
  novo a cada 30 s. Antes, ele ficava em "Falhou" até alguém clicar em Reconectar.
- **Windows por último**: tudo se faz e se valida primeiro no Linux; o Windows vem quando o app do Linux estiver
  pronto (ver "Backlog do Windows").
- **Cancelamento de eco** (pesquisa de 27/11, com bancada sintética): o AEC3 do WebRTC portado para Rust puro
  (`sonora` 0.3.0, BSD-3, sem C), no microfone, com a referência do que o alto-falante tocou de verdade (o callback
  da placa). Na bancada tirou uns 33 dB de eco, como o C++ oficial; com headset fica transparente. **Ligado por
  padrão**, como a supressão de ruído moderada do mesmo WebRTC no microfone. A **voz mais nítida** (o RNNoise,
  `nnnoiseless`, Rust puro) limpa o que chega do outro lado, como ele sugeriu; também ligada por padrão (pedido
  dele em 27/11, depois de usar: "melhora bem a experiência"). O eco só se tira no envio: só ele tem a referência. Tudo junto custa perto de 1% de um núcleo.
  Achado que pesou no desenho: o microfone e a referência perdem amostras juntos, no mesmo ponto; um corte só de um
  lado (a folga do microfone) faz o eco voltar por segundos. Descartados: o `webrtc-audio-processing` (C++), que não
  compila no MSVC e no Ubuntu 22.04 pede meson novo e baixa o abseil; o Speex, mais fraco; o DeepFilterNet3, +31 MB.
- **Próximas, nesta ordem**: mockup da tela (aviso de mensagem nova, presença dos ramais, excluir do histórico com
  seleção de vários, editar o nome na lista de Ramais, a linha "Arquivos" do Sobre); transferência com um botão que
  abre as duas opções, escritas por extenso, "Transferência direta" e "Transferência com consulta" (na com consulta,
  ao desligar, transfere); durante uma ligação, mostrar a outra que chega (hoje é recusada com 486), que usa a mesma
  base de duas ligações ao mesmo tempo da transferência com consulta; e a interface em inglês, escolhida pelo idioma
  do sistema (português em `pt*`).

### O mockup aprovado (27/11), no app

Aprovado por ele ("minimalista, bonitinho") e feito no app no mesmo dia:

- **Excluir do histórico**: a lixeira no cabeçalho de Últimas chamadas entra no modo de seleção (toque nas ligações
  ou "Marcar todas"); "Excluir" pede confirmação, com "Apagar também as gravações delas" marcada. Sai do
  `historico.txt` inteiro (não só das 500 linhas que a tela carrega), pelo começo da ligação, a conta e o ramal.
- **Ramais**: a presença (bolinha no avatar e "Livre", "Em ligação", "Tocando", "Offline"), pela assinatura de
  presença da conta principal aos ramais conhecidos (até 50, os mais recentes; número de fora não), e o **nome dado
  aqui** (o lápis; Enter salva, Esc cancela), em `nomes.toml`, que vale mais que o nome que vem do PBX.
- **Mensagem nova** com a janela escondida ou atrás de outra: a notificação do sistema com quem mandou e o texto;
  "Responder" abre a conversa.
- **Sobre**: os caminhos (Arquivos e Gravações) embaixo, em linha inteira.
- Revisão adversarial da exclusão (27/11), corrigido: a caixa "apagar também as gravações" desmarcada voltava
  marcada num redesenho (uma ligação que acabasse no meio); a ligação era achada só pela hora, a conta e o ramal, e
  pegava duas do mesmo segundo (os dois ligando ao mesmo tempo: a feita, gravada, e a recusada) — agora é a linha
  toda; uma gravação que outra linha ainda usa não se apaga; um `nomes.toml` que não abre não é gravado por cima; e
  regravar um arquivo mantém a permissão e segue o atalho (ele continua atalho).

### Qualidade da voz (27/11), no app

Ajustes → Áudio → Qualidade da voz: "Cancelar o eco", "Reduzir o ruído do microfone" e "Voz mais nítida", as três
ligadas por padrão (pedido de 27/11); valem a partir da próxima ligação. Cada ligação cria a referência (`som::eco::Referencia`): o
alto-falante põe nela o que tocou, o microfone tira o eco com ela (em blocos de 10 ms na taxa da placa, antes de
converter para 8 kHz), e o microfone trocado no meio da ligação pega a mesma quando o velho a solta. Um erro ou
pânico no processador desliga a limpeza naquela ligação, e o som segue. A voz mais nítida só funciona com a saída a
48 kHz (a taxa do RNNoise). Nos testes (`som/src/eco.rs`, sem placa): o eco de uma sala sintética cai mais de 20 dB
depois de 2 s; sem o outro lado, a voz passa (0,3 dB com o eco; cerca de 1 dB com a supressão, depois de ela
aprender o fundo em meio segundo); o ruído constante cai mais de 6 dB.

- [ ] Uma ligação de verdade com caixa de som em vez de headset: o outro lado não deve ouvir o próprio eco.
- [ ] A voz mais nítida numa ligação com ruído do outro lado.

## Decisões (28/11/2026)

Das ideias para a experiência que ele escolheu em 28/11: o indicador de qualidade da ligação (dizendo se o problema
é de quem recebe ou da conexão daqui com o PBX), os efeitos de chamada (mockup primeiro) e as três abaixo. Clicar
num número em qualquer programa e o ChamadoJá na ligação ficam para depois. Saíram: atender pelo botão do headset
(nenhum headset deles tem o botão) e a pausa na fila (a pausa que eles já usam funciona), os dois em 28/11. Decisão
dele: a próxima versão só sai com tudo pronto.

- **Perdidas repetidas numa linha só** (pedido dele): as perdidas seguidas do mesmo número, do mesmo tipo (Perdida,
  Recusada, Não perturbe), da mesma conta e do mesmo dia, sem outra ligação desse número no meio, viram uma linha
  com o selo de quantas foram ("desde 09:12" diz a primeira). Selecionar para excluir marca todas as dela, e a
  confirmação conta as ligações, não as linhas. Revisão adversarial (28/11), corrigido: uma perdida nova do mesmo
  número entrava escondida num grupo já marcado (a linha aparecia desmarcada e o Excluir apagava as de dentro);
  agora marcadas e desmarcadas não se juntam. A seleção fica só no que está na tela (passou das 200 linhas, sai da
  seleção), e o "Marcar todas"/"Desmarcar" conta por chave; ligação do número por outra conta no meio quebra o
  grupo; o dia do grupo tem o ano.
- **Fila sem "Offline"**: o chan_sip manda para uma fila exatamente o mesmo NOTIFY de um aparelho desligado
  (closed, "Not online"; conferido em 28/11 no PBX de verdade, assinando a presença de uma fila e a de um ramal livre). Só ligando se vê a diferença:
  o número que toca (180/183) com a presença Offline é fila, grupo ou siga-me, vai para o `sem-presenca.txt` e
  deixa de mostrar Offline. Só o 180: o correio de voz de um aparelho desligado atende direto, e o recado de
  "indisponível" pode vir como 183 (áudio antes de atender). A fila em
  que o próprio ramal está responde 480 para ele e nunca toca: essa só escrevendo no arquivo. O 480 passou de "O
  ramal está offline" para "Indisponível agora (480)", que vale para os dois casos.
- **Perdidas à vista**: a perdida (também a recusada pelo não perturbe e a que chegou com outra ligação em
  andamento, que antes ficava como "Recusada" e agora é "Em outra ligação") põe o ponto vermelho no ícone da
  bandeja (a dica diz quantas), o número no Chamadas do menu e, no Linux, o contador do Unity no atalho do menu (o
  KDE mostra no gerenciador de tarefas; a conexão do D-Bus fica aberta, senão ele apaga o número); no Windows, o
  ícone sobreposto na barra de tarefas, reaplicado quando a janela volta da bandeja. Fora do não perturbe, também vai
  para o aviso do sistema, com "Ligar de volta" (liga pela tela, como o botão dela): um aviso por número, que conta
  as repetidas no lugar de empilhar, com o nome dado em Ramais. A recusada por quem usa não conta. Zera quando
  alguém mexe na tela em Chamadas (clique, tecla, roda, o mouse andando); o foco sozinho não, porque o próprio
  toque traz a janela para a frente sem ninguém na mesa (achado da revisão adversarial: com o foco valendo, as
  perdidas sumiam a cada ligação que chegava). Contar, zerar e reaplicar vão um de cada vez (uma trava que a thread
  principal nunca pega), e os avisos do Linux fecham e abrem sob a mesma trava. Conferido num KWin virtual com um
  PBX falso (duas perdidas com a tela em Conversas: 1, 2, e zera ao clicar em Chamadas); a bandeja, o contador do
  KDE e o aviso de verdade ainda não foram vistos na sessão dele.
- **Efeitos de chamada** (pedido dele: "estilo hive nosso, algo bem moderno"; mockup aprovado em 28/11, "lindão"):
  o avatar num favo; chegando, três favos saem dele em ondas, a colmeia do fundo acende em anéis a partir dele e o
  Atender brilha; ligando, três favinhos acendem em sequência e, tocando, as ondas saem na cor da marca; atendeu, o
  favo encaixa com um estalo e a colmeia pisca; em ligação, o favo respira com a voz do outro lado e a sua aparece
  numa barrinha no Mudo; no fim, o favo encolhe e a duração fica 2 s antes de o teclado voltar; caiu, o favo se
  parte nos seis lados e fica com "Ligar de novo" até fechar (Esc fecha, digitar volta ao teclado); a perdida sai
  para o lado do histórico, onde a linha nova entra acesa. Em outra aba, a faixa desce com uma luz correndo
  enquanto toca. As três dúvidas do mockup ficaram como nele (o caiu até fechar, a colmeia só na que chega, a
  barrinha do microfone fica). A voz vem do motor: o pico de cada lado por quadro (`fetch_max`, de 20 em 20 ms),
  lido de 80 em 80 ms só com a janela visível. Por ora o "caiu" é a atendida que acabou em falha; o indicador de
  qualidade (rede e PBX) vai dar o motivo de verdade. Conferido no KWin virtual com o PBX falso (chegando, perdida);
  atendida, fim e caiu só no mockup.

- **Qualidade da ligação** (pedido dele): de 2 em 2 s, durante a ligação atendida, o motor diz o que chegou do outro
  lado (esperados e recebidos pela sequência do RTP, com a volta do u16, e a variação entre chegadas; um contador
  por pacote) e uma sonda (um OPTIONS ao PBX) mede a resposta dele. A avaliação (`nucleo::qualidade`) olha os
  últimos 10 s e dá uma nota (MOS) pelo E-model simplificado do G.711 (Cole e Rosenbluth, as constantes do
  MicroSIP): o atraso de ida é metade da sonda, mais o dobro da variação, mais 30 ms; a janela sem nada chegando
  conta como toda perdida, e a sonda sem resposta, como 1,5 s. Níveis do GOnnect: 4 ou mais é boa, de 3,5 a 4 é
  fraca, abaixo é ruim (na prática, fraca a partir de uns 4% de perda espalhada e ruim a partir de uns 9%, ou com
  a sonda sem resposta). Na espera, de qualquer lado, não mede. Na tela: três barras no lugar do ícone de sinal,
  com a nota, a perda, a variação e o tempo do PBX na dica; o "caiu" diz se a qualidade estava ruim.
  Na bancada (`bancada liga --qualidade`), no PBX de verdade e pela rede com fio (28/11): a sonda volta em 28 a 50
  ms, a variação fica em 4 a 12 ms e não falta pacote (o *43, o teste de eco de outros PBX, ali é "número não é
  válido"); numa ligação de 90 s para um celular no Wi-Fi e pela VPN, com música tocando, nota 4,4 em todas as
  janelas e a música sem buraco. O teste numa rede ruim de verdade fica para depois: a 1.3.0 saiu sem ele.
  **Até a 1.3.0 o aviso dizia de quem era o problema** (a conexão daqui, pela sonda, ou o outro lado, pela perda do
  que chega). Saiu em 28/11, decisão dele ("vamos fazer igual fazem, sem ver de quem é a culpa"), depois da
  pesquisa no código dos softphones livres: nenhum diz de quem é (o GOnnect e o MicroSIP calculam o MOS com o RTCP,
  num ícone de três níveis; o GOnnect separa transmissão e recepção num popup; o Linphone dá uma nota de 0 a 5; o
  Blink mostra gráficos), e perda no que chega com a sonda boa não prova que é do outro lado (pode ser a descida
  do PBX para cá; 5 sondas em 10 s quase não enxergam 5% de perda).

- **Onde o toque sai** (pedido dele, 28/11: "escolho aonde sai: alto-falante 1, 2 e todos, com o volume máximo"): o
  interruptor "Tocar em todos" virou o seletor "Onde o toque sai" em Toques e sons: o mesmo da voz (o padrão), cada
  alto-falante de verdade, ou todos. No arquivo, `toqueEmTodos` continua valendo (o script do Windows grava ele) e
  `altoFalanteToque` guarda o escolhido; um que foi desconectado toca no padrão do sistema (`som::escolhe`), e a tela
  diz "Um que não está conectado". "Volume máximo enquanto toca" vale para qualquer escolha.

- **Favoritos em Ramais** (pedido dele, 28/11): a estrela em cada linha fixa o número no topo, sob "Favoritos", na
  ordem do `favoritos.txt` (um por linha; dá para deixar pronto na instalação, e a estrela não mexe no que foi
  escrito à mão); os outros ficam sob "Recentes". A presença dos favoritos é assinada antes da dos recentes (o limite
  é de 50 por conta) e na hora em que se fixa. Conferido na tela com o PBX falso.

- **Automações** (pedido dele, 28/11: "uma abinha automações com ícone de robozinho"): a seção nova em Ajustes, por
  ora com o atender sozinho: Nunca (o padrão: abre o microfone sem ninguém tocar no app), Quando o PBX pedir, ou
  Sempre, depois de 0, 3, 5 ou 10 s. O pedido do PBX (`nucleo::ligacao::pede_para_atender`) é o do MicroSIP
  (`X-AUTOANSWER: true`, `Call-Info` com `answer-after=N` ou "auto answer") mais o `Alert-Info` de outros telefones
  (`alert-autoanswer`, "auto answer", `intercom`); o tempo pedido pelo PBX vale mais que o das preferências. Só
  atende se ainda estiver tocando (quem usa pode ter atendido ou recusado antes); com outra ligação ou no não
  perturbe, a que chega é recusada antes, como já era. A tela avisa "Atendida sozinha". Com `ocultaConfig`, a seção
  some e quem administra decide no arquivo. Conferido no KWin virtual com o PBX falso: com `Call-Info: answer-after=1`
  o 200 saiu em 1,0 s; sem o cabeçalho, ficou tocando.

- **Duas ligações e transferência com consulta** (pedido dele, 28/11): com uma ligação atendida, a que chega toca
  discreta (a chamada em espera: dois bipes baixos da tela, sem o toque cheio nem o atender sozinho) num cartão no
  topo do painel, com Recusar e Atender; atender põe a atual em espera. No Transferir, "Falar antes" põe a atual em
  espera e liga para o ramal digitado (a consulta). Com as duas, o cartão de cima mostra a outra (em espera, com o
  tempo) com Alternar e Transferir: Transferir manda, na que está em espera, o REFER com o `Replaces` do diálogo da
  consulta (RFC 5589 e 3891; `nucleo::ligacao::refer_to_com_consulta`: o to-tag é a tag do PBX, o from-tag a
  nossa), e com o NOTIFY 200 as duas pernas daqui saem como "transferida" (a consulta sai junto se o PBX não
  derrubar). Desligar a consulta deixa a outra em espera na tela (o Espera tira). Três ligações, não: a terceira é
  recusada como "Em outra ligação", e com a outra ainda tocando também. O telefone avisa a tela de toda espera
  (`segurada`), venha do botão, do ligar ou do atender. A música só volta quando não sobra ligação atendida, e a
  chamada em espera que sobra sozinha passa a tocar o toque de verdade. Conferido no KWin virtual com um PBX falso
  que atende, segura, aceita o REFER e derruba a perna substituída, como o Asterisk: chamada em espera atendida,
  recusada e desistida (perdida), Alternar, Falar antes, desligar a consulta, Espera de volta, e a transferência
  (o REFER saiu na que estava em espera, com `Replaces=<call-id>%40…%3Bto-tag%3D<a do PBX>%3Bfrom-tag%3D<a
  nossa>`; as duas no histórico como "Transferida"). **No PBX de verdade** (28/11, pela bancada como o ramal de
  teste, sem registrar: `bancada consulta A C`, a terceira ponta foi o *43, que atende com o "número não é válido"
  por uns 4 s): a segunda ligação sai com a primeira em espera (a espera e a volta, aceitas), e a transferência com
  consulta deu certo de primeira: REFER com `Replaces=<call-id>%40…%3Bto-tag%3D<a do Asterisk>%3Bfrom-tag%3D<a
  nossa>`, 202, e no mesmo milissegundo o NOTIFY com `SIP/2.0 200 OK`; o Asterisk derrubou a perna substituída
  (BYE) e o app, a outra; no celular, depois do tom, ele ouviu só o recado do *43 até cair (confirmado por ele). **A
  chamada em espera não acontece com este PBX como está**: com o ramal em ligação, o
  PBX responde 486 para quem liga para ele, sem entregar (o `call-limit` do ramal, provavelmente 1; o histórico dele
  não tem nenhuma "Em outra ligação"). Para funcionar, a Fasterisk teria de liberar duas ligações por ramal; o app
  já está pronto.

- **Conferência a três** (pedido dele, 28/11: "pode ser, é bom ter"): com duas ligações atendidas, "Conferência" no
  cartão de cima tira a outra da espera e as junta aqui mesmo, sem sala no PBX (`motor::conferencia`): a perna do ar
  lê o microfone e toca no alto-falante; a mesa passa uma cópia do microfone para a outra perna e o que chega de
  cada uma para a outra (filas de até 100 ms; os dois laços de áudio andam no mesmo passo de 20 ms), e o
  alto-falante toca as duas vozes somadas. O microfone e o alto-falante abrem de novo (com o cancelamento de eco
  ligando os dois), e o motor ganhou `troca_destino`. O Mudo na conferência cala só o microfone, na mesa (o mudo de
  cada ligação calaria também a voz da outra). Espera, Alternar e trocar o microfone, não, durante ela. No cartão:
  "Desligar <nome>" tira só aquele, e "Sair e deixar os dois" é a transferência com consulta (os dois seguem e você
  sai); o Desligar de baixo encerra as duas. Quando uma perna sai, a que sobra volta ao microfone e ao alto-falante
  de sempre, com o mudo que estava. Conferido no KWin virtual com o PBX falso mandando um tom por ramal (400 Hz o
  1003, 600 Hz o outro) e medindo o que o app manda para cada um: antes, silêncio nos dois (um em espera, e o app
  sem microfone); na conferência, o 400 Hz chegou ao outro a -14,8 dB e o 600 Hz ao 1003 (rms 4234, o do tom); ao
  tirar o 1003, o outro voltou ao silêncio do microfone. No PBX de verdade (28/11, `bancada consulta 6402 *43
  --conferencia 2`): a espera, a volta e as duas pernas trocando áudio por 2 s (a do *43 mandou 154 pacotes e
  recebeu 152); no celular ele ouviu o tom da bancada e o recado do *43 juntos (confirmado por ele).

- **Inglês e a loja de AppImage** (pedido dele, 28/11: "faz todos os passos, mas deve pegar o idioma da máquina"):
  - O idioma é o do sistema (`janela/src/idioma.rs`): no Linux, `LC_ALL`, `LC_MESSAGES`, `LANGUAGE` (só fora do
    locale C) e `LANG`, na ordem do gettext; no Windows, o `LocaleName` do usuário no registro. `pt*` é português,
    o resto inglês; `idioma = "pt"` ou `"en"` no `preferencias.toml` fixa um dos dois (só pelo arquivo).
  - A tela continua escrita em português e, em português, não muda nada. Em inglês, a `ui/idioma.js` traduz quando a
    tela é desenhada (um MutationObserver): o texto inteiro pelo dicionário, as frases montadas (com nome, número,
    tempo) por padrões, e as partes separadas por " · " uma a uma, nos textos e nos atributos lidos (title,
    aria-label, placeholder). O que a pessoa escreveu (as mensagens, os caminhos, os erros em `<pre>`) e o que tem
    `translate="no"` fica como está. A escolha foi não espalhar `t()` pelos ~600 textos do `app.js`: o risco de
    quebrar a tela em português, a que eles usam, ficava todo do lado de quem usa. O preço: texto novo na tela precisa
    entrar no dicionário, e a varredura (`ferramentas/telas/varre.sh`, que passa por umas 30 cenas em inglês) acha o
    que faltar; em 28/11, nenhum. As datas em inglês saem como "Nov 27".
  - Fora da tela, o Rust traduz os avisos do sistema (ligação chegando, perdida, os botões; também o toast do
    Windows), a dica da bandeja e o menu dela (`idioma::tr`). Os erros que vão para a tela passam pelo dicionário.
  - A loja: o AppImageHub (catálogo das lojas de AppImage). As regras de 28/11 (lidas no repositório deles): a
    AppImage da release mais nova roda no Ubuntu 22.04 sem rede, a janela tem de aparecer em até 20 s, em inglês com o
    locale C; o `.desktop` passa no `desktop-file-validate` e o ícone tem de estar lá; a ficha AppStream é opcional,
    mas se existe tem de validar. A AppImage agora leva o atalho em inglês com o português (`Comment[pt]`, categorias
    Rede e Telefonia, palavras-chave; `pacote/atalho.desktop`, pelo `desktopTemplate`) e a ficha
    `usr/share/metainfo/org.jj.HexagonCall.metainfo.xml` (`pacote/`, valida no `appstreamcli`), com descrição em
    inglês e português e os prints de `docs/telas/en`. O atalho que o próprio app põe no menu ficou igual.
  - Os prints (`docs/telas/pt` e `en`, 780x600 em dobro) e a logo do README saem de `ferramentas/telas/tira.sh`: a
    tela de verdade no Chrome sem janela, com um Tauri de mentira e dados de exemplo genéricos. O README ganhou o
    cabeçalho no molde do ChamadoJá (logo clara e escura, selos, stack, links, os prints) e um resumo em inglês.
  - Empacotar a AppImage nesta máquina não funciona (o linuxdeploy pega a libgio do Insync em `/usr/lib/insync`):
    conferir pelo workflow Pacote à mão.
  - Conferido antes de lançar (28/11): a AppImage do workflow Pacote à mão leva o atalho e a ficha, os dois validam, e
    aberta com o locale C, sem rede (`unshare -rn`) e sem configuração, num KWin virtual, abre em inglês no cadastro
    da primeira conta. **Versão 1.4.0 publicada** (28/11) e o PR no AppImageHub aberto:
    https://github.com/AppImage/appimage.github.io/pull/12802 (`data/Hexagon_Call`, do fork JMoratelli). O teste do
    robô passou de primeira (a janela, glibc 2.35); ficou só o aviso de nome do README, que lia "Instalar" (o
    cabeçalho é imagem): o resumo em inglês ganhou o título "Hexagon Call in English", que o `check-names-agree.sh`
    deles lê. Falta a aprovação de quem cuida do catálogo; depois, as releases novas entram sozinhas.

## Decisões (04/12/2026)

- **O log da 1.4.0 no uso dele** (de 01 a 04/12, no journal do usuário: a AppImage aberta pelo atalho manda o log
  para lá): nenhum aviso nem erro do app. O toque de entrada tocou em toda ligação que chegou sem outra no ar. Visto:
  - **Chamada em espera acontece no PBX**: em 01/12, com uma ligação atendida, chegou outra de um grupo de ramais
    (acabou "atendida em outro ramal"). O 486 de 28/11 foi numa ligação direta; a do grupo chegou, e o app a
    mostrou como chamada em espera.
  - O "Não te ouço" disparou em ligações de 01 a 03/12 (o microfone do headset mandando silêncio absoluto): o
    `microfone aberto` de outra entrada no meio da ligação é a escuta das outras entradas por 1,5 s, não troca de microfone.
  - O toque às vezes sai em 2 saídas e não em 3 (tocar em todos): uma delas some (a do monitor dormindo, pelo jeito).
  - O log não dizia se a ligação de saída recebeu 180 ou 183: agora diz (`tocando do outro lado`, com o código).
- **Tons da ligação pelo telefone** (pedido dele, 04/12: "sem tom de desligar; às vezes o tom de ligação, quando tá
  ocupado, quando desliga, não aparece; fazer a versão moderna e a clássica"): chamando, ocupado, fim e chamada em
  espera saem do `som::tom`, no alto-falante da voz, como o toque de entrada, e não mais do WebAudio da tela (que ia
  para a saída padrão do sistema e, na AppImage, dependia do GStreamer dela; nunca foi conferido ali). O telefone
  decide: chamando no 180/183 até atenderem; ocupado na ligação de saída que não completou (486, 603, 480, 404, 408,
  falha); o do fim quando acaba uma atendida e quando se desiste de chamar; nada na que chegou e não foi atendida
  aqui, nem na que estava na espera com outra no ar; e os bipes da chamada em espera. Cada um nos dois estilos:
  clássicos em 425 Hz (chamando 1 s e 4 s, ocupado 250 ms e 250 ms por 3 s, fim em três bipes); modernos em notas
  suaves (o chamando e o fim de antes, e o ocupado em cinco batidas numa terça menor). Mais altos que os da tela
  (pico de 0,12 a 0,16, uns −17 dBFS; os da tela iam a 0,03–0,06). As teclas e a mensagem ficam na tela. Em Ajustes →
  Toques e sons, "Sons da ligação" com o estilo e "Ouvir" chamando, ocupado e fim. Conferido: testes do `som::tom` e
  da regra do fim, e o `Tocador::tom` gravado numa saída virtual (ocupado clássico com 6 × 250 ms a 425 Hz, fim
  moderno, chamando clássico com 1 s; nada depois do fim do que toca uma vez). Falta ouvir numa ligação de verdade.
- **O minimizar sem hover** (visto por ele): o `.iconbtn.ghost` apagava o fundo do hover. Agora acende como os outros
  (o fechar continua vermelho), medido no Chrome sem janela nos dois temas.
- **Agenda** (pedido dele, 04/12: "a agenda exibir os grupos ali, com uma pesquisa geral, filtro por filial"; "o app
  que puxar a agenda fica somente leitura"; "não ir com a URL gravada, é público"): `janela/src/agenda.rs`. A fonte da
  empresa é a API do portal de ramais (o endereço só no `preferencias.toml` de quem instala, nunca no repositório),
  em grupos (as filiais) com nome e ramal. Não há padrão aberto que o portal sirva (os softphones usam CardDAV, LDAP
  ou o XML de agenda dos aparelhos IP); o app lê JSON, em grupos ou plano, com alguns nomes de campo alternativos
  (README, "Agenda"). Lê ao abrir, a cada hora e no "Atualizar", pela mesma rede do atualizador, e guarda a última
  lista no cache (`agenda.json`, com o endereço dela: a de outro endereço não vale). Falhou: fica a de antes, com o
  erro na tela. Em Ramais: favoritos, os 6 recentes e os grupos; o filtro abre no grupo que tem o ramal da conta; a
  busca (como a do portal: cada palavra começa uma palavra do nome) procura em todos os grupos. O nome da agenda vale
  em quem liga (na notificação também), no histórico e no discador; o dado em Ramais vale por cima. Ajustes → Agenda
  tem o endereço (tirar pede confirmação) e a situação; com `ocultaConfig` a seção some e o Rust recusa. Conferido:
  testes do leitor e do cache, o binário num KWin virtual buscando o portal de verdade (423 ramais em 8 grupos, cache
  gravado), e a tela no Chrome com esses 423 (13 ms para desenhar todos, 5 ms por tecla na busca). O Xwayland do KWin
  6.8.3 virtual não aceitou cliente X11 nesta máquina (o `xdotool` e o app com `GDK_BACKEND=x11` ficam parados); em
  Wayland nativo abre, mas sem clique de fora.
- **Flavor pela tela** (pedido dele, 04/12, "quando for permitido"): em Aparência, o Visual vira um seletor (Hexagon
  Call ou M Calls) sem `ocultaConfig` e sem `permitirFlavor = 0` (chave nova, só pelo arquivo); fora disso, só mostra.
  O comando `muda_flavor` confere a permissão no Rust, grava e troca o título, o ícone da janela, o menu, o ícone e a
  dica da bandeja (com o ponto das perdidas) e, no Linux, o atalho do menu. As notificações (e o AUMID do Windows)
  pegam o novo ao abrir de novo: a tela avisa.
- **Revisão adversarial de 04/12** (agenda, flavor, tons), corrigido:
  - **Leitor da agenda**: o item com `ramal` e `telefone` juntos (ou um valor estranho) derrubava a lista inteira; agora
    é lido campo a campo e só aquele item sai. "1001/1002" virava 10011002 (fica o primeiro). O número aceita só
    algarismos e um `+` na frente: um `*72` (o desvio do PBX) com cara de ramal numa lista alterada no caminho (ela vem
    por http) não entra.
  - **Chaves `permitir...`**: `permitirFlavor = "0"` ou `2` caía no padrão e liberava; agora só `1`/`true` permitem
    (`permitirNaoPerturbe` também).
  - **Gravação das preferências**: ler, mudar e gravar o `preferencias.toml` vai um de cada vez
    (`Guarda::muda_preferencias`): a tela, o flavor, a agenda, o não perturbe e o microfone desfaziam um ao outro.
  - **Rede**: prazo de 90 s e limite de 8 MB na leitura da agenda (no Windows a pilha do sistema não tem prazo).
    `agenda = ""` no arquivo é sem agenda, e um endereço errado no arquivo mostra o erro.
  - **Tons**: atender para qualquer tom (o ocupado da anterior tocava por cima); o fim de uma ligação não toma o lugar
    do chamando ou da espera de outra.
  - Enter com a busca vazia em Ramais não liga mais para o primeiro da agenda.
  - Ficou como estava: o nome (do From ou da agenda) vai sem escapar no corpo do aviso de perdida do Linux (o Plasma
    lê marcação); e uma agenda enorme sem o meu ramal desenha tudo em "Todos" (com 423, 13 ms).
- **1.5.0 publicada em 04/12** (tons, agenda, flavor pela tela). A URL da agenda da empresa está só no modelo privado
  do LinuxMachines; o instalador do Windows é público e fica sem ela (decisão dele).
- **Presença na agenda** (pedido dele, 04/12, para a 1.5.1, depois de perguntar se pesaria): o app assina a presença
  dos ramais da filial que está na tela em Ramais (no "Todos", os primeiros 250), espaçadas de 50 ms, e solta um
  minuto depois que saem da tela (outra filial, outra aba, a janela na bandeja). A decisão é pura e testada
  (`agenda::Presencas`); quem assina e solta é o vigia do telefone, um passo por vez, na conta principal registrada,
  e tudo recomeça quando a conta sobe de novo. A assinatura dos favoritos e recentes reaproveita a da agenda (e a
  agenda não solta o que eles usam); o próprio ramal fica de fora (o motor já assina). Ramal que o PBX recusa (404,
  sem hint) não se pede de novo. Na tela, os avisos de presença redesenham a lista juntos (uma rajada de 190 virou um
  redesenho). Conferido na bancada contra o PBX com a maior filial inteira (196 ramais): 182 aceitas e 14 recusadas (404) em
  31,7 s com 100 ms entre elas; no minuto seguinte, só 8 mudanças além dos estados iniciais; soltar uma a uma
  (`cancela_presenca`, usado pela primeira vez): 182 soltas, nenhuma falha e nenhum aviso depois. O peso no PBX passa
  a acompanhar a filial que cada um olha, não a empresa inteira vezes as máquinas. Falta ver no app de verdade, com a
  conta registrada.

## Decisões (16/12/2026)

- **O log da 1.5.1 no uso dele** (journal do usuário; o app aberto desde 11/12, mas o journal só guardava o dia 16, das
  07:18 em diante): nenhum aviso nem erro do app. Seis ligações chegaram: quatro de grupo de ramais, atendidas em outro
  ramal (o toque tocou em todas), e duas atendidas com áudio nos dois sentidos, 1 pacote perdido em cada e variação de
  no máximo 7 ms. Visto:
  - Numa das atendidas o outro lado ficou uns 3,5 min sem mandar áudio (6.841 pacotes de uns 17.300, sem buraco na
    sequência, e o jitter esperando): o outro aparelho calado (mudo com supressão, ou espera sem música), não perda.
  - O "Não te ouço" disparou 8 vezes numa ligação de 6 min e 3 numa de 3 min (o `microfone aberto` da placa da
    máquina é a escuta das outras entradas por 1,5 s): o microfone do headset mandando silêncio absoluto, como em 04/12.
  - O toque saiu em 2 saídas e não em 3 uma vez, como em 04/12.
  - O aviso do GStreamer (WebVTT, `fakevideosink`) vem do processo do WebKit quando a tela toca uma gravação: inofensivo.
- **Volume da voz acima de 100%** (pedido dele, 16/12: "tem um pessoal com fone meio baixo, nas configurações de
  áudio, ter tipo um audio booster"): `som::reforco`. Em Ajustes → Áudio, logo abaixo de "Voz da ligação", o "Volume da
  voz" vai de 50% a 300% (`volumeVoz`, padrão 100). Fica no primeiro bloco, o que a tela muda mesmo com `ocultaConfig`:
  quem tem o headset baixo são as máquinas da empresa. Acima de 100%, um limitador de pico (teto em −1 dBFS, soltura
  de 100 ms) segura o que passaria do teto, e nunca deixa a voz mais baixa que a original; o ganho anda até o novo
  valor em ~20 ms, sem estalo. Em 100% a voz sai igual, amostra por amostra. O reforço vem depois da voz mais nítida
  (o RNNoise trabalha no nível que chegou) e antes da fila da placa, que é também a referência do cancelamento de eco
  (o eco vê o que tocou de verdade). Gravação, tons e toque ficam de fora. Mexer no controle vale na hora, inclusive
  na ligação em andamento (o comando `volume_voz` muda o `Volume` compartilhado; grava quando o controle para). As
  referências: o volume por pessoa do Discord (até 200%) e o "amplificar" do Plasma e do GNOME (até 150%); aqui vai a
  300% porque o G.711 costuma chegar baixo e o limitador segura. Conferido: testes do `reforco` (conferidos por
  mutação: sem limitador, sem rampa, sem o piso do original e o atalho de 100% sem esperar a rampa, cada um derruba um
  teste) e das preferências, e o `AltoFalante` tocando um tom de 1 kHz numa saída virtual do PipeWire, gravado do
  monitor: 100% saiu com pico 0,100 (o mesmo que entrou); 300% com 0,300 (RMS 3×); um tom alto em 300% parou em 0,890;
  50% deu a metade. Falta ouvir numa ligação de verdade.
- **Revisão adversarial de 16/12** (o reforço), corrigido:
  - **A rampa parava antes do alvo**: perto dele o passo fica menor que a precisão do f32, e o ganho travava a
    ~1e-4. Inaudível, mas a 88,2 kHz ou mais a volta a 100% nunca chegava ao 1,0 exato, e a voz seguia pelo
    limitador até o fim da ligação. Agora, quando o passo não muda nada, chegou; o teste roda de 8 a 384 kHz.
  - **Arquivo de preferências com erro** (ou lido no meio de uma regravação de quem administra): o `audio()` de uma
    segunda ligação ou da conferência derrubava para 100% a ligação que já estava reforçada. Agora só sincroniza com
    o arquivo que abriu.
  - O limitador tem ataque instantâneo e achata um pouco o topo da onda no que ele segura (THD de ~1,4% num seno de
    100 Hz, ~0,2% a 1 kHz, da ordem do ruído do próprio G.711): o inglês diz "without clipping", não "without
    distortion". O controle anda de 5 em 5 (um `volumeVoz = 175` escrito à mão aparece certo) e o leitor de tela lê o
    "%". O pico que cai no silêncio longo zera antes de virar subnormal.
  - Ficou como está: arrastar o controle e, em menos de 400 ms, atender ou montar a conferência volta o volume ao
    gravado até a tela gravar (logo depois, sozinho).
- **1.6.0 publicada em 16/12** (o volume da voz).
- **O `dependencias` do CI falhava desde 04/12** (1.5.0 e 1.5.1): versões retiradas do registro (`sha2` 0.11.2,
  `pin-project-lite` 0.2.18; em 16/12 também `serde` 1.0.229) e, em 16/12, três avisos do `serde_json` 1.0.154
  (RUSTSEC-2026-0649 e 0650; o de mais peso estoura a pilha com um JSON montado, e a agenda vem por http). Atualizados
  só esses (`serde_json` 1.0.157, `serde` 1.0.230, `sha2` 0.11.3, `pin-project-lite` 0.2.19) na **1.6.1** (16/12, a
  pedido dele).
- **AppImageHub**: o PR AppImage/appimage.github.io#12802 foi aceito pelo robô em 29/11 (teste ok e o rótulo
  `screenshot-ok`); a página é https://appimage.github.io/Hexagon_Call/. Mas entrou **sem categoria** (`"categories":
  [null]` no feed.json): o `code/worker.sh` deles confere o `.desktop` com `dir -C -w 1 ... | grep -m1 '.desktop'`, e o
  `dir` escapa o espaço de `Hexagon Call.desktop` (o nome que o Tauri dá, pelo `productName`); o `[ -f ]` falha e o
  bloco `desktop:` (de onde saem as categorias) fica de fora da página.

## Decisões (24/12/2026)

- **Abrir os Ajustes prendia conexões no servidor de som** (achado por ele em 24/12: o Chrome da máquina ficou sem
  som). Cada abertura dos Ajustes pede as duas listas de dispositivos, e cada lista abria uma conexão que não fechava
  mais: a thread dela, no crate `pulseaudio` 0.3.2 (a versão mais nova em 24/12), dorme sem prazo e ninguém a acorda
  quando o host é largado. Com o app aberto havia quase 7 dias eram 50, e o PipeWire recusa a partir de 64 clientes:
  todo programa que abria som depois disso ficava mudo, e o toque daqui caía no ALSA de reserva (`saidas=10` no log).
  - Medido no PipeWire com o crate `som` otimizado: 10 aberturas dos Ajustes prendiam 20 conexões. Abrir e fechar o
    alto-falante, o microfone e o toque não prende nenhuma (60 vezes cada). Sem otimização a lista também não prende:
    é uma corrida entre threads, por isso o teste conta as conexões abertas, não as que sobraram.
  - Agora a lista usa uma conexão só, guardada (`som::consulta`) e refeita quando o servidor reinicia; o ALSA de
    reserva não se guarda. 300 aberturas dos Ajustes: 1 conexão. As ligações e os toques seguem com a conexão própria.
  - `som/tests/conexoes.rs` confere com um servidor de som falso, e cada teste foi conferido por mutação.
  - Ficou como está: abrir som numa máquina em que nenhum dispositivo existe, ou em que o fluxo não abre, ainda larga
    uma conexão por tentativa.
  - Saiu na **1.6.2** (24/12, a pedido dele).
- **O som não trava mais a ligação** (24/12, a pedido dele: "melhorias que evitem isso, de travar"). Depois da 1.6.2:
  - **Volta sozinho** (`som::volta`): se o servidor de som reiniciar, o aparelho sumir ou a placa parar por 5 s sem
    avisar, o microfone e o alto-falante se abrem de novo, e a ligação segue (antes ficava muda até o fim). Vale também
    na conferência, porque quem reabre é o próprio `Microfone` ou `AltoFalante`. O dispositivo escolhido tem ~2 s para
    reaparecer antes de servir outro. Na espera, o ALSA de reserva não entra: tomaria a placa do servidor que volta. O
    cancelamento de eco passa para a referência nova.
  - **Nada espera o som sem prazo**: abrir o microfone, o alto-falante, o toque e a lista de dispositivos desiste em
    4 s. Um servidor de som congelado prendia o "Atender" e a tarefa do telefone, que espera o toque antes de mostrar a
    ligação que chega. Listar dispositivos, trocar o microfone e tirar do mudo saíram da thread da janela.
  - **Registro em arquivo** (`janela/src/registro.rs`; a pasta aparece em Sobre): dois arquivos de até 2 MB, com hora
    local, os pânicos e, no Linux, a saúde de hora em hora (memória do app e da tela, threads e arquivos abertos). A
    sessão de 7 dias chegou a 577 MB de pico; aberto há um minuto o app usa ~130 MB e a tela ~170 (compilação de teste).
  - Medido no PipeWire: derrubada a conexão do app, o som voltou em ~0,35 s, duas vezes seguidas, sem conexão presa. Os
    testes usam o servidor de som falso (`som/tests/servidor`) e foram conferidos por mutação.
  - Ligação de verdade em 24/12, com o som derrubado duas vezes em 66 s: o alto-falante voltou em 0,32 s e o microfone
    em 0,34 s nas duas, a referência do eco se religou, e a ligação seguiu até o outro lado desligar (6 pacotes perdidos
    de 3268). Na gravação, a voz dos dois lados continua depois de cada queda, sem buraco no meio da fala.
  - Falta: o mesmo no Windows. O toque de quem liga e os tons não voltam sozinhos se o som cair enquanto tocam.
  - Saiu na **1.6.3** (24/12, a pedido dele; o número também foi escolha dele).

## Backlog do Windows

Só depois que o app do Linux estiver pronto. **Ao fazer e validar cada item no Windows, retirá-lo desta lista.**

- [ ] Mudo do sistema ("Tirar do mudo" no aviso "Não te ouço"): no Windows não faz nada.
- [ ] Pausar música e vídeo ao atender: no Windows não faz nada.
- [ ] Cancelamento de eco, ruído e voz mais nítida numa ligação de verdade (os testes de `som/src/eco.rs` passam no
  Windows, mas nada foi ouvido nele: a VM de teste não tem placa de som).
- [ ] O som que volta sozinho no meio da ligação (24/12): no Windows só compila e passa nos testes gerais. Os testes de
  queda usam o servidor de som falso, que é do Linux.
- [ ] O aviso da perdida (toast com "Ligar de volta", um por número) e o ponto vermelho sobreposto na barra de
  tarefas (28/11): escritos, não vistos no Windows.
- [ ] Aviso de mensagem nova como toast (no Linux é a notificação com "Responder"; no Windows, por ora, só o som e o
  número na aba Conversas: `notificacao.rs`, `mensagem`).

## O PBX de teste

Asterisk 13 com chan_sip, UDP 5060, sem TLS, realm `asterisk`. O servidor, os ramais e a senha ficam no `.env` da raiz,
fora do git (só na máquina de quem testa). Medido na bancada:

- Aceita MESSAGE fora de chamada (401 e depois 202) e entrega no outro aparelho com acento e emoji.
- Presença por SUBSCRIBE `Event: presence` (PIDF): `open`/`Ready` para livre. No chan_sip, "ocupado" vem como
  `closed` + `On the phone`, então `closed` sozinho não quer dizer offline (`nucleo/src/presenca.rs`).
- O firewall da máquina de teste (ufw) esquece uma conversa UDP em 120 s sem tráfego e barra o NOTIFY que chega depois. Por
  isso o sinal de vida a cada 20 s.
- Fechar o Zoiper não tira o registro: o "offline" de quem só some depende do PBX perceber.
- Logo depois do ACK de uma ligação que chega, o Asterisk manda um re-INVITE com o mesmo SDP e a versão do `o=`
  somada. Responder 488 faz ele desligar na hora (BYE com `X-Asterisk-HangupCause: Bearer capability not available`,
  causa 58). O motor aceita (200 com o mesmo `o=`), e a ligação segue até alguém desligar (causa 16).
- O outro ramal de teste é um Zoiper no celular, pelo Wi-Fi. Na primeira ligação atendida, com a folga fixa de 60 ms no jitter, 222 dos 1423
  pacotes da volta chegaram depois da hora: buracos de 20 a 40 ms, uns 8 por segundo. Com o jitter que se ajusta
  (`nucleo/src/jitter.rs`), na segunda: 966 de 966 tocados, nenhum perdido ou atrasado, 10 esperas (no começo e
  quando ele desligou), variação entre chegadas de 17 ms (pior 22 ms).

## Validado contra o PBX (26/11/2026, do ramal de teste para o Zoiper)

- [x] MESSAGE (aceita, e entregue no outro aparelho)
- [x] Presença do outro ramal (Livre) e cancelamento da assinatura no fim
- [x] Ligação de saída: INVITE autenticado, 180 em 2 s, CANCEL depois de 45 s sem atender
- [x] Registro (600 s), renovação sozinha a 75% do prazo (450 s) e desregistro no fim
- [x] Ligação de saída atendida em PCMA, com áudio nos dois sentidos: a fala chegou no Zoiper, e a volta, gravada e
  transcrita, chegou inteira
- [x] Conversa pelo microfone e alto-falante do PC (headset HyperX, 48 kHz pelo PipeWire): a volta chegou
  inteira e foi transcrita
- [x] Ligação de entrada (do Zoiper para o ramal de teste) atendida pelo motor, com áudio nos dois sentidos (893 de 894 tocados, nenhum
  perdido; a fala dele chegou e foi transcrita)

## Validado no Windows (26/11/2026, Windows 10 22H2 numa VM, contra o PBX)

- [x] fmt, clippy `-D warnings` e todos os testes do workspace no Windows (o que o CI do Windows roda, mais o clippy,
  que pega o código `cfg(windows)`).
- [x] Bancada: mensagem, presença, registro e uma ligação do ramal de teste para ele mesmo pelo PBX (uma bancada
  registrada atende, a outra liga): PCMA, áudio nos dois sentidos, cada lado ouviu o tom do outro (440 e 1000 Hz),
  nenhum pacote perdido.
- [x] O app: a senha lida do Gerenciador de Credenciais, registro, ligação chegando (atendida pela janela e pelo toast,
  recusada pelo toast, perdida), ligação de saída, mensagem de ida e volta (acento e emoji), espera, mudo, tons do
  teclado (os eventos chegam do outro lado pelo Asterisk), instância única, fechar para a bandeja, abrir com o sistema.
- [x] O toast da ligação com o nome e o ícone do app (antes: "Windows PowerShell"), nos dois flavors, e saindo da tela
  quando a ligação é atendida ou acaba (antes ficava empilhado, porque o cenário de ligação não some sozinho).
- [x] Sem microfone e sem alto-falante (a VM não tem placa de som), atender e ligar seguem, com o aviso na tela. Antes o
  atender falhava (só um aviso de 4 s) e quem ligava ficava tocando.
- [x] Transferência sem consulta: o chan_sip manda o NOTIFY com o sipfrag "200 OK" e espera o BYE de quem transferiu
  (RFC 5589), sem derrubar a nossa perna. O motor mandava todo NOTIFY para a presença (481), e a ligação ficava presa
  na tela. Agora o NOTIFY vai para o diálogo da ligação, e com o 2xx final o app desliga: entra como "transferida".
- [x] Instalador (Inno Setup, sem administrador): assistente em português, atalho no Menu Iniciar com o AUMID, a
  conferência do WebView2 (detectou a cópia pela metade da VM: registro dizendo 153, pasta sem o executável) e a
  desinstalação limpa (contas e histórico ficam).
- [x] Atualização de ponta a ponta, com um servidor local no lugar da API do GitHub: a 0.1.0 instalada achou a 0.1.1,
  baixou, conferiu, mostrou a tela de espera do instalador e voltou sozinha na 0.1.1, registrada, em uns 7 s. Recusou
  hash errado (nada instalado, nada sobrou no disco), não ofereceu release sem `SHA256SUMS.txt`, avisou quando o
  servidor falhou, recusou atualizar com ligação em andamento; "Depois" esconde a faixa. O download vai para um nome
  provisório e só vira `HexagonCallSetup-X.Y.Z.exe` depois de conferido (um download ruim não apaga o pacote bom que já
  estava no `%TEMP%`), e "Atualizar agora" ou "Tentar de novo" lê a lista de novo antes de baixar (a guardada podia
  trazer o hash velho de uma release corrigida).
- Na máquina de teste o WebView2 estava quebrado (atualização da Microsoft pela metade); o app abria só com o aviso em
  inglês do Tauri. Fica para o instalador: ele confere e oferece baixar o oficial.

## Validado no Windows (27/11/2026, a mesma VM, contra um PBX falso local)

O que o Linux validou desde 26/11, repetido no Windows com o app em release contra um PBX falso por UDP cru em
127.0.0.1 (registra, responde à sonda, liga com tom de 1 kHz, cancela com ou sem o `Reason`, cala e volta):

- [x] fmt, clippy `-D warnings` e todos os testes do workspace, com os da gravação e do eco.
- [x] Atendida em outro ramal: o toast aparece e sai com o CANCEL; "Ligação de Grupo atendida em outro ramal", a linha
  em âmbar e "Perdidas" sem contar. Sem o `Reason`, perdida.
- [x] Gravação: atendida na janela, o `.opus` em `%LOCALAPPDATA%\hexagon-call\gravacoes`, o "Ouvir" toca dentro do
  WebView2 (0:04 de 0:04; os bytes chegam como `ArrayBuffer`) e o "Abrir" abre a pasta no Explorer. Excluir do
  histórico com "Apagar também a gravação" apaga a linha e o arquivo. A retenção de 7 dias pede o "Apagar" e apaga só
  a vencida; uma com data de antes de 18/11 nunca vence, como manda o código.
- [x] Sonda e reconexão: PBX calado, a barra fica âmbar ("sem resposta", depois "reconectando") uns 24 s depois e o
  REGISTER se repete a cada uns 30 s; o PBX volta e a conta registra em 1 a 2 s, sozinha. Com a porta do PBX fechada
  (o Windows devolve o ICMP como erro 10054 no `recv`), o rsipstack só avisa no log e segue; volta igual.
- [x] Menu e atalhos do navegador: F5, Ctrl+R, Ctrl+Shift+R, Ctrl+P, F, S, O, U, J, H, G, F3, F7, F11, F12,
  Ctrl+Shift+I/J/C, Alt+←, zoom pelo teclado: nada recarrega (o número digitado fica no campo), nada abre. O botão
  direito não abre menu em lugar nenhum, nem nos campos (discar, as buscas, a mensagem), pelo mouse e pelo Shift+F10;
  Ctrl+V cola e Ctrl+C copia no campo.
- [x] Nomes em Ramais (o `nomes.toml`, e o nome novo no histórico) e a mensagem com a janela escondida (sem toast, como
  diz o backlog; o "1" em Conversas).
- [x] Atualização de ponta a ponta com o atualizador novo, com o download lento de propósito: uma ligação que chegou no
  meio fez a troca desistir ("Chegou uma ligação; atualize quando ela acabar"), sem abrir o instalador e com a
  ligação tocando; depois de recusar, "Tentar de novo" instalou a 0.1.1, que voltou sozinha (o Sobre mostra 0.1.1).
- [x] Desinstalar guarda as gravações: sai o ícone das notificações, ficam `gravacoes\` e o `.opus`. Atenção: o Inno
  junta no `unins000.dat` as regras de desinstalação de todas as versões instaladas por cima; uma instalação que já
  teve a regra antiga (apagar a pasta inteira) continua apagando as gravações. Aqui foi só o pacote de teste de 26/11,
  que não saiu em release; uma regra de apagar que for para uma release fica nas instalações para sempre.

## Validado no Linux (26/11/2026, AppImage do Ubuntu 22.04 no CachyOS)

A AppImage feita por `pacote/linux.sh` num contêiner Ubuntu 22.04 (o mesmo sistema do job `linux` do Pacote), rodada
nesta máquina (CachyOS, KDE Wayland, RX 6600), sempre com D-Bus e pastas próprios, sem conta e sem encostar no app
aberto:

- [x] Abre e desenha certo no Wayland nativo, com a GPU e o Mesa daqui, e no Xwayland. Leva o TLS do GIO
  (glib-networking) e o GStreamer com o plugin do PulseAudio (os sons da tela).
- [x] Atalho no menu (`org.jj.HexagonCall.desktop` e o ícone) apontando para o arquivo da AppImage, com
  `StartupWMClass=janela` (o binário dentro dela).
- [x] Atualização de ponta a ponta num KWin virtual, com um servidor local no lugar da API do GitHub: a 0.1.0 achou a
  0.1.1 em 30 s, baixou pelo libsoup, conferiu, trocou o arquivo e a 0.1.1 abriu sozinha em menos de 1 s (o Sobre
  mostra 0.1.1, sem a faixa). A 0.1.0 fica no cache (um link, sem cópia) para voltar à mão. Depois da troca sobra só a
  montagem da nova: a pasta e o fd 1023 que o runtime da AppImage deixa aberto prendiam a velha (e o arquivo velho, já
  apagado) enquanto a nova rodasse. O shell que reabre fecha os dois.
- [x] O mesmo com o app rodando como serviço do systemd (o "abrir com o sistema" do GNOME e do KDE): o serviço acaba
  junto com a velha e levaria o shell que reabre; ele vai num escopo próprio (`systemd-run --scope`) e a 0.1.1 abre.
  No Ubuntu 22.04 (systemd 249) era assim no abrir com o sistema; aqui foi simulado com um serviço `Type=exec`.
- [x] Pasta da AppImage sem escrita: recusa antes de baixar, com o motivo na faixa. Hash errado: baixa, recusa, não
  troca nada e não deixa o provisório no cache.
- Revisão adversarial do atualizador (26/11), corrigido: `APPIMAGE` herdado de outra AppImage (um terminal de editor)
  não vale mais (o binário tem de estar dentro do `APPDIR`); a limpeza do cache não apaga a AppImage que está rodando;
  download comprimido no caminho não vira "parou no meio"; o provisório `.novo` é criado exclusivo (sem seguir link); o
  atalho escapa `%` e reconhece o de outro gerenciador pelo caminho exato; e, nos dois sistemas, uma ligação que chega
  durante o download faz a troca desistir em vez de ser cortada.
- [ ] As teclas e a mensagem (WebAudio da tela) tocando de dentro da AppImage. Os tons da ligação saíram da tela em
  04/12 (`som::tom`).
- [x] A AppImage do CI: o job `linux` do Pacote (run à mão em 26/11) gerou a AppImage, o `.zsync` com o nome final e o
  `SHA256SUMS.txt`, que conferem, com a informação de atualização embutida.
- [x] Uma release de verdade no GitHub: a **1.0.0** (tag `v1.0.0`, 27/11), publicada pelo Pacote com o instalador, o
  `HexagonCall.exe`, a AppImage, o `.zsync` e um `SHA256SUMS.txt` só, que confere baixado da release; a AppImage leva
  a informação de atualização do GitHub.

## Validado em 27/11/2026 (testes locais e a janela num KWin virtual)

- [x] Não perturbe, com um PBX falso que registra a conta e manda o INVITE: desligado, toca (180) e fica perdida;
  ligado pelo botão do status, recusa na hora (486), "Não perturbe" no histórico e o indicador vermelho; com
  `permitirNaoPerturbe = 0` e o `naoPerturbe = true` no arquivo, toca, e o botão mostra só a conexão.

- [x] Toques fortes no grupo à parte; `ocultaConfig = 1` com conta (só Áudio, Aparência e Sobre; o "!" do Ajustes
  some, pois quem usa não tem o que fazer) e sem conta ("Nenhum ramal neste computador"); mudar o "Pausar música"
  regrava o arquivo com o `ocultaConfig = 1` e o `abrirComOSistema` de antes; `abrirComOSistema = true` cria a
  entrada do abrir com o sistema e `false` tira. Primeira abertura sem arquivo: o `preferencias.toml` nasce com todas
  as chaves, `ocultaConfig = 0` no fim. Cuidado no teste: o plugin do abrir com o sistema grava em
  `$HOME/.config/autostart`, sem olhar o `XDG_CONFIG_HOME`; a janela de teste precisa de um `HOME` próprio, ou troca a
  entrada de quem usa o computador.

- [x] Atendida em outro ramal: no motor, um PBX falso por UDP cru manda o INVITE e o CANCEL com o `Reason` do chan_sip
  (`atendida_em_outro_ramal_nao_e_perdida`); sem o `Reason` continua perdida. Na janela, o mesmo PBX falso: aviso
  "Ligação de Grupo atendida em outro ramal", a linha no histórico e "Perdidas" sem contar.
- [x] Gravação: o motor entrega os dois lados juntos, a cada 20 ms (`a_gravacao_ouve_os_dois_lados_juntos`); o
  arquivo tem o OpusHead, o título e a data, e o tempo exato no fim (`som/src/gravacao.rs`). Na janela, atendida na
  tela e com 3 s de tom de 1 kHz pelo RTP do PBX falso: "● gravando" na ligação, `.opus` de 3,0 s que o ffmpeg
  decodifica com o tom em 1000 Hz, e o "Ouvir" no histórico tocando dentro do app (no Linux o IPC entrega os bytes como
  lista; no Windows, `ArrayBuffer`: a tela aceita os dois).
- [x] Retenção na tela: escolher 30 dias com uma gravação de 40 pede "Apagar"; Cancelar não apaga nem salva; Apagar
  apaga só ela e salva o prazo.
- Revisão adversarial da retenção (27/11), corrigido: o desinstalador do Windows apagava a pasta local inteira, com as
  gravações (agora só os ícones, e a pasta se ficar vazia); um campo ruim no `preferencias.toml` zerava todas as
  preferências e a retenção caía nos 90 dias do padrão (agora cada campo vale sozinho, e a retenção só apaga com um
  prazo salvo e válido); arquivo com data de antes do app gravar (relógio atrasado) nunca vence; "Ouvir" não segue
  atalho nem abre FIFO; um atalho quebrado ocupa o nome de uma gravação nova; o nome só vale com data e hora possíveis.
- [x] No PBX (27/11, por ele): atendida em outro ramal, com um grupo de ramais com o 4404 e outro aparelho.
- [x] Gravação numa ligação de verdade (27/11, por ele): as duas vozes. O Windows está no backlog do Windows.
- [x] Sonda e reconexão, sintético (27/11): a janela num KWin virtual contra um PBX falso que registra e responde ao
  OPTIONS, e que se cala e volta. Caiu às 08:35:11, a tela mostrou "reconectando" às 08:35:50; voltou às 08:36:36 e
  a conta registrou às 08:36:39, sozinha. No motor, `a_sonda_ve_o_pbx_cair_e_voltar`. A suspensão em si segue pelo
  teste do relógio (`suspensao_e_o_relogio_da_parede_pulando`): ao acordar, a conta sobe de novo pelo mesmo caminho.

## Próximos passos

1. Cancelamento de eco (webrtc-audio-processing, BSD), para quem usa caixa de som. Com headset já dá para usar.
2. Tons do teclado (DTMF, RFC 4733: 5 pacotes de 20 ms + 3 de fim por tecla), espera e transferência sem consulta
   (REFER) conferidos no PBX em 26/11, pelo app no Windows. Transferência com consulta e segunda ligação em 28/11
   (ver as decisões de 28/11), ainda sem o PBX de verdade.
3. Puxar os ramais do Asterisk com o nome cadastrado: pelo AMI só de leitura, se o fornecedor do PBX liberar.
4. A janela em **Tauri** (decisão de 26/11; no molde da Usina, do LinuxMachines: HTML puro, sem bundler). **Visível
   desde 26/11** (`janela/`): cadastro de conta, discar, atender, recusar, mudo, espera, mensagens, últimas chamadas,
   bandeja, instância única, cores M Calls e Hexagon Call. Os dados ficam em texto, no estilo do GOnnect
   (`~/.config/hexagon-call`: `contas.toml`, `preferencias.toml`, `historico.txt`, `conversas.txt`); a senha no
   chaveiro, ou em `senhas.toml` (0600) numa máquina sem chaveiro. Usada no dia a dia desde 26/11 (ligações de
   verdade, de saída e de entrada). Também em 26/11, a pedido dele: moldura própria (a barra do app é a da janela),
   ligação chegando na notificação do sistema (Atender e Recusar; no KDE, pelo D-Bus), sons sintetizados (Modernos ou
   Clássicos: chamando, teclas, fim, mensagem; o toque de entrada ele aprovou), aviso âmbar "Não te ouço" com troca
   do microfone no meio da ligação (8 s de silêncio absoluto), e a espera sem tocar o outro lado (o Asterisk segue
   mandando o áudio). Ainda em 26/11: cinco toques de entrada tocados pelo Rust (`som::toque`), com volume, e a opção
   de tocar em todos os alto-falantes no volume máximo (no Linux, sobe cada saída a 100% e devolve depois; gravado no
   `preferencias.toml`); abrir com o sistema, só na bandeja. No Linux o som vai pelo protocolo do PulseAudio (o
   PipeWire responde), com buffer de 20 ms; o ALSA cru fica de reserva. Ainda em 26/11: configurações com menu lateral
   (Contas, Áudio, Toques e sons, Aparência, Janela, Sobre) e as opções em grupos; "tocar em todos" e "volume máximo"
   separados; tema Sistema/Claro/Escuro; busca em Ramais. O **flavor** é só pelo arquivo: `flavor = "mcalls"` no
   `preferencias.toml` liga o M Calls; sem ele, Hexagon Call (um binário só; `marca`, o nome de antes, ainda vale).
   **Volta sozinha** (26/11): um vigia a cada 5 s sobe a conta de novo quando o computador volta da suspensão (o
   relógio do motor para enquanto ele dorme, e o registro vencia no PBX), quando o IP para chegar ao PBX muda ou a
   rede cai e volta, e a cada 30 s quando a conta nem subiu ou o PBX não respondeu (o app aberto antes da rede, no
   boot). Recusa de senha não se repete sozinha (o fail2ban do PBX bloquearia o IP). A conta velha sai sem
   desregistrar (`Ua::abandona`): no chan_sip, um Expires 0 apagaria também o registro novo. Com ligação em
   andamento, depois que ela acabar. "Reconectar" na conta faz o mesmo à mão. Falta conferir de verdade: suspender
   o computador e trocar de rede com o app aberto.
   Ícones (26/11, escolhidos numa prova com cinco opções): o hexágono com sinal, verde no Hexagon Call (H2, o do
   executável: `janela/icons/icon.png` e `.ico`) e vermelho e amarelo no M Calls (M2, `janela/icons/m-calls.*`,
   aplicado na janela e na bandeja quando o flavor é mcalls). Sem a logo do Machadão: o repositório é público.
   Ainda em 26/11: o "Não te ouço" diagnostica (primeiro: a entrada está muda no sistema ou com volume 0%? "Tirar do
   mudo" resolve; só se não estiver, escuta as outras entradas por 1,5 s e sugere a que capta som), "Testar microfone"
   em Ajustes → Áudio (medidor por 10 s), conta principal (`principal = true` no `contas.toml`; a setinha do Ligar
   troca a conta na hora; a conta aparece na ligação que chega e no histórico quando há mais de uma) e pausar música
   e vídeo ao atender (MPRIS no D-Bus; ao desligar, retoma só o que pausou e continua pausado). No Windows, o mudo
   do sistema e o pause ainda não fazem nada.
   Pacote do Windows (26/11): instalador `HexagonCallSetup-X.Y.Z.exe` (`pacote/`), publicado numa tag `vX.Y.Z` pelo
   workflow Pacote, e a atualização pelo motor do Acessos (`janela/src/atualizador.rs`; a rede pela pilha do Windows).
   No Windows o toast da ligação usa o AUMID do app (`janela/src/aumid.rs`).
   Pacote do Linux (26/11): a AppImage `HexagonCall-X.Y.Z-x86_64.AppImage` (`pacote/linux.sh`, empacotada pelo CLI do
   Tauri num Ubuntu 22.04), na mesma release do Windows, com um `SHA256SUMS.txt` só para os dois. A atualização é o
   mesmo motor (rede pelo ureq desde a 1.1.1; até a 1.1.0, pelo libsoup do WebKitGTK): a nova toma o lugar do arquivo da que está rodando e abre quando a
   velha sai; a nova e a anterior ficam em `~/.cache/hexagon-call`. Rodando de uma AppImage, o app põe o próprio atalho
   no menu (`janela/src/atalho.rs`), a menos que o Gear Lever ou o AppImageLauncher já tenham posto o deles.
5. **RTCP na qualidade da ligação** (pesquisa de 28/11): o Asterisk do chan_sip já manda, sem mudar o SDP, um
   relatório a cada 5 s para a porta do RTP + 1 (`rtcpinterval`). O RR diz como o nosso áudio chega a ele: dá a
   nota do envio, como a coluna "Transmit" do GOnnect (hoje só se mede o que chega). Mandando o nosso SR, o RR dele
   traz LSR/DLSR, e sai o atraso pelo caminho do áudio, no lugar da sonda. Reimplementar as ideias (o mediastreamer2
   do Linphone é AGPL), sem copiar código. Falta conferir numa ligação de verdade que o RTCP dele chega até aqui.
6. Da comparação com sete softphones livres (28/11: GOnnect, Linphone, MicroSIP, baresip, Jami, Twinkle, Blink), o
   que quase todos têm e falta aqui, na ordem sugerida: transferência com consulta e segunda ligação (os 7);
   conferência a três, misturada no app (os 7); escolher a saída do toque (6); favoritos em Ramais; atendimento
   automático (6, por conta ou quando o PBX pedir); aviso de recado e correio de voz (6, se os ramais tiverem caixa
   postal); links tel:/sip: e `--ligar`; abrir um endereço quando toca. Não trazer: IAX, H.323 e codecs antigos,
   vídeo e reuniões, chat fora do SIP, ZRTP, desvio pelo app (o PBX faz o siga-me), tela de captura (é discar o
   código); TLS/SRTP só se o PBX ganhar TLS. Ele escolheu em 28/11: feitos no mesmo dia a saída do toque, os
   favoritos, as Automações (atender sozinho, "uma abinha com ícone de robozinho") e a segunda ligação com a
   transferência com consulta, e a conferência a três. O aviso de recado espera saber se os ramais têm caixa postal.
