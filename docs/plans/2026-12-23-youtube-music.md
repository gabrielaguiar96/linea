# YouTube Music dentro do Linea: plano

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** abrir o Linea, clicar numa capa e a música tocar, com as recomendações da pessoa, o vídeo limpo e sem parar ao minimizar.

**Architecture:** a página `music.youtube.com` roda num webview filho da janela principal e só recebe ordens do Rust, que lê o estado dela 4 vezes por segundo. O `YouTubePlayer` do `linea-core` continua dono da fila e do relógio; muda quem executa os comandos (a página no lugar do quadro). A tela é toda Svelte.

**Tech Stack:** Tauri 2.13 (`unstable`, para webview filho), Rust 1.100.1, Svelte 5, WKWebView, WebView2, WebKitGTK.

**Spec:** `docs/specs/2026-12-23-youtube-music-design.md` e o protótipo que ela cita.

## Global Constraints
- Nenhuma página do YouTube Music aparece crua; toda falha tem mensagem nossa com uma ação.
- Nunca ler, guardar ou registrar cookie, senha, token, nome, e-mail ou foto da conta. O log não leva título de prateleira nem de música do Início.
- Nunca bloquear, pular ou esconder anúncio.
- A página remota não alcança nenhum comando do Tauri.
- Um dono por decisão; sem cadeia "tenta A, se falhar B".
- Nenhum teste chama o YouTube de verdade, menos o `player-youtube`, que é pedido à mão. Costuras só em build de controle, e a guarda de release do `ci.yml` cobre cada uma.
- Nenhuma janela nem som no computador de uma pessoa sem ela pedir. No Mac em uso, o app de teste roda só com `LINEA_BACKGROUND=1` (transparente, sem foco).
- `prefers-reduced-motion` desliga as animações. Todo texto em pt-BR e en.
- Repo público: sem hostname, IP, conta ou gosto musical de alguém. Fixtures só de buscas que o repo já usa.
- Testes pesados com `on-pc`; `cargo clippy --workspace --all-targets -- -D warnings` limpo.
- O dono aprova no app rodando as telas das Tasks 5, 6 e 7 antes do merge.

## Review Focus
1. **Página de consentimento do Google** (União Europeia) antes do YouTube Music: a pessoa a vê na folha, com o nosso cabeçalho, e continua; nunca uma tela preta. → Task 5.
2. **Rede cai no meio**, ou a página é recarregada pelo sistema por falta de memória: a música para com a nossa mensagem, e a fila e a posição continuam. → Task 3.
3. **"Você ainda está aí?"** do YouTube Music pausa a música: o Linea mostra pausado, e o play dele retoma. → Task 3.
4. **O login expira:** o convite volta e a música continua, agora com anúncio; nenhuma janela abre sozinha. → Task 5.
5. **Clicar em outra capa durante a animação**, ou três vezes seguidas: vale a última, sem capa presa no ar nem duas músicas. → Task 7.

## Mapa de arquivos

| Arquivo | Papel |
|---|---|
| `src-tauri/src/ytmusic/song.js` | dentro da página, puro: o estado da música pedida e o que cada evento faz dele |
| `src-tauri/src/ytmusic/page.js` | dentro da página: lê o player, faz o que `song.js` decide, só o vídeo, pedidos próprios |
| `src-tauri/src/ytmusic/reading.rs` | a leitura da página vira `PlayerReport`, "pedir de novo", carga sumida ou falha |
| `src-tauri/src/ytmusic/mod.rs` | cria e destrói o webview; executa `PlayerCommand`; lê o estado |
| `src-tauri/src/ytmusic/place.rs` | onde a página fica na janela, e quando pode ficar à vista |
| `src-tauri/src/ytmusic/account.rs` | folha de entrar, sair, se há alguém logado |
| `src-tauri/src/ytmusic/home.rs` | pede o Início, guarda o último |
| `crates/linea-core/src/youtube/{home,radio}.rs` | leitura das respostas `browse` e `next` |
| `crates/linea-core/src/player/{queue,source}.rs` | reprodução automática; tocar fora da vista |
| `src/home/*.svelte`, `src/home/*.ts` | Início, prateleira, convite, folha |
| `src/player/coverFlight.ts` | a capa que vira vídeo e volta |
| `tests/media/ytmusic-fake.ts` | YouTube Music falso, local |

---

### Task 1: portão da janela (nada segue sem ele)

Prova, na sonda, o que o protótipo promete e ninguém mediu.

**Files:** Modify `src-tauri/examples/ytm_probe.rs`, `src-tauri/examples/ytm_probe/page.js` (trazidos de `spike/ytmusic-engine`); Create `docs/spikes/ytmusic/results.md`.

- [ ] A janela principal real (transparente, sem bordas, `alwaysOnTop`) com três webviews: a tela do Linea, a página e a folha do Google. Medir em cada sistema, com captura: cantos de 10 px do vídeo e 20 px da folha; nenhum quadro branco ou preto ao aparecer; a barra do topo ainda arrasta; o vídeo acompanha a borda enquanto a janela é redimensionada.
- [ ] A troca: capa parada no lugar → primeiro quadro do vídeo no mesmo retângulo, sem pulo maior que 1 px nem quadro vazio (30 capturas em volta da troca).
- [ ] Uma faixa só de áudio (`MUSIC_VIDEO_TYPE_ATV`): como a página diz que não há clipe.
- [ ] Windows numa máquina com IP residencial: todas as linhas da seção 3 da spec. macOS de novo, com o vídeo na camada do topo.
- [ ] Memória da página: parada, tocando e minimizada por 10 minutos. Tempo de abrir até o Início e do clique até o som, 5 vezes cada.
- [ ] Início deslogado: as prateleiras vêm com capa e id que toca.
- [ ] **A próxima música com a janela minimizada, e com ela tapada por outra**, nos três sistemas: a música acaba, o Linea manda outra e ela toca sem ninguém mexer, 5 trocas em 10 minutos cada. (No macOS, com a janela escondida, a primeira só começou depois de um `playVideo`.)
- [ ] Um vídeo bloqueado, um removido e um privado: o que a página diz (`errorCode`, estado, mensagem) e em quanto tempo. É o que alimenta as marcas da fila.
- [ ] O Início da conta pelo que a própria página recebe (a resposta do `fetch` dela e os dados das prateleiras), sem recarregar a página nem parar a música: como pedir de novo e como vem a continuação.
- [ ] Abrir um álbum, uma playlist e um mix pela página e ler as faixas da resposta que ela recebe.
- [ ] A folha do Google abre e aceita login no Linux e no Windows (o login em si é do dono, quando ele quiser).
- [ ] Escrever `results.md`. **Se algum item falhar num sistema, parar e levar ao dono com a alternativa**; não seguir com meia solução. Commit.

### Task 2: a fila que não acaba e as respostas do YouTube Music (`linea-core`)

**Files:** Create `crates/linea-core/src/youtube/{home,radio}.rs`; Modify `youtube/{mod,tests}.rs`, `player/{mod,queue,source,tests}.rs`, `scripts/fixtures/capture-youtube-music.sh`.

**Interfaces — Produces:**
- `HomeShelf { title: String, items: Vec<HomeItem> }`; `HomeItem { opens: Opens, title, detail, thumbnail_url }`; `Opens { Video { video_id, kind: ResultKind } | Collection { id: String } }` (álbum, playlist e mix)
- `youtube::home::shelves(answer: &Value) -> Result<Vec<HomeShelf>, SearchError>`
- `youtube::radio::songs(answer: &Value, seed: Option<&str>) -> Result<Vec<SearchResult>, SearchError>`: a rádio (sem a semente) e as faixas de um álbum, playlist ou mix (`None`)
- `Queue` ganha `automatic: usize` (os últimos N itens são automáticos) e `autoplay: bool` (ausente no arquivo: `true`).
- `PlayerState` ganha `autoplay: bool`, `automatic: usize`, `radio: RadioStatus` (`idle | loading | empty | failed`) e `ad: bool`.
- `YouTubePlayer::{play_all(items: Vec<QueueItem>) -> PlayerState, set_autoplay(on: bool) -> PlayerState, take_radio_request() -> Option<RadioRequest { id: u64, seed: String }>, radio(id: u64, answer: Result<Vec<QueueItem>, ()>)}`
- `RADIO_LOW = 5`, `RADIO_BATCH = 25`, `RADIO_RETRY_MS = 30_000`, `MARKS_IN_A_ROW = 5`, `HISTORY_MAX = 200`

**Regras da fila** (`b = len - automatic`):
- `add` sem `next` entra em `b`; com `next`, logo depois da atual; com `play`, as automáticas que esperavam saem.
- `play_all`: a primeira toca, as outras entram logo depois dela como escolhidas, na ordem; as automáticas que esperavam saem. Lista vazia não muda nada.
- Tocar o item `i`: automáticas são só as depois de `i`. Mover para antes de `b` torna escolhida; para depois, automática. A atual nunca conta. `Clear` mantém `autoplay`.
- Pede quando: `autoplay`, fila com item, modo aberto e menos de `RADIO_LOW` automáticas. Semente: sempre o último item da fila. Entram até `RADIO_BATCH`, sem ids já na fila.
- Resposta cuja semente não é mais o último item: descartada, sem mexer no `loading` do pedido novo. Falha: de novo em `RADIO_RETRY_MS`. Nada novo: não repete para a mesma semente.
- Rádio que chega com o status `ended`: a primeira automática toca.
- `MARKS_IN_A_ROW` itens marcados sem nenhum PLAYING entre eles: `Failed { reason: "unplayable-run" }`, sem avançar nem pedir. Uma ação da pessoa zera.
- `HISTORY_MAX` itens antes da atual, cortados só ao carregar `queue.json`.
- **Minimizada toca.** Em `source.rs`, um teste para cada ponto que hoje depende de `visible()`: `set_window` minimizada não manda `Pause` nem tira o `play` do `Load` que espera; `advance()`, `Next` e `Previous` carregam tocando; `send(Load { play: true })` e `send(Play)` não chamam `open()` (a janela não pula na frente); `report()` não manda `Pause` num PLAYING minimizado; `unstarted_since` conta também minimizada.
- **Ir ao Início** com música tocando não pausa.
- **Fechar (X) para,** como hoje: `hide()` manda `Stop` e guarda a posição.
- Com `ad`, o relógio fica parado na posição da música.

- [ ] Fixtures: Início deslogado, rádio e um álbum, pelo script de captura, reduzidos e sem dado de visitante. O formato do Início da conta é escrito à mão com títulos inventados, nunca capturado.
- [ ] Um teste por regra acima, com o relógio falso de `player/tests.rs`; `queue.json` antigo sem os campos novos; `automatic` maior que o possível é cortado. `shelves`: artista e podcast saem; a prateleira que ficou vazia sai; formato desconhecido é `Changed`; resposta vazia é `Ok(vec![])`. Ver falhar.
- [ ] Implementar. `on-pc cargo test -p linea-core`: PASS. Commit.

### Task 3: a página como motor

**Files:** Create `src-tauri/src/ytmusic/{mod,place,reading}.rs`, `{song,page}.js`, `{song,page}.test.ts`, `tests/media/ytmusic-fake.ts`; Modify `src-tauri/Cargo.toml` (`tauri/unstable`), `player/window.rs` (`build_main` passa a criar a janela com webviews filhos), `app_state.rs` (`player_sink`), `control/server.rs`, `src-tauri/capabilities/*`.

**Interfaces — Consumes:** `PlayerCommand`, `PlayerReport`, `YouTubePlayer`. **Produces:**
- `ytmusic::Engine::{start(&AppHandle) -> Engine, command(&self, PlayerCommand), ask(&self, &str) -> impl Future<Output = Option<Value>>, place(&self, Option<Rect>)}`; `None` em `place` tira a página da vista sem pausar.
- `song.js` + `page.js`, injetados juntos (`SCRIPT` em `mod.rs`): `window.__linea.{snapshot, load(id, play, startMs, loadId), again(loadId), play, pause, seek(ms), stop, only(on, radius), home(again), more, radio(id), open(collectionId), answers(n)}`.
- `reading::Reader::read(&Snapshot, load_id, now_ms) -> Reading { report, again, gone, failure }`.
- Costura `LINEA_YTMUSIC_URL` (só build de controle): a origem da página.
- Estados de falha, cada um com a mensagem e a ação **Tentar de novo** (pt-BR e en), que volta à mesma música e posição:

| Motivo | Quando | Mensagem |
|---|---|---|
| `ytmusic-offline` | sem rede (2 s; a música segue sozinha quando a rede volta), ou a música não chega em 20 s, duas vezes seguidas, ou nada vem do endereço da página ao abrir, duas vezes seguidas (uns 6 s: no Linux e no Windows a página de erro do navegador; no Mac, que não tem uma, o WebKit diz que parou sem endereço) | "Sem conexão com o YouTube Music" |
| `ytmusic-changed` | a página não tem o player esperado (40 s), ou a música não começa (uns 19 s) nem é a pedida depois de 5 pedidos | "O YouTube Music não respondeu como esperado" |
| `ytmusic-refused` | o YouTube diz que a música está boa e recusa o áudio dela 5 vezes seguidas (`ump.spsrejectfailure`) | "O YouTube recusou a música agora" |
| `ytmusic-crashed` | com a música querida, a página morreu ou não respondeu por 20 s, e a que veio no lugar também, sem a música tocar por 5 s; ou recarregou 5 vezes seguidas sem a música tocar por 5 s | "O YouTube Music parou de responder" |

| `ytmusic-consent` | o YouTube pede o consentimento da pessoa antes de abrir a página (na União Europeia, sem conta) | "O YouTube Music tem uma pergunta para você", com **Responder** no lugar de "Tentar de novo" |

  Nenhum deles marca a música como ruim nem anda a fila.

**O que o portão (Task 1) mudou aqui.** Medidas e receita: `docs/spikes/ytmusic/results.md`. Valem mais que o texto original onde divergem:
- **Contrato da fila (Task 2):** todo relatório leva `load_id` e `ends` (u64). `ends` só sobe na mudança para o fim, e o fim de um anúncio não conta. Sem `load_id` o relatório é descartado. O motor precisa de um sinal próprio de que a página pegou a carga nova: o id não basta (mesma música de novo, A→B→A rápido).
- **A fila é do Linea, com conta também.** A página logada toca a próxima da fila **dela** ao fim da música. Do fim até o próximo `load`, todo estado 1 ou 3 leva `stopVideo()`, não só o primeiro. O falso tem de avançar sozinho, com o atraso medido (0,6 s para carregar, mais 0,6 s para tocar), e o teste exige zero som.
- **A música pedida é conferida até andar.** A página logada repõe a última da conta 1,6 a 3,7 s depois de abrir. Outro id, ou o mesmo parado em -1 por mais de 0,6 s, é pedir de novo. É o mesmo `load_id`, e não conta como falha da música. Parada em -1 é também o que uma carga lenta parece no caminho, e pedir de novo a recomeça do zero: num computador ocupado, cinco pedidos seguidos a cortaram antes de tocar. Por isso cada pedido por ela ganha o dobro do tempo do anterior (0,6 a 4,8 s; desiste em uns 19 s).
- **Todo `load` e todo `play` saem do Rust** (`eval` conta como gesto da pessoa; um timer da página dá `NotAllowedError` no macOS).
- **Anúncio:** pela classe `ad-showing`; o relógio é `getCurrentTime()`, nunca `video.currentTime`. O estado continua 1 no anúncio depois da música.
- **Erros:** decidir por `playabilityStatus.status`, nunca pelo texto, que vem na língua da conta. `ump.spsrejectfailure` é carregar de novo, até 5 vezes, sem marcar a música como ruim.
- **Quem diz que a música não começou é a página** (`gaveUp`, lido por `reading.rs`): vira falha em todo caso, com ou sem anúncio, antes ou depois de já ter tocado. O core não ganha outra regra para isso.
- **De quem é um anúncio** (`whose`, em `song.js`): quem diz é a resposta do player (`getPlayerResponse().videoDetails.videoId`), que durante o anúncio visto nomeia sempre a música dele. Da música pedida, ou sem como saber, o anúncio é intocável: nem pausa, nem `seek`, nem um novo pedido do Linea o cortam. Só para, junto com a música, o que é da página: a resposta nomeia outro vídeo, ou uma lista está sendo aberta. Parar, ou carregar outra música, troca a música e o anúncio vai com ela. Pausar durante o anúncio pausa o anúncio, e a música não começa sozinha depois dele. Medido no real (24/12, Linux, sem conta): antes da música e depois dela, também dois seguidos, o anúncio tem o id da música e `ad-showing` desde antes do primeiro byte. Depois da música a posição fica no fim e a próxima só começa quando ele acaba (um tinha 3 min 52 s). Nenhum apareceu com id próprio.
- **De quem é uma resposta da página diz ela mesma**: o nome da lista (`playlistPanelRenderer.playlistId`), o endereço da aba do Início (`FEmusic_home`). O pedido da página nunca é lido nem tocado, e a resposta que ninguém espera nem é copiada. Uma lista que o YouTube Music não tem responde sem nome nenhum: `open` falha em 10 s, e sem rede `open` e `home(true)` também.
- **Documento novo sem a música** (o sistema recarrega a página por falta de memória): `Reading::gone`. O motor injeta o script, reaplica `only` e manda `load` de novo da posição salva, com um `load_id` novo, dado pelo core: o documento novo conta os fins da música do zero, e com o `load_id` antigo o fim seguinte passaria por repetido. O `load_id` passado a `read` é o que valia quando a leitura foi **pedida**: uma leitura em voo durante um `load` não pode parecer carga sumida.
- **Fora da vista é fora da janela, com o tamanho que tinha, nunca escondida** (`hide`). Medido no YouTube Music real: com `document.hidden` a página não pede as próximas prateleiras do Início, e `more()` falha em 10 s; visível, responde em 0,5 s, com o vídeo por cima também.
- **Pausada, silêncio não é falha** (achado do dono, 24/12: 24 min pausada e fora de vista, e a tela virou erro). O sistema para ou encerra o processo de uma página que não faz nada. Sem música querida tocando (`Wants::plays`), a página muda ou morta não diz nada à pessoa: a música fica pausada onde está. Play, `seek`, outra música, a janela de volta à vista ou o modo aberto perguntam de novo; sem resposta em 5 s, ou já sem processo, a página abre de novo calada com a mesma música e posição, e só é erro se a pessoa quer tocar e a volta falha. O tempo em que o computador dormiu não conta.
- **"Você ainda está aí?" é respondido pelo play do Linea.** Medido no real: a caixa vem depois de 41,2 min sem ninguém mexer **na página** (`lactThresholdMs`; o que se faz no Linea não conta) e pausa. `playVideo` retoma aquela música, mas a caixa fica aberta e **toda música seguinte pausa de novo em 0,6 s**. Só o botão da própria caixa encerra. O play, ou outra música escolhida no Linea, aperta esse botão; o Linea nunca responde sozinho. O aperto tem de ter `mousedown`: é ele que zera a contagem da página (`_lact`). Medido no real numa hora de música: só com `click()` a caixa fecha, e cada música seguinte pausa de novo.
- **A página pergunta antes de sair** (`beforeunload`). Medido no real, no Linux: num `location.reload()`, o navegador abre a caixa dele, e a página trava até alguém responder. `page.js` ouve primeiro e o evento não segue.
- **Os dados do site ficam com os do app.** Um app com `LINEA_CONFIG_DIR` próprio, como o de todo script, tem os seus e nunca alcança os da pessoa (`storage.rs`). No macOS, que não aceita pasta, a página não guarda nada, e disso o WebKit não conta nada ao sistema: o teste do que o sistema mostra dá a ela um armazém próprio (`LINEA_YTMUSIC_STORED=1`), só nas máquinas do CI.
- **Uma tabela decide tudo que se faz com a página** (`what`, em `driver.rs`): o estado dela × o que aconteceu, com a matriz inteira num teste. Três regras saem dela. (1) Nada se diz a uma página sem player: o pedido fica guardado e, quando ela fica pronta, o core manda a música com a posição e a intenção daquela hora. O YouTube real leva até 26 s para ter player, e o falso agora também demora (`playerAtMs`). (2) Só dorme a página que calou **em pausa**; a que calou tocando tem 20 s e é trocada (abaixo). (3) Documento novo tem limite: 4 seguidos sem 5 s de música, e a conta zera quando a música toca ou a pessoa pede de novo.
- **Quem pediu música não aperta play porque o computador engasgou** (24/12). A página que trava ou morre com a música querida é trocada sozinha, no mesmo ponto, com "Carregando" na tela; a música que não chega em 20 s, com rede, é pedida mais uma vez. É uma vez só: volta a valer depois de 5 s de música ou de um pedido da pessoa, como a conta dos documentos. Sem rede a tela diz na hora, e a música segue sozinha quando a rede volta. **O prazo é 20 s**, medido no YouTube real com a memória do app apertada: a página ficou até 6,3 s sem responder com o som andando, e trocar cortaria esse som; num aperto maior foram 37 s, já sem som. Falta de CPU não a cala: com 15% de um núcleo respondeu em até 1 s.
- **Duas perguntas, cada uma respondida num lugar** (`due` e `Driver::wanted`), a partir de `Wants`: alguma coisa é devida pela página agora (tocar, carregar, ficar pronta)? e alguém a quer? A primeira diz se silêncio é falha e se a falha é dita; a segunda, se ela é lida, reaberta ou só fechada. Um teste passa por todos os pares de estado, evento e vontade: ninguém fica esperando sem resposta, e nenhuma página abre sem ninguém querer. Do Google só se espera `accounts.google.com`, que volta sozinho; `consent.youtube.com`, para onde ele também desvia (medido), espera a pessoa (abaixo).
- **Quem não usa o YouTube Music não paga por ele.** O motor só acorda a cada 250 ms (`Driver::listens`) enquanto a página abre, alguém espera por ela, ou há música com o modo aberto, também minimizado ou fora da vista. Nos outros casos não há laço nenhum: o core avisa quando passa a esperar (`whose_wait_is_told_to`).
- **O consentimento do YouTube é da pessoa** (29/12). Na União Europeia, sem conta, `music.youtube.com` manda para `consent.youtube.com` e não volta sem resposta: escondida, a página falhava em 40 s, para sempre. Agora ela aparece na folha da entrada na conta, com título próprio, e o Linea nunca responde por ninguém. Abre sozinha só para quem pediu o que só o YouTube Music dá: uma música querida tocando, uma lista escolhida, o botão do Início. O Início que só abriu, a busca que prepara a página e a música pausada da última vez dizem que há a pergunta, com **Responder**; quem segue outro player nem abre a página. Respondida (aceitar e recusar valem igual), a folha fecha, a página abre de novo e a música que esperava toca. Uma resposta que não fica guardada é falha dita na folha, nunca a mesma pergunta em círculo.
- **`accounts.*` do Google nunca abre o navegador**: ninguém clicou. A tela fica em "Carregando" e, se a página não volta em 40 s, falha como `ytmusic-changed`, com "Tentar de novo". A entrada na conta é da Task 5.
- **O que a página diz tem teto**: números finitos, em `reading.rs` e `place.rs`; títulos com 300 caracteres; 64 KB por leitura e 2 MB por resposta (a maior medida, um Início, teve 55 KB), lidos fora da thread principal; 1000 músicas por lista.
- **À vista:** o primeiro quadro é estado 1, id certo, sem `ad-showing` e `totalVideoFrames` maior que antes; depois dele a capa atrás some. Player em `opacity: 0.001` até lá, nunca 0. Nada depende de `requestAnimationFrame` da página.
- **Por sistema:** cantos por CSS no macOS e no Windows, recorte nativo no Linux; no Linux, `draw` em superfície própria e só a página do YouTube sem aceleração. No Windows, ignorar o `Resized` de 160 × 28 ao minimizar.
- **O áudio da página ajusta a letra** (`audio.js` copia, `audio.rs` decide, `driver.rs` diz quando; o contrato é `crates/linea-sync/src/page.rs`). Em toda música do Linea, junto com o yt-dlp; de outros players, nunca. Os bytes saem por `eval`, em base64, até 256 KB a cada 250 ms, só enquanto a sessão tem lugar para eles; antes de ela pedir, a página guarda até 4 MB, e o que passa disso encerra aquele stream, sem buraco. A pergunta diz de que byte em diante (`audio(load, n, at, …)`), e só então a página larga o que vem antes: uma resposta perdida é pedida de novo, igual, e não deixa buraco. Medido no YouTube Music real (24/12, Linux, sem conta), a letra ajustada só com a página:
  - `SourceBuffer.mode` é "segments", em WebM/Opus. O áudio acaba 8 ms antes do que o player diz durar (213.053 e 213.061 ms). A duração pedida à sessão é a da lista do YouTube Music, que nos dois clipes medidos arredonda para cima (214.000 e 244.000): faltam 947 e 27 ms. O arredondamento sozinho chega perto de 1 s, e com os 8 ms passaria de 1 s: por isso a tolerância é de 1,5 s (`LENGTH_MS`, em `supply.rs`).
  - Um anúncio antes da música (até 4 min 30 s sem conta, que ninguém pula) não entra: o áudio começa com ela.
  - Nada é carregado antes da hora. Em 4 fins de música (com a rádio do Linea, e com a fila da página cheia, 50 músicas) e 5 anúncios, cada `MediaSource` nasceu quando a sua vez chegou: nenhuma da próxima música com o id da atual, nem da música durante o anúncio dela, e um `<video>` só. Por isso basta decidir de quem é um `SourceBuffer` quando ele nasce (`showing`, em `audio.js`). **Com conta não foi medido**, e é lá que a página anda sozinha na fila dela.
  - Desde 27/12 a próxima da fila é preparada antes (`prepare`, em `page.js`): pelo código do player, a preparação cria outro player interno, guardado pelo id, sem mexer no que toca. A regra acima continua valendo: um `MediaSource` só aceita `SourceBuffer` depois de aberto, só abre preso a um `<video>`, e o único da página é de quem toca; ele abre num evento, depois que o `loadVideoById` já trocou o id. Isso vem do padrão e do código; no YouTube real **falta medir**.
  - Custo: na página, nada que se meça (33,0% de um núcleo com a transferência, 32,8% sem; perto de 390 MB nos dois). No Linea, 12,1% contra 10,4% e uns 13 MB a mais, que voltam no fim, com o ajuste inteiro na conta.
  - Pausada, a página carrega até uns 30 s de música e para; a letra que ainda não ajustou ajusta segundos depois do play. Minimizada (`document.hidden`) e fora da vista (fora da janela), continua tudo. Só no Linux: no Mac o caminho está provado com o falso, à vista, e minimizada lá, como tudo no Windows, falta medir.
  - Se a música soa por 5 s, sem anúncio nem pausa, e a página não criou nenhuma fonte de áudio para ela, ninguém espera mais pela página: sem download, a letra fica como veio e a tela diz isso, em vez de "Sincronizando" até o fim. No YouTube real nunca foi visto.
  - Uma falha da página não solta quem ouve: a mesma música, tentada de novo, é a mesma sessão, e ninguém pediria o áudio outra vez.
- **O artista chega depois** só no player do Linea (`artist_wait`, em `playback/hub.rs`): é o único que espera por ele antes de dizer que não há letra. Nos outros players a falta é dita na hora.
- **Player do sistema:** o Linea toma o lugar de "tocando agora"; os três leitores ignoram o próprio Linea.

- [ ] Testes de `song.js`: a tabela de cada estado com cada evento, os atrasados da carga anterior inclusive.
- [ ] Testes de `page.js` num DOM falso: `only(true)` deixa só o vídeo na camada do topo; com anúncio, a interface dele fica visível; fim da música chama `stopVideo` e nunca avança; `snapshot` não tem nenhum campo de conta além de `signedIn: boolean`.
- [ ] **Nada toca antes de um `load` do Linea.** A página logada chega com a última fila; um PLAYING de outro id é pausado e não vira `PlayerReport`. Teste com o falso retomando sozinho.
- [ ] Testes de `place.rs`: à vista só na tela de tocar, com o vídeo isolado **e** um quadro novo desde o `load`; sem clipe, fora da vista; **com anúncio, sempre à vista na tela de tocar, com ou sem clipe**; no Início só o anúncio aparece, e com a folha aberta nada (a tela não dá lugar: `docs/plans/2026-12-24-modos-da-janela.md`); o retângulo pedido pela tela vale na escala do monitor.
- [ ] Implementar: leitura a cada 250 ms vira `PlayerReport`; 80 leituras (20 s) sem resposta, ou o fim do processo da página, trocam a página uma vez e depois viram `ytmusic-crashed`; tocar recria a página e volta à posição salva. A página sem o player esperado é `ytmusic-changed`.
- [ ] A janela `main` passa a ter vários webviews: conferir cada `get_webview_window("main")` do app, e as capabilities passam de `windows` para `webviews`, para a página remota não herdar as da tela.
- [ ] Fora da vista no Início, com a janela aberta, `document.hidden` é falso nos três sistemas e `more()` responde (e2e).
- [ ] A página só navega em `music.youtube.com`; outro endereço vai para o navegador da pessoa, menos os da Task 5. Um `invoke` feito por ela é recusado (teste, como o do PR #17).
- [ ] No macOS o identificador é o do Safari com a versão do sistema; nos outros, o padrão.
- [ ] e2e com o falso, nos três sistemas: toca; troca; pausa; volta à posição; continua minimizado (30 s, relógio ± 1 s) e troca de música minimizado; o X para; anúncio; "ainda está aí?"; rede fora; página morta; a fila acaba e a rádio segue.
- [ ] **Memória fora da vista.** No portão ela cresceu no macOS (até 163 MB em 10 min) e no Linux tapado, com causa não investigada. Medir o motor de verdade por 1 hora escondido, uma leitura por minuto, no Linux e no macOS. Se não estabilizar, achar a causa antes de fechar a task.
- [ ] **Com conta, obrigatório antes de fechar a 3b:** abrir "Músicas Curtidas" e uma playlist privada e conferir se a resposta (`playlistPanelRenderer.playlistId`) traz o id pedido. Só foi medido sem conta (álbum, mix, rádio e playlist pública). Se vier outro nome (`VLLM` em vez de `LM`, por exemplo), `open` falha em 10 s e a regra de `page.js` tem de aceitar esse nome.
- [ ] Medir no YouTube real: recarregar a mesma música tocando; o tempo entre `Pause` e o fim dos relatórios de tocando (a fila supõe menos de 1 s); e segurar a fila da página no Linux e no Windows, onde só foi compilado ou nem isso.
- [ ] A sessão de mídia que a página publica não vira "outro player" nos três leitores do sistema. PASS. Commit.

### Task 4: o Início por trás

**Files:** Create `src-tauri/src/ytmusic/home.rs`; Modify `player/commands.rs`, `control/{mod,server}.rs`, `tools/linea-ctl.ts`, `src/lib/state.ts`.

**Regra:** com a pessoa logada, o Início só vale com `logged_in: 1` na resposta. Uma resposta deslogada nesse caso é falha, nunca mostrada como se fosse dela.

**Produces:** comando `music_open(collection_id: String) -> Result<PlayerState, String>` (lê as faixas e chama `play_all`); comando `music_home() -> HomeState { shelves: Vec<HomeShelf>, signed_in: bool, fresh: bool, more: bool, error: Option<String> }`, comando `music_home_more()` e evento `music-home`; `linea-ctl home`, `linea-ctl player autoplay on|off`; `home.json` na pasta de cache.

- [ ] Testes: o guardado sai na hora com `fresh: false` e depois o novo; mudar `signed_in` joga o guardado fora; falha mantém o guardado e diz o erro; o log não tem título nenhum. Pede de novo ao abrir o Início se o último tem mais de 30 min.
- [ ] Com a conta, o pedido pode ficar sem resposta nos primeiros segundos da página (medido): limite de 3 s e o mesmo pedido outra vez, até 5; só então é falha. O primeiro Início vem embutido na página, não numa chamada.
- [ ] **As próximas prateleiras** (`music_home_more`, ao chegar perto do fim do Início): `__linea.more()` traz a parte seguinte sem parar a música, e a resposta diz em `more` se ainda há outra. Mesmos filtros e mesmo limite de 10 s de `home`. Medido: de 2 em 2 ou 3 prateleiras, em cerca de 0,5 s, até 11. Um Início novo começa a contagem de novo; `home.json` guarda só a primeira parte.
- [ ] Playlist de pessoa chega sem a segunda linha: ali o YouTube Music escreve o dono, que pode ser a conta. O cartão é desenhado só com o título.
- [ ] Os endereços de imagem passam pela regra de `artwork/data_url.rs`: só `i.ytimg.com`, `yt3.googleusercontent.com` e `lh3.googleusercontent.com`, nunca em disco.
- [ ] Implementar; e2e com o falso. PASS. Commit.

### Task 5: entrar e sair

**Files:** Create `src-tauri/src/ytmusic/account.rs`, `src/home/SignInSheet.svelte`, `src/home/Invite.svelte`; Modify `src-tauri/src/window.rs` (bandeja). Reusar do PR #17 (`player/premium.rs`): o filtro de navegação e a limpeza dos dados por sistema, com os testes.

**Produces:** comandos `music_sign_in()`, `music_sign_in_cancel()`, `music_sign_out()`; estado `SignIn { closed | opening | open | failed }`.

- [ ] A folha é mais alta que a do protótipo (decisão do dono, 2026-12-23): a área da página do Google tem pelo menos 420 px, para "Avançar" aparecer sem rolar, e a janela cresce se precisar. A página para 20 px antes do fim, sobre um rodapé nosso, que arredonda. Cabeçalho e rodapé seguem o modo claro ou escuro da página do Google. Cabeçalho nosso com **Cancelar** e "Entrar no YouTube Music"; enquanto carrega (2,4 a 14,6 s medidos), o esqueleto do protótipo, nunca branco vazio. Esc e o clique fora cancelam.
- [ ] Vai direto ao login do Google, com volta para `music.youtube.com`. Abre só páginas do Google necessárias ao login e a de consentimento. Fecha sozinha quando a página diz que há alguém logado; aí a página do motor recarrega sem perder a música nem a posição, e o Início novo entra.
- [ ] Sair (bandeja e menu do Início) apaga os dados do site e o `home.json`; a música em curso para.
- [ ] Testes: consentimento, cancelar, sem rede, login que expira, entrar com música tocando, sair com música tocando; o log não tem endereço com parâmetros.
- [ ] Aviso a quem usava o login do PR #17: nenhum, porque ele nunca foi publicado. PASS. Commit. **O dono aprova no app.**

### Task 6: a tela de Início

**Files:** Create `src/home/{Home,Shelf,Card}.svelte`, `src/home/home.ts`, `home.test.ts`; Modify `src/App.svelte`, `src/lib/{surface,i18n,fixtures}.ts`, `scripts/snapshots/*`.

**Produces:** superfície `home` em `surfaceFor`.

**Sem saudação (dono, 2026-12-25, sobre desenho):** o Início não tem título; as prateleiras começam logo abaixo da barra, e o "…" da conta é o último botão dela, só no Início e só com conta. Uma prateleira em que nenhum cartão tem segunda linha não guarda lugar para ela.

**O que a pessoa vê não se troca (2026-12-25):** com um Início na tela, o novo é guardado e vale na próxima vez que ele aparece (a casinha, a próxima abertura); o que vem depois soma embaixo, sem repetir prateleira. O guardado com mais de 12 h dá lugar ao novo de uma vez, com um esmaecimento curto, se ninguém mexeu nele ainda. Entrar ou sair da conta troca na hora. Uma capa entra com esmaecimento sobre o lugar dela.

**O fundo do Início (dono, 2026-12-25):** é a capa da música que toca, ou da última que ficou na fila; sem música, a primeira capa que o Início mostra. Não segue o ponteiro nem o foco. De uma capa para a outra há uma passagem de meio segundo, que começa quando a nova já foi lida.

- [ ] `surfaceFor`: ao abrir o app sem nada tocando → `home`; algo tocando → como hoje; outro player parou → a tela compacta de hoje, com "Ouvir no Linea", que leva ao `home`; a casinha leva ao `home`, e a capa pequena da música atual volta para a letra.
- [ ] No Início, com música tocando, a barra de baixo mostra capa, título, artista, progresso e controles.
- [ ] Clicar num álbum, playlist ou mix toca a lista; enquanto as faixas não chegam, a capa mostra que está abrindo. Lista que não abre: "Não deu para abrir esta lista" e **Tentar de novo**.
- [ ] Medidas do protótipo: janela 712 × 470 ao abrir; 4 capas por linha, 3 abaixo de 600 px e 2 abaixo de 440 px; capas de 9 px de raio, espaço de 16 px; a segunda prateleira aparece cortada, dizendo que há mais.
- [ ] A busca é a do redesenho, no mesmo campo: digitar troca as prateleiras pelos resultados.
- [ ] Carregando pela primeira vez: esqueleto com o mesmo formato, sem texto. Falha sem nada guardado: "O YouTube Music não abriu" (ou, sem rede, "Sem conexão com o YouTube Music") e **Tentar de novo**. Capa que não carrega: a capa vazia do redesenho.
- [ ] Teclado: setas andam entre as capas, Enter toca, foco visível. Leitor de tela: "Tocar <música>, de <artista>".
- [ ] Galeria: Início sem login, com login, guardado, carregando, falha; 440, 712, 960 e 1280 de largura; claro e escuro; a medida de faixa vazia do redesenho vale aqui. PASS. Commit. **O dono aprova no app.**

### Task 7: a capa que vira vídeo, e a fila

**Files:** Create `src/player/coverFlight.ts`, `coverFlight.test.ts`; Modify `src/player/{YouTubeSurface,PlayerChrome,QueuePanel}.svelte`, `layout.ts`, `fit.ts`.

**Produces:** `coverFlight(from: DOMRect, to: Rect): { play, back, cancel }`.

- [ ] 620 ms, `cubic-bezier(.22, 1, .36, 1)`, da capa clicada ao lugar do vídeo, junto com a altura da janela. A capa fica no lugar até `place` pôr o vídeo à vista; o vídeo entra por cima dela em 200 ms. Voltar faz o caminho inverso; se a capa já não está na tela, só esmaece.
- [ ] Testes: o último clique vence; voltar no meio inverte de onde está; `prefers-reduced-motion` troca direto; a janela presa pelo sistema (Wayland) não deixa a capa fora do lugar.
- [ ] Sem clipe, a capa fica quadrada no centro do lugar do vídeo, com o fundo da cor dela. Com anúncio, "Anúncio" no lugar do artista e a letra esmaecida.
- [ ] **Botão Música | Vídeo** (spec, "Clipe ou capa"; decisão do dono, 2026-12-24). No core, o item da fila guarda o par (`videoId`, duração e o mapa de tempo, se vier) e a troca muda o vídeo do item atual, não a fila: nada de item novo, nem de novo pedido de rádio. A escolha fica nas preferências. Testes: ida e volta no mesmo ponto; posição limitada à duração do par; sem par, sem botão; a próxima faixa segue a última escolha.
  - **Medido em 2026-12-24, sem conta: o par não vem.** `next` com a rádio de uma faixa que tem clipe, pedido de fora e de dentro da página real com o `INNERTUBE_CONTEXT` dela: 50 `playlistPanelVideoRenderer`, nenhum `playlistPanelVideoWrapperRenderer`, `counterpart` ou `segmentMap`. O mesmo com `isAudioOnly` ligado e desligado, pt-BR e en-US, só a faixa, a partir do clipe, e em `music/get_queue`. 
  - **Medido em 2026-12-24, com conta, na fila da página: o par vem.** 11 dos 12 itens são `playlistPanelVideoWrapperRenderer`, sempre `MUSIC_VIDEO_TYPE_ATV` (o principal) com `MUSIC_VIDEO_TYPE_OMV`, e todos com `segmentMap`: 9 com 1 segmento, 1 com 3 e 1 sem a lista `segment`. Os tempos são textos em milissegundos. Vale para o que se abre de uma lista; a rádio, a busca e a fila guardada pedem os seus à parte (abaixo).
  - **Medido em 2026-12-24, sem conta: a rádio.** Ao tocar uma faixa da rádio a página não pede nada sobre ela, e a faixa não entra na fila da página: o par não vem sozinho. O cliente da própria página (`ytmusic-app.networkManager.fetch("/music/get_queue", { videoIds })`) responde sem mexer no que toca. **Com conta** ele traz o par e o mapa (10 de 11 músicas): é por ele que se pedem os pares da rádio, da busca e da fila guardada, até 100 por vez e só com conta.
  - **O par que chega tarde** nunca muda o que toca: a escolha guardada só decide com qual gravação a próxima começa, e o botão segue a que toca de fato. O item automático que é a outra gravação de um que está antes dele na fila sai, se ainda não tocou; o que a pessoa pôs à mão nunca sai.
  - A troca usa o mapa: dentro de um segmento, `counterpartVideoStartTime + (posição − primaryVideoStartTime)`, e o inverso na volta. Fora dos trechos (cena só do clipe, por exemplo), o começo do próximo; depois do último, a mesma distância do fim dele (decidido em 24/12; antes era "o mesmo tempo", que num clipe de 3 trechos caía 50 s adiante). Sem lista, a mesma linha da letra nas duas gravações, se as duas já foram ouvidas; senão, o mesmo tempo. Nunca nos últimos 2 s da outra gravação, e a faixa em 0 começa a outra em 0. A letra e a sincronia são de cada gravação.
  - Os tempos da letra levados pelo mapa (`line_in_own`) usam a mesma conta dentro dos trechos e depois do último. Entre dois trechos, a linha segue a partir do trecho anterior e nunca passa do começo do próximo: uma linha cantada bem no fim de um trecho não espera a cena acabar. Assim ela nunca fica depois do ponto da troca, e a letra não anda para trás.
  - O formato lido: `playlistPanelVideoWrapperRenderer { primaryRenderer.playlistPanelVideoRenderer, counterpart[0].{ counterpartRenderer.playlistPanelVideoRenderer, segmentMap.segment[] } }`.
- [ ] Fila: "A seguir" com as escolhidas e "Reprodução automática" com o botão; seção vazia diz "Procurando músicas parecidas…", "Nada parecido por aqui" ou "Sem conexão com o YouTube Music". `unplayable-run`: "Estas músicas não tocam aqui. Escolha outra."
- [ ] Galeria e e2e com 30 capturas em volta da troca: nenhum quadro vazio. PASS. Commit. **O dono aprova no app.**

### Task 8: sai o player do quadro

**Files:** Delete `src-tauri/src/player/frame.rs`, `player/frame/`, `src/player/{PlayerFrame.svelte,frameBridge*.ts,report*.ts}`, `examples/embed_gate*`, `examples/ytm_probe*`, `scripts/embed-gate/`, `.github/workflows/embed-gate.yml`; Modify `tauri.conf.json` (sai `frame-src`), `ci.yml`, `player.yml`, `scripts/youtube-real.ts`, `AGENTS.md`, `README.md`.

- [x] Nenhuma referência a `yt-frame`, `YT.Player`, `LINEA_YT_FAKE` ou `embed` fora de `docs/`. A guarda de release ganha as costuras novas e perde as que saíram.
- [x] `AGENTS.md`: "YouTube player" vira "YouTube Music", com os donos de cada decisão; sai a de pausar ao minimizar. A regra de 480 × 270 fica: o clipe e o anúncio ainda a seguem (`src/player/layout.ts`), e tirá-la é decisão à parte. `README.md`: o que é, que o login é opcional e que o Linea não é afiliado ao YouTube nem ao Google.
- [ ] `player-youtube.e2e` com a página real, nos três sistemas, em máquinas com IP residencial. Suítes inteiras verdes. Commit.

## Ordem e entrega
- Base: `feat/redesenho-visual`, depois que o redesenho sem espaço vazio terminar. PR próprio, em rascunho até o dono aprovar as Tasks 5, 6 e 7 no app.
- 1 → 2 → 3 → 4 → 5 → 6 → 7 → 8. A 2 pode andar junto com a 1.
- O PR #17 fica aberto até a Task 5 aproveitar o que serve dele, e aí é fechado sem merge.
- Este plano absorve o da reprodução automática.
