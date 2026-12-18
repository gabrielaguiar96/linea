# Premium sem anúncios: entrar no YouTube dentro do Linea

**Goal:** quem tem YouTube Premium e entra com a conta dentro do Linea não vê anúncio no player do modo
YouTube. O app não bloqueia anúncio: ele só deixa o embed oficial ver o cookie de login do próprio YouTube,
que é como o YouTube reconhece o Premium num embed.

**Base:** o branch do player (`feat/fase1-player-youtube`, PR #10), num PR próprio. Não segura o merge do #10
nem do redesenho (#16).

**Pesquisa e medições:** feitas antes deste plano, fora do repo (relatório da pesquisa de 2026-12-17). O que
este plano usa delas está resumido em "Por que" abaixo.

## Decisões do dono (2026-12-17)

1. O player do Linea respeita o YouTube Premium: quem entra com a conta dentro do Linea não vê anúncio.
   Bloquear anúncio continua fora de questão.
2. PR próprio, em paralelo ao redesenho, a partir do branch do player.
3. No macOS, a alavanca é uma API privada (`_setResourceLoadStatisticsEnabled:NO`), com o risco declarado:
   uma atualização do macOS pode removê-la. O app registra isso no log (`warn`) e segue sem alternativa.
4. Minimizar continua pausando (decisão 2 de 2026-12-08); nada toca em segundo plano.

## Por que

- **O embed respeita o Premium pelo cookie do YouTube.** Ajuda do YouTube, "I see ads on YouTube videos": "If
  you're watching a YouTube video embedded on a website, make sure you're not blocking YouTube cookies."
- **No Mac, o player de hoje nunca recebe cookie.** O WKWebView liga o ITP (Intelligent Tracking Prevention)
  por padrão e bloqueia todo cookie de terceiro. O iframe do YouTube, dentro da cadeia `tauri://localhost` →
  `http://localhost:<porta>/yt-frame.html` → `www.youtube.com/embed`, é terceiro: não vê cookie nenhum.
  Medido no macOS 27.0.1; com o ITP desligado no data store, vê.
- **Teste no Mac do dono (2026-12-17):** o Google aceitou o login com o user agent do WKWebView, sem disfarce.
  Com o ITP desligado, o frame do YouTube leu `LOGGED_IN=true` (7 cookies visíveis) nos 6 vídeos, também num
  processo novo; com o ITP padrão, `LOGGED_IN=false` e 0 cookies. Nenhum anúncio apareceu em nenhuma perna,
  logado ou não (0 em 18 reproduções deslogadas, 0 em 96 no portão do plano 5): o mecanismo está provado; o
  efeito "sem anúncio" fica coberto pela ajuda oficial.
- **No Linux (WebKitGTK 2.52)**, o padrão é `NO_THIRD_PARTY` com o ITP desligado: o iframe lê o cookie que
  já existe, mas não grava cookie novo (as renovações de sessão do embed falham). Com `ALWAYS`, lê e grava.
- **No Windows (WebView2 159, Windows 11)**, o tracking prevention vem em `Balanced` (lido: `2`), e com ele o
  frame do YouTube não vê o cookie plantado em `.youtube.com` nem grava o seu (0 cookies visíveis, no começo
  e 8 s depois). Com `BASIC` (`1`) e com `NONE` (`0`), vê o plantado e grava o seu. Medido na Task 1
  (abaixo).

## O caminho por sistema

Uma alavanca por sistema, com um dono só (regra 1): `src-tauri/src/player/premium.rs`,
`allow_youtube_cookies`, escolhida por `cfg` na compilação. Ela é aplicada no data store (ou perfil) da
`main` antes de o frame do YouTube existir (no Mac, antes de a `main` existir; no Linux e no Windows, logo
depois de construída, porque o frame só nasce quando o modo YouTube abre), **sempre** (não depende de a pessoa ter entrado, para ser
determinística) e lida de volta. Uma alavanca que não vale é um `warn` no log, em qualquer build; só o build
de controle guarda a leitura, para o `premium state`.

**A premissa do Linux e do Windows:** a alavanca vem depois de a `main` existir, então nada pode carregar o
YouTube antes dela. A `main` carrega só a página do app, o frame do YouTube só nasce quando o modo YouTube
abre, e nada abre o modo na partida, nem com uma fila salva: o teste `the_startup_never_opens_the_youtube_mode`
(`src-tauri/src/app_state.rs`) prova isso. Onde a alavanca é aplicada, o app confere que o modo continua
fechado (`debug_assert`, e no release a leitura sai como não aplicada, com o motivo no `warn`).

| Sistema | Alavanca | Risco |
|---|---|---|
| macOS | `-[WKWebsiteDataStore _setResourceLoadStatisticsEnabled:NO]` no `defaultDataStore`, que é o data store que o wry 0.58 dá à `main` (sem `incognito` nem `data_store_identifier`). Aplicada no `setup`, antes do `build_main`. Lida de volta por `_resourceLoadStatisticsEnabled`. | **API privada.** Sem revisão de App Store (Developer ID). Uma atualização do macOS pode remover o seletor: o app registra `warn` e segue, e o player volta a mostrar anúncio. O ITP sai do webview inteiro, que só carrega a página do app e o YouTube (links novos vão ao navegador). |
| Linux | `webkit_cookie_manager_set_accept_policy(ACCEPT_ALWAYS)` no cookie manager do contexto da `main`, por `with_webview`, logo depois do `build_main` (o frame só existe quando o modo YouTube abre). Lida de volta por `get_accept_policy`. | Baixo: API pública, medida. O cookie de login fica em texto claro em `~/.local/share/app.linea.desktop/cookies` (é o formato do wry). |
| Windows | `ICoreWebView2Profile3::SetPreferredTrackingPreventionLevel(BASIC)` no perfil da `main` (todas as janelas do app o dividem), por `with_webview`, logo depois do `build_main`. Lida de volta por `PreferredTrackingPreventionLevel`. | Baixo: API pública, medida. O `BASIC` ainda bloqueia rastreadores maliciosos conhecidos; sai a restrição de armazenamento das categorias que o `Balanced` inclui (Content, Social). |

**Por que sempre ligada:** a alternativa (ligar só depois de entrar) faria a mesma janela ter duas políticas
de cookie conforme um arquivo de marca, e um player aberto antes de entrar ficaria com a política velha.
Custo: quem não entrou também guarda os cookies de visitante do YouTube, como num navegador.

## Entrar e sair

Pelo menu da bandeja (`src-tauri/src/window.rs`, `on_tray_item`), sem tela nova:

- **"Entrar no YouTube…"** (en: "Sign in to YouTube…") abre a janela `youtube-signin`: um `WebviewWindow`
  comum (com moldura, 480 × 680, centralizada, sempre por cima como a `main`, para não nascer atrás dela), no
  mesmo data store (macOS) ou contexto e perfil (Linux, Windows) da `main`. Ela abre a URL de login do próprio
  YouTube:
  `https://accounts.google.com/ServiceLogin?service=youtube&passive=true&continue=https://www.youtube.com/signin?action_handle_signin=true&app=desktop&next=https://www.youtube.com/`
  (a mesma do teste do dono), com o user agent do webview, sem disfarce.
  - **A janela nasce fora da thread do evento da bandeja.** O WebView2 trava ao construir um webview dentro
    de um handler de evento (o `on_menu_event` roda dentro do laço de mensagens). Por isso o
    `premium::open_sign_in` só confere se a janela já existe e, se não existe, a constrói numa thread
    própria (`WebviewWindowBuilder::build` fora da thread principal, que o Tauri despacha para ela); uma
    trava (`OPENING`) impede duas janelas, e durante um sair nenhuma abre. A trava `OPENING` vale de antes do
    `build()` até a construção entregar a janela, na thread principal (`premium::hand_over`, abaixo):
    enquanto isso, um segundo "Entrar…" não faz nada (nem mostra nem foca a janela, que ainda não ouve as
    cargas). As travas (`OPENING`, `SIGNING_OUT`) caem por guarda `Drop`: no fim do trabalho, num pânico, ou
    quando ele nem roda (a thread que não nasce, o fechamento que o `run_on_main_thread` ou o
    `with_webview` não conseguiu enviar).
  - **A janela em construção é só da construção.** No Tauri 2.13.0 o `build()` registra a janela e o
    webview (`window/mod.rs:415-428`), e só depois, antes de voltar, lê o webview de volta do registro com
    `window.webviews().first().unwrap()` (`window/mod.rs:344-346`); o evento `Destroyed` esvazia esse
    registro (`app.rs:2911-2917`, `manager/mod.rs:679-693`). Uma janela destruída nesse intervalo faz o
    `build()` entrar em pânico, e o release tem `panic = "abort"`. Por isso a janela nasce invisível
    (`.visible(false)`: ninguém a fecha nem a vê em branco), e ninguém além da própria construção a destrói
    enquanto o `build()` não voltou: o sair só sobe a geração e deixa a janela em construção para ela
    (`premium::sign_out_closes`, que olha o `OPENING`); a construção, já com o `build()` de volta, a entrega
    na thread principal e, se a geração mudou, a destrói. Os dois rodam na thread principal, então um sempre
    vê o outro. A janela só aparece (`show`, `set_focus`) depois de a geração conferida e dos ouvintes
    instalados, na mesma volta.
  - **Uma geração por janela.** Cada janela que abre toma a geração seguinte, e cada sair também
    (`premium::Generation`, um `AtomicU64`). Uma janela só age enquanto a sua geração é a atual: a que estava
    sendo construída quando um sair começou se destrói ao ser entregue, antes de ir ao login (o sair sobe a
    geração antes de procurar a janela; a entrega roda na thread principal, onde o sair fecha a janela já
    entregue e deixa a outra para a construção: uma das duas sempre vê a outra), e o fim de login de uma
    janela velha (depois de um sair, ou de a pessoa fechar a janela e abrir outra) não fecha nem marca nada.
  - **A janela abre em `about:blank`, ouve as cargas e só então vai ao login.** O wry navega dentro do
    `build()` (`wry-0.58.2/src/webview2/mod.rs:627-642`, `webkitgtk/mod.rs:389-390`), e os ouvintes que o
    app instala depois, por `with_webview`, chegariam atrasados para uma carga rápida (um 302 de quem já tem
    sessão no Google, o cache, o falso em loopback): no Windows o fim se perderia e a janela nunca fecharia.
    Por isso a janela nasce em `about:blank` e, num só `with_webview` (uma volta da thread principal),
    é entregue e confere a geração, instala os ouvintes do sistema (Linux: o início de cada carga e o
    `load-failed`; Windows: o `NavigationCompleted`; macOS: nenhum além do `on_page_load`), navega para o
    login (`WebviewWindow::navigate`, que na thread principal o Tauri pede ao webview na hora) e por último
    aparece. Se os ouvintes não instalam, a janela fecha, com um `warn`. O build de controle registra, na
    primeira navegação para a origem do login, se a janela já ouvia (`premium state`,
    `signIn.listenedBeforeStart`), e o e2e exige `true` nos três sistemas.
  - **Uma janela que nunca vai ao login fecha sozinha.** O `navigate` do Tauri devolve `Ok` mesmo quando o
    webview recusa a URL: o runtime só faz `log::error!` com o erro do `load_url`
    (`tauri-runtime-wry-2.13.0/src/lib.rs:3870-3874`); ele só falha quando a mensagem não chega à thread
    principal. Por sistema, no wry 0.58.2: no Windows, o `Navigate` do WebView2 devolve um `HRESULT`, que o
    runtime engole; no Linux, o `load_uri` do WebKitGTK não devolve nada; no macOS, o `loadRequest:` não
    devolve erro (e uma URL que o `NSURL` não lê é um `unwrap` do wry, que a nossa, válida, nunca é). Então
    a janela não pergunta ao webview, observa: o `on_navigation` dela avisa quando vê a origem do login, o
    que nos três sistemas vem antes de qualquer rede (a decisão de navegação). Se em 10 s
    (`premium::START_LIMIT`), contados a partir do momento em que o webview recebeu o pedido de ir (o
    `with_webview` só enfileira esse pedido na thread principal, e uma thread principal ocupada não pode
    gastar o prazo), nenhum aviso vier, a construção, na thread principal, fecha a janela com um
    `warn`, se a geração dela ainda é a atual e ela nunca foi ao login (`premium::stalled`); ninguém tenta
    de novo. O build de controle imita o webview que recusa a URL (`premium sign-in-test --skip-navigate`:
    a janela fica em `about:blank`), e o e2e exige que ela feche sozinha nos três sistemas (`signIn.closed:
    "no-start"`).
  - **A janela só vai a páginas da web.** O `on_navigation` dela aceita `https`, `about:blank` e
    `about:srcdoc` (quadros vazios que as páginas criam), e `http` só no build de controle e só em
    `127.0.0.1` ou `localhost` (os falsos do teste). Recusa as páginas do próprio app (`tauri:`,
    `http://tauri.localhost`, `ipc:`, `asset:`, e, para quando o `useHttpsScheme` do Tauri for ligado,
    `https://tauri.localhost`, `https://ipc.localhost`: nenhuma página `https` em `localhost` nem abaixo
    dele), `file:`, `data:`, `blob:` e o resto, com um `warn` (`premium::sign_in_may_open`, testada). Janela
    nova pedida pela página (`window.open`, `target=_blank`): nenhuma (`on_new_window` nega).
    - No macOS e no Linux o `on_navigation` vê também os subquadros (`decidePolicyForNavigationAction`,
      `decide-policy`); no Windows, só o quadro principal (o wry usa só o `NavigationStarting`). Se um passo
      do Google usar um iframe `blob:` ou `data:`, no macOS e no Linux o filtro o recusa com `warn` (o
      quadro fica vazio); no Windows ele carrega. Se usar um popup, nada abre, nos três. O que isso faz ao
      login real, o teste ao vivo com o dono dirá: o `warn` diz qual esquema foi recusado.
  - **O app só observa a URL de topo**, e de duas fontes, conforme o que o wry 0.58.2 entrega em cada
    sistema (lido no código dele):

    | Sistema | `on_navigation` (navegação e cada redirecionamento) | Fim de uma carga de topo, e se carregou |
    |---|---|---|
    | macOS | `decidePolicyForNavigationAction`: todos os quadros, com os redirecionamentos | `on_page_load` `Finished` = `didFinishNavigation`, que só vem quando carregou (a falha é `didFailNavigation`, que o wry não repassa) |
    | Linux | `decide-policy`: todos os quadros, com os redirecionamentos | `on_page_load` `Finished` vem também depois de `load-failed`: a janela escuta o início de cada carga (`load-changed` `STARTED`; o `Started` do wry é o `COMMITTED`) e o `load-failed`, e a falha vale só para a carga que ela termina (`account::LoadOutcome`, abaixo) |
    | Windows | `NavigationStarting`: só o quadro principal, com os redirecionamentos | `on_page_load` `Finished` = `NavigationCompleted`, sem dizer se carregou: a janela tem o seu próprio handler de `NavigationCompleted` e lê `IsSuccess` |

  - **No Linux, a falha de uma carga vale só para ela** (`account::LoadOutcome`, testada). O WebKit emite o
    `load-failed` sempre logo antes do `FINISHED` da mesma carga. A janela marca a falha, o `Finished`
    seguinte a lê e a apaga, e o início de cada carga também a apaga: uma carga interrompida por outra
    (`location.replace`, um formulário, uma URL que o filtro recusa) nunca faz a seguinte parecer falha,
    mesmo se o `FINISHED` dela não vier. Medido no WebKitGTK do PC, com o `location.replace` do falso antes
    de a imagem lenta carregar: `started`, `failed … Load request cancelled`, `finished … ok=false`,
    `started`, `finished` da home `ok=true`. A falha nunca é ignorada pelo tipo (cancelada, interrompida por
    política): o `FINISHED` de uma carga cancelada contaria como carregada, e a URL que o webview dá nele
    pode ser a da home. No Windows do CI (run 50229120401) foi o que aconteceu: o `NavigationCompleted` da
    página de conta interrompida chegou com a URL da home e `IsSuccess` falso, e o da home com sucesso logo
    depois; no macOS a carga interrompida não é repassada (`didFailNavigation`).
  - **O login terminou** (`player::account::SignInWatch`, regra pura, testada) quando, depois de uma
    navegação pela origem das páginas de conta (`accounts.google.com`, que a primeira carga da janela já é),
    uma carga de topo de `https://www.youtube.com/` (caminho exatamente `/`) **termina carregada**. Não
    `/signin` (o passo do YouTube que grava os cookies e segue), não outro host, não `http`, não uma carga
    que falhou. Ela dispara **uma vez só** (trava `done`): depois disso, nada termina o login de novo.
  - **Já logado no Google** (a sessão do Google já está no data store): o `ServiceLogin` responde só com
    redirecionamentos (`ServiceLogin` → `youtube.com/signin` → `/`), sem nenhuma carga de topo terminar em
    `accounts.google.com`. O `on_navigation` vê esses passos nos três sistemas, e a regra termina na home.
  - Aí o app, na thread principal, confere a geração da janela e procura a janela: se ela ainda é a atual e
    ainda existe, fecha a janela, grava a marca (`youtube-signed-in` no diretório de configuração: só o
    fato, sem nenhum dado da conta), refaz o menu e, se o modo YouTube estiver aberto, recarrega o player
    (abaixo). Se a pessoa fechou a janela antes disso, se um sair começou, ou se outra janela já abriu no
    lugar dela, nada acontece.
  - Um segundo "Entrar…" com a janela aberta só a traz para a frente (mostra, tira do minimizado, foca);
    com a janela ainda em construção, não faz nada (ela aparece sozinha quando é entregue).
- **"Sair da conta do YouTube"** (en: "Sign out of YouTube"), numa thread própria e um de cada vez:
  1. nenhuma janela de login sobrevive a ele: sobe a geração e, na thread principal, fecha a janela que
     estiver aberta e já entregue; a que ainda está em construção é da construção, que a destrói ao
     entregá-la, antes de ir ao login (acima);
  2. **derruba o frame do player**: `YouTubePlayer::unframe` põe `framed = false` e, com o modo aberto,
     pausa o frame e congela o relógio numa estada nova; com o modo fechado, só o `framed` muda (a página
     ainda pode ter o frame do modo que acabou de deixar, até renderizar o modo fechado). Cada chamada é um
     pedido próprio: sobe o contador `PlayerState::unframes` e o devolve, lido no mesmo passo. Com a
     estada não bastava: com o modo fechado, dois sair seguidos (com o `reframe` do primeiro no meio e
     nenhum estado publicado entre eles) davam à página dois estados iguais (a mesma estada, `framed`
     falso), o efeito do Svelte não rodava de novo, e o segundo sair esperava 5 s com um `warn` falso.
     A página responde `player_unframed` com o pedido de cada estado que renderiza sem frame, depois que o
     DOM se atualiza: com o modo aberto, um placeholder no lugar do vídeo; com o modo fechado, nenhuma
     superfície do YouTube. Quem responde é o `App.svelte` (`src/player/unframed.ts`), que sobrevive ao
     modo, e não a superfície, que desmonta com ele; o efeito depende só de primitivos (o pedido e o modo
     aberto), então roda de novo a cada pedido, e não a cada tick. O sair aceita a resposta desse pedido ou
     de um posterior (que também segura o frame), e só essa
     resposta ou o limite de 5 s encerram a espera (sem resposta: segue, com um `warn`), para que nenhum
     frame do YouTube esteja vivo enquanto os dados somem. Com o modo já fechado quando o sair começa, ele
     espera do mesmo jeito: logo depois de um `leave` ou de um `hide` a página ainda tem o frame por até um
     tick. Medido no e2e: o sair logo depois de um `leave`, e logo depois de esconder a janela (o `hide`
     fecha o modo), dá `gone`; com a janela escondida a página respondeu em 67 ms no Linux;
  3. apaga do data store só os dados dos sites do Google e do YouTube (`youtube.com`,
     `youtube-nocookie.com`, `google.<tld>`, com os domínios de país como `google.com.br`, onde o login
     também grava cookie, e com qualquer subdomínio, inclusive `google.accounts.google.com`). O resto do
     perfil do app fica;
     - macOS: `fetchDataRecordsOfTypes:` e `removeDataOfTypes:forDataRecords:` com os registros cujo
       `displayName` é desses sites, com todos os tipos de dado;
     - Linux: `WebsiteDataManager::fetch` e `remove` com os itens cujo `name` é desses sites, com todos os
       tipos; sem nenhum, não chama o `remove` (o WebKitGTK recusa a lista vazia com uma asserção,
       `websiteData`, e nunca responde: o sair esperava 30 s e terminava "still signed in", achado pelo e2e
       da rodada 4);
     - Windows: o WebView2 não remove por site os outros tipos de dado. O sair apaga, pelo cookie manager do
       perfil, os cookies cujo domínio é desses sites (o app lê só o domínio de cada cookie, nunca o valor),
       e depois o storage DOM do perfil inteiro (`ICoreWebView2Profile2::ClearBrowsingData` com
       `ALL_DOM_STORAGE`: localStorage, IndexedDB, cache storage, service workers, file systems, Web SQL).
       Por origem não serve: o `Storage.clearDataForOrigin` do DevTools Protocol limpa só o storage de
       primeira parte da origem, e o frame do YouTube é terceiro sob a página do app, com o storage
       particionado sob ela (medido no CI, run 50197845687: o localStorage e o IndexedDB do eco ficaram).
       O app não guarda nada no storage DOM (conferido: nem localStorage, nem sessionStorage, nem IndexedDB,
       nem cache, nem service worker, na página do app e na página do frame), então o que some é o dos
       frames: o do YouTube e o do Google. Os cookies dos outros sites e o cache HTTP ficam;
  4. apaga a marca, refaz o menu e recarrega o player (`reframe`), que volta a ter frame.
- **O item que aparece:** com a marca, "Sair da conta do YouTube"; sem ela, "Entrar no YouTube…". O menu é
  refeito a cada troca.
- **Recarga do player:** `YouTubePlayer::reframe` (linea-core) começa uma nova estada no modo sem fechá-lo: o
  quadro velho pausa, o relógio congela onde estava, `session` sobe e o `Load` do item atual fica esperando o
  quadro novo, na mesma posição, tocando se tocava. A página remonta o iframe pela troca de `session`
  (`{#key stay}`), e o embed novo já vem com os cookies novos. Nada passa pela janela comum: o modo não fecha.
- **Cada comando sai marcado com a estada em que foi decidido** (`SessionCommand`, no fio
  `{"session": 3, "command": "pause"}`), e a página só repassa ao frame os comandos da sua estada. Assim o
  `Pause` do quadro velho, decidido antes de `session` subir, nunca chega ao quadro novo, mesmo que a página
  já tenha trocado de estada quando ele chega.
- **O estado do player e os comandos vão só para a `main`** (`emit_to("main", …)`): a janela de login não
  recebe nenhum evento do app.

### Os fluxos do Google e do YouTube

A regra não olha página nenhuma: ela espera a home do YouTube carregada depois do Google. Cada fluxo abaixo
vai por páginas de topo que não são a home, então a janela continua aberta até ele acabar. Isto segue da regra
e da ordem das páginas; o e2e prova o caminho com login e o caminho só com redirecionamentos num falso, e os
fluxos com conta real ficam para o teste ao vivo com o dono.

- **2FA** (código, aviso no celular, chave de segurança): páginas de desafio em `accounts.google.com`; depois
  o mesmo `youtube.com/signin` → `/`.
- **Escolha de conta** (várias contas Google no data store): o seletor é uma página de
  `accounts.google.com`; a conta escolhida segue para a home.
- **"Verify it's you"** e os avisos de segurança depois do login (telefone de recuperação e afins, em
  `accounts.google.com` ou `gds.google.com`): páginas de topo que não são a home; "Pular" ou "Concluir" segue
  para a home.
- **Consentimento de cookies** (UE: `consent.youtube.com` ou `consent.google.com`): uma página de topo antes
  da home; a home só carrega depois da escolha. Os cookies de consentimento são do domínio do YouTube ou do
  Google, e o sair os apaga nos três sistemas.
- **Seletor de canal / Brand Account:** se o YouTube o mostra como página (`/channel_switcher`, `/signin` com
  escolha), o caminho não é `/` e a regra espera a home. Se o mostra por cima da home, a janela fecha na home
  com a identidade padrão da conta; a pessoa troca de canal depois, no próprio YouTube. O Premium é da conta
  Google e, pela ajuda do YouTube, vale também nos canais de marca que ela gerencia.
- **Cancelar ou fechar a janela:** o `SignInWatch` morre com ela; uma carga que termine depois disso não acha
  a janela e não marca nada. Um novo "Entrar…" abre uma janela nova, com uma regra nova e uma geração nova:
  o fim atrasado da janela velha não fecha a nova.
- **O Google recusa o navegador** ("This browser or app may not be secure"): a janela fica em
  `accounts.google.com` e o login nunca termina; a pessoa fecha a janela, e nada é marcado. O app não troca o
  user agent (política). No Mac, o teste do dono passou sem essa tela; no Linux e no Windows fica para o teste
  ao vivo.
- **Uma carga que falhou** (rede caiu na home, por exemplo) não termina o login; a pessoa recarrega ou tenta
  de novo.

## Política (Developer Policies do YouTube, atualizadas em 2026-11-06)

O app **nunca**:
- lê campo, página, senha ou cookie da janela de login, nem do frame do YouTube;
- copia, exporta ou reinjeta cookie (nada de Keychain nem arquivo próprio: a sessão vive só no data store
  do webview);
- injeta script próprio em `accounts.google.com` ou no frame do YouTube (no release);
- troca o user agent;
- toca em anúncio.

**Custo conhecido do Tauri:** a janela continua um `WebviewWindowBuilder`, e todo webview do Tauri 2.13 recebe
no quadro principal, sem opção de desligar, estes scripts. A lista sai do código, com a configuração do app:
o `prepare_pending_webview` (`tauri-2.13.0/src/manager/webview.rs:137-230`: o bootstrap, o IPC, os
metadados, o `init.js` e os `js_init_script` dos plugins registrados), o `prepare_webview` (o atalho de
zoom) e o `initialization_script` do próprio builder, que o app não usa; o wry acrescenta o `window.ipc`.
Os plugins registrados são os do núcleo (`app`, `event`, `image`, `menu`, `path`, `resources`, `tray`,
`webview`, `window`; só `path`, `webview` e `window` têm script) e o `tauri-plugin-opener`.

| Script | Quem põe | O que faz na página de login |
|---|---|---|
| `isTauri` e `__TAURI_INTERNALS__` (o `invoke`, o `transformCallback`, o IPC) | o núcleo do Tauri | expõe o `invoke` e a `metadata` com os rótulos da janela e do webview (`youtube-signin`) |
| `init.js`: `core.js`, o IPC e o init de eventos | o núcleo do Tauri | `listen`/`emit` do Tauri, que passam pelo `invoke` |
| `window.ipc` | o wry | `postMessage` para o IPC do Tauri, o mesmo caminho do `invoke` |
| `path/init.js` | o plugin `path` do Tauri (`tauri-2.13.0/src/path/plugin.rs:242`) | põe em `__TAURI_INTERNALS__.plugins.path` o separador e o delimitador do sistema |
| `drag.js` | o plugin `window` do Tauri | ouve `mousedown`/`mouseup` no `document`, procura `data-tauri-drag-region` no caminho do clique e, se achar, chama `plugin:window\|start_dragging` |
| `print.js` | o plugin `webview` do Tauri, só no macOS | troca `window.print` por um `invoke` de `plugin:webview\|print` |
| `toggle-devtools.js` | o plugin `webview` do Tauri, com `debug_assertions` ou a feature `devtools` (o app não liga a feature: só em build de debug, como o de controle dos testes) | ouve `keydown` para o atalho do inspetor |
| `init-iife.js` | o `tauri-plugin-opener` (`open_js_links_on_click`, ligado por padrão) | ouve `click`; num link `_blank` (ou com ctrl/shift) cancela o padrão e chama `plugin:opener\|open_url` |

Desligados no app, e por isso fora da página: o `freeze_prototype.js` (`app.security.freezePrototype`), o
`zoom-hotkey.js` (`zoomHotkeysEnabled`), os scripts globais dos plugins (`app.withGlobalTauri`) e o
`isolation.js` (o padrão de isolamento). Ligar um deles põe mais um script nessa lista.

Nenhum deles lê a página, um campo ou um cookie. O que a página consegue fazer com eles: nada. Nenhuma
capability cobre a janela `youtube-signin` (a `default` vale só para a `main` e não tem `remote`), e uma
origem remota passa pela ACL também nos comandos do próprio app, então **a ACL recusa todo `invoke` dela**:
os comandos do app ("`get_settings` not allowed"), os dos plugins ("`app.version` not allowed on window
`youtube-signin`"), o `start_dragging`, o `print`, o `open_url` e o `listen` de eventos. O e2e confere as
duas recusas e o motivo. A página vê que roda no Tauri (`isTauri`, os rótulos), e é só. O portão 1 do dono
foi medido num WKWebView cru, sem esses globais: o login real pela janela do app fica para o teste ao vivo
com o dono.

## Testes

- **Unidade** (`cargo test -p linea`, `cargo test -p linea-core`):
  - os rótulos da bandeja nas duas línguas, e o item de conta conforme a marca;
  - `SignInWatch`: termina só com `accounts.google.com` antes e `www.youtube.com/` carregado depois
    (não `/signin`, não `m.youtube.com`, não sem passar pelo Google, não `http`); termina só com
    redirecionamentos (já logado no Google); termina uma vez só; não termina numa carga que falhou;
  - os sites apagados no sair (`google.com.br`, `accounts.google.com`, `google.accounts.google.com`,
    `www.google.co.jp`, `youtube.com`; não `notgoogle.com`, `google.evil.example`,
    `google.com.evil.google.example`, `accounts.google.evil.example`, `ytimg.com`);
  - as URLs que a janela de login abre (`https`, `about:blank`; `http` só em loopback e só no controle; nunca
    `tauri:`, `http://tauri.localhost`, `https://tauri.localhost`, `https://ipc.localhost`, `file:`, `data:`,
    `blob:`, `javascript:`);
  - `LoadOutcome` (Linux): uma carga que falhou termina não carregada e a seguinte carrega; uma carga
    interrompida nunca faz a seguinte falhar, nas ordens em que o WebKit pode emiti-la (a falha e o fim dela
    antes do início da seguinte, a falha sem fim próprio, e a seguinte começando antes da falha);
  - a geração: a janela age só enquanto a sua geração é a atual (um sair, ou outra janela, a encerra); as
    travas caem por `Drop` num fechamento descartado sem rodar e num pânico;
  - a janela em construção: um sair durante a construção não a fecha, e a construção, ao entregá-la, vê a
    geração do sair e a destrói; entregue antes do sair, o sair a fecha (`hand_over`, `sign_out_closes`);
  - a janela que nunca vai ao login: o aviso do `on_navigation` dentro do prazo, a janela que some com o
    seu handler, o prazo que passa em silêncio; só a janela atual que nunca foi ao login fecha
    (`went_or_gone`, `stalled`, `SignInWatch::started`);
  - a espera do sair: aceita a resposta do pedido ou de um posterior, recusa a de um anterior (com o modo
    fechado nos dois, a mesma estada), e só a resposta ou o limite a encerram; a página responde o pedido de
    todo estado sem frame, e dois pedidos com a mesma estada dão duas respostas (`unframed.test.ts`);
  - `reframe`: nova estada, relógio congelado, o `Load` esperando na posição, tocando se tocava; nada com o
    modo fechado; o `Pause` do quadro velho sai marcado com a estada velha;
  - `unframe`: um pedido próprio a cada chamada (`unframes`), também com o modo fechado e com um `reframe`
    no meio sem estado publicado; com o modo aberto, uma estada nova (a mesma se chamado de novo); o frame
    fica derrubado (sem `Load`, o ready ignorado) até o `reframe`; com o modo fechado, só segura o próximo
    frame; fechado e reaberto no meio, o pedido é o mesmo;
  - o fio de um comando marcado (`{"session": 3, "command": "pause"}`), e a página que só repassa ao frame os
    comandos da sua estada (`frameBridge.test.ts`);
  - a partida, com uma fila salva, não abre o modo YouTube (a premissa da alavanca no Linux e no Windows).
- **e2e** (build de controle; Linux sob Xvfb e o Mac e o Windows do CI, `tests/e2e/premium.e2e.test.ts`,
  com `LINEA_E2E_PREMIUM=1`), sem YouTube real, contra um servidor local do teste. Como o sair apaga os
  dados do Google e do YouTube do data store do app, ele só roda numa máquina de CI (`CI=true`):
  - `premium state` dá a alavanca lida de volta: `itp-off` aplicada no Mac, `accept-always` no Linux,
    `tracking-basic` no Windows;
  - **o caminho da bandeja**: `premium fakes` aponta o login da bandeja para um falso local (o "Google" em
    `localhost`, o "YouTube" em `127.0.0.1`), e a rota `tray` roda o mesmo handler do menu
    (`window::on_tray_item`) na thread principal, como o evento do menu roda, e responde quando ele volta;
    um handler que não volta em 10 s dá 504, e o e2e falha. Nada de clique sintético. Não houve controle
    negativo do deadlock (o `build` síncrono de antes, chamado pela rota): a prova do caminho novo é a
    resposta e a janela aberta, no CI e na VM do Windows;
  - **sair logo depois de entrar**: `tray sign-in` e, em seguida, `tray sign-out`, antes de a janela
    existir: depois do sair e do fim da construção, nenhuma janela de login, a contagem de janelas igual à do
    começo e nenhuma marca; o sair, sem nada do Google no store, termina sem erro;
  - **sair durante a construção, sem depender de tempo**: `premium sign-in-test --hold-built` segura a
    construção logo depois de o `build()` voltar (a janela registrada, invisível, não entregue). Um segundo
    `tray sign-in` não a mostra; o `tray sign-out` termina e a deixa lá, invisível; solta a trava, a
    construção a destrói sem mostrá-la nem navegar (`signIn.closed: "signed-out-while-built"`). Com o sair
    de antes (que fechava a janela que achasse), o e2e falha nesse ponto: rodado no PC como controle
    negativo;
  - **a janela que nunca vai ao login**: `premium sign-in-test --skip-navigate` a deixa em `about:blank`,
    como um webview que recusa a URL; ela aparece e fecha sozinha depois de `START_LIMIT`
    (`signIn.closed: "no-start"`), sem marca;
  - **entrar**: `tray sign-in` abre a janela de login no falso; um segundo `tray sign-in` não abre outra; a
    janela aparece (`signInVisible`). A
    janela ouvia as cargas antes de ir à página de conta (`listenedBeforeStart`). A página de login tenta um
    comando do app e um de plugin, e as duas recusas são da ACL ("not allowed", com o nome do comando);
    depois vai adiante por `location.replace` enquanto a sua imagem lenta ainda carrega, e a carga
    interrompida não termina o login. A página de chegada grava um cookie em primeira parte; a janela fecha
    sozinha, a marca aparece e a estada do player sobe;
  - **entrar já logado no "Google"** (o caso rápido): o falso grava um cookie de sessão no seu
    `ServiceLogin` e, quando o recebe de volta, responde na hora só com redirecionamentos (`/ServiceLogin` →
    `/signin?redirected=1` → `/`), sem página nem espera; o login termina do mesmo jeito, e a janela ouvia
    antes de navegar. A prova da corrida é a ordem (`listenedBeforeStart`), não o tempo: o CI da rodada 2
    passou com a corrida no código;
  - **o eco**: um iframe de `127.0.0.1` dentro da cadeia `app → http://localhost → iframe` recebe o cookie
    gravado em primeira parte (discrimina o ITP do Mac) e, pelo seu script, grava um cookie de terceiro que
    a requisição seguinte traz de volta (discrimina o `NO_THIRD_PARTY` do Linux). Pelo script, como o embed
    grava os seus: medido no WebKitGTK 2.52, o `NO_THIRD_PARTY` recusa o `document.cookie` de um frame de
    terceiro, mas aceita o cookie do cabeçalho da resposta do próprio frame, que então não discrimina nada.
    Os atributos seguem cada motor: o libsoup 3.4 recusa `SameSite=None` sem `Secure` (e `Secure` em
    `http`), então no WebKit os cookies vão sem `SameSite`; o Chromium toma um cookie sem `SameSite` como
    `Lax`, então no Windows vão com `SameSite=None; Secure` (o `Secure` vale em `127.0.0.1`). No Windows o
    eco não discrimina a alavanca (o `Balanced` restringe por lista de domínios, e `127.0.0.1` não está
    nela): lá a prova da alavanca é a medição da Task 1, e o e2e prova a leitura de volta, a janela e o
    sair. No Mac, medido no CI (macOS 15.8): a política de aceitação de cookies do app é
    `OnlyFromMainDocumentDomain` (lida: `2`), à parte do ITP. Com o ITP desligado, o frame de terceiro lê os
    cookies do seu site e grava os seus desde que o site já tenha cookie: antes do login a gravação é
    recusada (também 500 ms depois, então não é corrida), depois do login passa. Para o Premium é o que
    importa (o login grava os cookies do `youtube.com` em primeira parte), e a alavanca continua uma só; por
    isso, no Mac, a gravação de terceiro é cobrada só depois do login;
  - **o storage do eco**: o eco conta o que acha no seu storage (`had`), grava localStorage e IndexedDB e
    conta o que o motor aceitou (`wrote`). Depois do login (que remonta o frame), ele tem de achar
    exatamente o que gravou antes, e pelo menos o localStorage em todo sistema, para que o sair tenha o que
    apagar. O IndexedDB é achado abrindo o banco sem versão (só é criado se não existe), não pelo
    `indexedDB.databases()`: no WebKit do Mac, num frame de terceiro, esse não listou o banco que estava lá
    (CI, run 50199073793: `databases()` vazio; run 50200523195: o banco aberto, com o seu store);
  - **sair logo depois de fechar o modo**: depois de `player leave`, e depois de `window --hide` (que fecha o
    modo), um `tray sign-out` em seguida espera a página e dá `frame: "gone"`; com a janela escondida, a
    resposta vem em menos de 2 s (o limite do sair é 5 s);
  - **sair**: `tray sign-out` derruba o frame antes de apagar (o instante do frame derrubado vem antes do fim
    da remoção, e o eco velho não faz nenhuma requisição depois de derrubado), apaga os sites do falso (o
    eco volta sem cookie e com o storage vazio) e a marca some; o eco novo só chega depois da remoção.
  - Controle negativo: com as alavancas do Mac e do Linux desligadas (mas lidas como aplicadas), o e2e
    precisa falhar nos dois sistemas; religadas, passar. **Feito no CI (2026-12-17):**
    - com as alavancas: verde nos três (run 50186866059, `950869a`);
    - sem elas (`45011ac`, run 50187930556): o Mac falha ao ler a sessão (eco e imagem sem cookie nenhum,
      antes e depois do login) e o Linux ao gravar como terceiro (`LINEA_THIRD` não volta, antes e depois
      do login; a sessão é lida); o Windows passa, como esperado (o eco não discrimina lá);
    - revertido (`a10e678`, run 50188696435): verde nos três.
- O e2e do player e o da UI continuam passando.
- **Portões:** `bun test` e typecheck; `cargo test -p linea-core`, `cargo test -p linea`, clippy
  `-D warnings`; o guard de release do `ci.yml` (nenhuma rota nem seam de controle no release).

## Critério de pronto

- A alavanca de cada sistema aplicada e lida de volta no CI pelo e2e; o efeito, pelo eco no Mac e no
  Linux e pela medição no Windows.
- Entrar e sair pela bandeja, com a marca e a recarga, provados pelo e2e com o falso.
- `AGENTS.md` ("YouTube player") descreve a alavanca, a janela de login, a marca e as rotas novas.
- O teste ao vivo com a conta do dono fica para depois do PR, com o dono.

## Tasks

### Task 1: Medir o Windows

- [x] `src-tauri/examples/premium_probe.rs` (feature `embed-gate`, como o portão do plano 5): a cadeia exata
  no WebView2, com o cookie falso `LINEA_PROBE` plantado em `.youtube.com` em primeira parte (pelo cookie
  manager), uma sonda em todos os frames que, no frame do YouTube, lê `document.cookie` (só nomes) e tenta
  gravar `LINEA_SET`, e três pernas, cada uma com uma pasta de dados nova: o padrão, `BASIC` e `NONE`.
- [x] Rodar numa máquina Windows 11 com o binário do CI; registrar o resultado aqui e escolher a alavanca do
  Windows: "nenhuma" se o padrão já deixa ler e gravar.

**Resultado (2026-12-17, Windows 11, WebView2 159.0.4402.55, binário `premium_probe.exe` do artefato
`gate-bin-windows` do CI, uma pasta de dados nova por perna, sessão interativa):**

| Perna | Nível lido de volta | Frame do YouTube vê `LINEA_PROBE` | Grava `LINEA_SET` | Cookies visíveis (começo / 8 s) |
|---|---|---|---|---|
| padrão | `2` (`BALANCED`) | não | não | 0 / 0 |
| `BASIC` | `1` | sim | sim | 2 / 2 |
| `NONE` | `0` | sim | sim | 2 / 2 |

O vídeo tocou nas três pernas. A alavanca do Windows é `BASIC`: o menor passo que deixa o frame ver e
gravar os próprios cookies; o `NONE` tiraria também o bloqueio de rastreadores maliciosos, sem ganho.

### Task 2: Peças puras

- [x] `YouTubePlayer::reframe` e testes no core.
- [x] `player::account`: `SignInWatch`, `is_google_or_youtube`, a URL de login, a marca; rótulos da bandeja.

### Task 3: Seams de controle e e2e (antes das alavancas)

- [x] Rotas `premium/state`, `premium/signin`, `premium/signout`, `premium/echo` (só com `control`); a página
  do frame de um build de controle ganha o iframe do eco quando pedido. (Na rodada 2, `premium/signin` e
  `premium/signout` deram lugar a `premium/fakes` e `tray`, que passam pelo handler da bandeja.)
- [x] `tests/e2e/premium.e2e.test.ts` e os passos no `player.yml`; com as alavancas desligadas, o e2e tem de
  falhar no Mac e no Linux.

### Task 4: As alavancas

- [x] macOS, Linux e Windows (`BASIC`, pela Task 1); o CI fica verde.

### Task 5: Entrar e sair pela bandeja

- [x] A janela de login, a marca, a recarga e o sair; o menu refeito a cada troca.

### Task 6: Documentação e guard

- [x] `AGENTS.md`; o grep do guard de release com as strings novas.

### Rodada 2: a revisão do PR #17

- [x] A bandeja: a janela de login nasce fora da thread do evento (o WebView2 trava ao construir um webview
  num handler); a rota de controle `tray` roda o handler da bandeja na thread principal, e o e2e entra e sai
  por ela. Provado na VM do Windows com o binário do CI (abaixo): o caminho da bandeja abre a janela sem
  travar.
- [x] O `SignInWatch`: disparo único; a janela só é fechada e o login só é tomado se ela ainda existe; os
  redirecionamentos pelo `on_navigation` (já logado no Google); nunca numa carga que falhou (Linux pelo
  `load-failed`, Windows pelo `IsSuccess`); os fluxos do Google documentados acima.
- [x] A janela só navega em `https` (e `http` em loopback no build de controle); a lista exata dos scripts
  do Tauri e a recusa da ACL, com o motivo conferido pelo e2e.
- [x] O sair fecha a janela de login, derruba o frame (e espera a página) antes de apagar, e depois recarrega;
  `is_google_or_youtube` pelo último rótulo `google`; no Windows também o storage DOM do perfil
  (`ClearBrowsingData`; o `Storage.clearDataForOrigin` por origem, tentado antes, deixou o storage
  particionado do frame no CI), provado na VM.
- [x] Os comandos marcados com a estada; o estado e os comandos só para a `main`.
- [x] A leitura da alavanca só no build de controle (no release fica o `warn`).
- [x] `premium_probe`: fora do Windows, uma perna inválida sai com código 2; no macOS, a sonda usa um data
  store próprio (`incognito`), nunca o padrão do processo.
- [x] A premissa da alavanca do Linux e do Windows, com o teste da partida e a conferência onde ela é aplicada.

**Medido na VM do Windows (2026-12-17, Windows 11 26100, `linea.exe` com `control` do artefato
`youtube-bin-windows` do CI, commit `c8a58b8`, sessão interativa, com um store do app novo):**

- o app sozinho, sem os falsos: `tray sign-in` respondeu 204 em 309 ms, e a janela "Sign in to YouTube" abriu
  na página de login real do Google ("Sign in to continue to YouTube"); um segundo `tray sign-in` respondeu
  204 em 270 ms sem abrir outra (2 janelas: a `main` e a de login); `tray sign-out` respondeu 204, fechou a
  janela (1 janela) e apagou os dados de 2 sites que a página do Google gravou; `tray quit` encerrou o app;
- o e2e do Premium inteiro (`bun scripts/run-app.ts bun test tests/e2e/premium.e2e.test.ts`): 2 passaram,
  0 falharam. O eco gravou `ls` e `idb`, achou os dois depois do login e nenhum depois de sair; o frame caiu
  112 ms antes do fim da remoção; o login com a sessão do "Google" foi `/ServiceLogin` → `/signin?redirected=1`
  → `/`.

**CI (2026-12-17, `885c047`):** `ci`, `ui`, `embed-gate` e `player` verdes nos três sistemas, com o e2e do
Premium (run 50200523195 do `player`): nos três, o eco achou `ls` e `idb` depois do login e nada depois de
sair, o frame caiu antes do fim da remoção, e o login com a sessão do "Google" passou só por
redirecionamentos.

### Rodada 3: a re-checagem do PR #17

- [x] A corrida dos ouvintes: a janela abre em `about:blank` e, num só `with_webview`, confere a geração,
  ouve as cargas e só então vai ao login; o e2e exige a ordem nos três sistemas.
- [x] Linux: a falha de uma carga vale só para ela (`LoadOutcome`: zerada no início de cada carga e no fim
  que a lê), com a ordem do WebKitGTK medida e testada; o e2e passa por uma carga interrompida.
- [x] A geração por janela e por sair: o sair fecha a janela aberta e a que estava sendo construída se
  destrói; o fim de login de uma janela velha não fecha a nova; as travas caem por `Drop`; nenhuma janela
  abre durante um sair; o e2e passa pela corrida entrar/sair.
- [x] A espera do sair: `unframe` devolve a estada exata, o sair aceita a dela ou uma posterior, sem o atalho
  do `shown`, e espera também com o modo já fechado; a página responde pelo `App.svelte` depois que o DOM
  fica sem frame, com o modo aberto ou fechado, e com a janela escondida.
- [x] O filtro recusa `https` em `localhost` e abaixo dele; os subquadros, o iframe `blob:`/`data:` e o popup,
  registrados acima.
- [x] A tabela dos scripts do Tauri, com o `path/init.js`, o `toggle-devtools.js` do plugin `webview`, o
  `window.ipc` do wry e os condicionais desligados.

**Medido na VM do Windows (2026-12-18, `linea.exe` com `control` do artefato `youtube-bin-windows` do run
50229120401, commit `0f081c6`, sessão interativa, store do app novo):** o e2e do Premium, 2 passaram e 0
falharam. No login com a sessão do "Google" (só redirecionamentos, o caso rápido), a janela já ouvia antes de
navegar (`listenedBeforeStart: true`); a carga interrompida da página de conta veio `ok=false`, com a URL da
home, antes da home carregada; o sair logo depois de entrar não deixou janela nenhuma. (A espera do sair com o modo
já fechado veio depois desse binário e foi provada no CI e sob Xvfb no PC.)

**A página real do Google e o filtro de navegação:** no Windows o `on_navigation` vê só o quadro principal;
no macOS e no Linux vê também os subquadros, e o e2e usa um falso sem subquadros. No Linux (WebKitGTK, sob
Xvfb, com um store novo), `tray sign-in` sem os falsos abriu a página real de login do Google ("Sign in to
continue to YouTube"), e em 20 s o filtro não recusou nenhuma URL (nenhum `warn`). Só a primeira página foi
vista: os passos seguintes do Google (e o macOS) ficam para o teste ao vivo com o dono.

### Rodada 4: a re-checagem do Astra

- [x] A janela em construção é só da construção: nasce invisível, o sair não a fecha (`sign_out_closes`),
  a construção a entrega na thread principal e a destrói se a geração mudou (`hand_over`); um segundo
  "Entrar…" durante a construção não mostra nem foca nada; a janela aparece só depois dos ouvintes. O e2e
  segura a construção depois do `build()` e sai no meio, sem depender de tempo (com o sair antigo, falha).
- [x] A navegação que o webview recusa: o `navigate` do Tauri devolve `Ok`, então a janela observa o início
  da navegação pelo `on_navigation` e fecha sozinha, com `warn`, se em `START_LIMIT` (10 s) não for ao
  login; o e2e imita o webview que recusa (`--skip-navigate`).
- [x] Cada sair é um pedido próprio (`PlayerState::unframes`): dois sair seguidos com o modo fechado, sem
  estado publicado entre eles, dão duas respostas da página.
- [x] O `listening` só existe no build de controle; o comentário do `loaded()` diz o que o
  `run_on_main_thread` e o `destroy()` fazem.
- [x] Linux: o sair sem nada do Google e do YouTube no store não chama o `remove` (achado pelo e2e).
