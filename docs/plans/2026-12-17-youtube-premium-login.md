# Premium sem anúncios: entrar no YouTube dentro do Linea

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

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
determinística) e lida de volta: o valor lido vai para o log e para o `premium state` do build de controle.

| Sistema | Alavanca | Risco |
|---|---|---|
| macOS | `-[WKWebsiteDataStore _setResourceLoadStatisticsEnabled:NO]` no `defaultDataStore`, que é o data store que o wry 0.58 dá à `main` (sem `incognito` nem `data_store_identifier`). Aplicada no `setup`, antes do `build_main`. Lida de volta por `_resourceLoadStatisticsEnabled`. | **API privada.** Sem revisão de App Store (Developer ID). Uma atualização do macOS pode remover o seletor: o app registra `warn` e segue, e o player volta a mostrar anúncio. O ITP sai do webview inteiro, que só carrega a página do app e o YouTube (links novos vão ao navegador). |
| Linux | `webkit_cookie_manager_set_accept_policy(ACCEPT_ALWAYS)` no cookie manager do contexto da `main`, por `with_webview`, logo depois do `build_main` (o frame só existe quando o modo YouTube abre). Lida de volta por `get_accept_policy`. | Baixo: API pública, medida. O cookie de login fica em texto claro em `~/.local/share/app.linea.desktop/cookies` (é o formato do wry). |
| Windows | `ICoreWebView2Profile3::SetPreferredTrackingPreventionLevel(BASIC)` no perfil da `main` (todas as janelas do app o dividem), por `with_webview`, logo depois do `build_main`. Lida de volta por `PreferredTrackingPreventionLevel`. | Baixo: API pública, medida. O `BASIC` ainda bloqueia rastreadores maliciosos conhecidos; sai a restrição de armazenamento das categorias que o `Balanced` inclui (Content, Social). |

**Por que sempre ligada:** a alternativa (ligar só depois de entrar) faria a mesma janela ter duas políticas
de cookie conforme um arquivo de marca, e um player aberto antes de entrar ficaria com a política velha.
Custo: quem não entrou também guarda os cookies de visitante do YouTube, como num navegador.

## Entrar e sair

Pelo menu da bandeja (`src-tauri/src/window.rs`), sem tela nova:

- **"Entrar no YouTube…"** (en: "Sign in to YouTube…") abre a janela `youtube-signin`: um `WebviewWindow`
  comum (com moldura, 480 × 680, centralizada, sempre por cima como a `main`, para não nascer atrás dela), no
  mesmo data store (macOS) ou contexto e perfil (Linux, Windows) da `main`. Ela abre a URL de login do próprio
  YouTube:
  `https://accounts.google.com/ServiceLogin?service=youtube&passive=true&continue=https://www.youtube.com/signin?action_handle_signin=true&app=desktop&next=https://www.youtube.com/`
  (a mesma do teste do dono), com o user agent do webview, sem disfarce.
  - O app só observa a URL de topo, pelos eventos de carregamento da página (`on_page_load`, que o wry dispara
    só para o frame principal nos três sistemas; o `on_navigation` vale também para subframes).
  - **O login terminou** quando a janela, depois de um carregamento de topo em `accounts.google.com`, termina
    de carregar `https://www.youtube.com/` (caminho exatamente `/`). Regra pura, testada
    (`player::account::SignInWatch`).
  - Aí o app fecha a janela, grava a marca (`youtube-signed-in` no diretório de configuração: só o fato, sem
    nenhum dado da conta) e, se o modo YouTube estiver aberto, recarrega o player (abaixo).
  - Um segundo "Entrar…" com a janela aberta só a traz para a frente.
- **"Sair da conta do YouTube"** (en: "Sign out of YouTube") apaga do data store só os dados dos sites do
  Google e do YouTube (`youtube.com`, `youtube-nocookie.com`, `google.<tld>`, com os domínios de país como
  `google.com.br`, onde o login também grava cookie), apaga a marca e recarrega o player se o modo estiver
  aberto. O resto do perfil do app fica.
  - macOS: `fetchDataRecordsOfTypes:` e `removeDataOfTypes:forDataRecords:` com os registros cujo
    `displayName` é desses sites.
  - Linux: `WebsiteDataManager::fetch` e `remove` com os itens cujo `name` é desses sites.
  - Windows: o WebView2 não remove por site os outros tipos de dado; o sair apaga, pelo cookie manager do
    perfil, os cookies cujo domínio é desses sites (o app lê só o domínio de cada cookie, nunca o valor). A
    sessão do login são esses cookies.
- **O item que aparece:** com a marca, "Sair da conta do YouTube"; sem ela, "Entrar no YouTube…". O menu é
  refeito a cada troca.
- **Recarga do player:** `YouTubePlayer::reframe` (linea-core) começa uma nova estada no modo sem fechá-lo: o
  quadro velho pausa, o relógio congela onde estava, `session` sobe e o `Load` do item atual fica esperando o
  quadro novo, na mesma posição, tocando se tocava. A página remonta o iframe pela troca de `session`
  (`{#key stay}`), e o embed novo já vem com os cookies novos. Nada passa pela janela comum: o modo não fecha.

## Política (Developer Policies do YouTube, atualizadas em 2026-11-06)

O app **nunca**:
- lê campo, página, senha ou cookie da janela de login, nem do frame do YouTube;
- copia, exporta ou reinjeta cookie (nada de Keychain nem arquivo próprio: a sessão vive só no data store
  do webview);
- injeta script próprio em `accounts.google.com` ou no frame do YouTube (no release);
- troca o user agent;
- toca em anúncio.

**Custo conhecido do Tauri:** todo `WebviewWindow` recebe no frame principal os scripts de bootstrap do próprio
Tauri (`isTauri`, `__TAURI_INTERNALS__`, o `invoke`), sem opção de desligar no Tauri 2.13
(`manager/webview.rs`, `prepare_pending_webview`). Eles não leem nada da página. Nenhuma capability cobre a
janela `youtube-signin` (a `default` vale só para a `main` e não tem `remote`), então todo `invoke` dela é
negado. O portão 1 do dono foi medido num WKWebView cru, sem esses globais: o login real pela janela do app
fica para o teste ao vivo com o dono.

## Testes

- **Unidade** (`cargo test -p linea`, `cargo test -p linea-core`):
  - os rótulos da bandeja nas duas línguas, e o item de conta conforme a marca;
  - `SignInWatch`: termina só com `accounts.google.com` antes e `www.youtube.com/` carregado depois
    (não `/signin`, não `m.youtube.com`, não sem passar pelo Google, não `http`);
  - os sites apagados no sair (`google.com.br`, `accounts.google.com`, `youtube.com`; não
    `notgoogle.com`, `google.evil.example`, `ytimg.com`);
  - `reframe`: nova estada, relógio congelado, o `Load` esperando na posição, tocando se tocava; nada com o
    modo fechado.
- **e2e** (build de controle; Linux sob Xvfb e o Mac e o Windows do CI, `tests/e2e/premium.e2e.test.ts`,
  com `LINEA_E2E_PREMIUM=1`), sem YouTube real, contra um servidor local do teste. Como o sair apaga os
  dados do Google e do YouTube do data store do app, ele só roda numa máquina de CI (`CI=true`):
  - `premium state` dá a alavanca lida de volta: `itp-off` aplicada no Mac, `accept-always` no Linux,
    `tracking-basic` no Windows;
  - **entrar**: `premium signin` abre a janela de login num falso local (o "Google" em `localhost`, o
    "YouTube" em `127.0.0.1`); a página de chegada grava um cookie em primeira parte; a janela fecha
    sozinha, a marca aparece e a estada do player sobe;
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
  - **sair**: com os sites do falso apagados, o eco não recebe mais cookie, e a marca some.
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
  do frame de um build de controle ganha o iframe do eco quando pedido.
- [x] `tests/e2e/premium.e2e.test.ts` e os passos no `player.yml`; com as alavancas desligadas, o e2e tem de
  falhar no Mac e no Linux.

### Task 4: As alavancas

- [x] macOS, Linux e Windows (`BASIC`, pela Task 1); o CI fica verde.

### Task 5: Entrar e sair pela bandeja

- [x] A janela de login, a marca, a recarga e o sair; o menu refeito a cada troca.

### Task 6: Documentação e guard

- [x] `AGENTS.md`; o grep do guard de release com as strings novas.
