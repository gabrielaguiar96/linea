# Fase 1, plano 8: empacotamento e updater

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **Emendado em 2026-12-24** contra a árvore de `feat/youtube-music`. A lista do que mudou está em "Emenda de 2026-12-24", logo antes das decisões do dono; o texto das tasks já está corrigido no lugar. As linhas citadas de arquivos do repo são de 14/12 e servem só de indício: vale o nome do símbolo.

**Goal:** uma tag `vX.Y.Z` gera, nas máquinas do GitHub, um rascunho de release com os instaladores das três plataformas e o `latest.json` do updater assinado. Cada pacote leva o que o app precisa para funcionar numa máquina limpa:
- **Mac:** o `mediaremote-adapter` e o CrispASR dentro do `.app`;
- **Windows:** o runtime do Visual C++ instalado pelo instalador;
- **Linux:** os codecs do GStreamer declarados no `.deb` e embutidos no AppImage.

O app instalado se atualiza sozinho pelo GitHub Releases. Nenhum pacote leva a CLI de controle nem os seams de teste.

**Architecture:**
- **Uma versão só.** A versão mora em `src-tauri/Cargo.toml`. O `tauri.conf.json` deixa de declarar `version` e o Tauri lê a do Cargo. O `package.json` e a tag têm de bater com ela, e um teste confere.
- **Configuração de bundle em duas camadas:**
  - **o que não precisa de arquivo no build** fica nos arquivos de plataforma que o Tauri junta sozinho (`tauri.linux.conf.json`, `tauri.windows.conf.json`; conferido em `tauri-utils-2.11.0/src/config/parse.rs`, linhas 54–56): as dependências do `.deb`, o GStreamer do AppImage, o modo do NSIS. Esses arquivos são os **únicos donos** dessas chaves: o bloco `bundle.linux` que o plano 5 (Task 5) põe no `tauri.conf.json` sai de lá na Task 1;
  - **o que aponta para binário preparado antes** (o CrispASR e o framework no Mac, o `vc_redist` no Windows) fica em arquivos só de bundle, gerados a partir de modelos `.in` pelos scripts de preparo (`tauri.bundle-macos.conf.json`, `tauri.bundle-windows.conf.json`) e passados por `tauri build --config`.
  - O motivo é que o `tauri-build` copia `externalBin` e `macOS.frameworks` em **todo** `cargo build` e falha se o arquivo não existir (`tauri-build-2.8.0/src/lib.rs`, linhas 748–784 e 264–265). Num arquivo de plataforma, isso quebraria o `ui.yml`, o `player.yml` e qualquer build de desenvolvimento no Mac.
- **Os ajudantes do Mac por tipo de build, com uma regra só** (AGENTS.md, regra 1):
  - **build `control`:** o caminho vem de `LINEA_MEDIAREMOTE_DIR` e de `LINEA_CRISPASR_BIN`, como hoje;
  - **release:** o caminho vem do próprio bundle (`Contents/Frameworks/MediaRemoteAdapter.framework`, `Contents/Resources/mediaremote-adapter.pl`, `Contents/MacOS/crispasr`), calculado a partir de `current_exe()`.
  - As bibliotecas `linea-media` e `linea-sync` deixam de ler variável de ambiente e de citá-la em mensagem: recebem o caminho de quem as chama. Os exemplos (`probe`, `transcribe`, `sync_probe`) leem a variável eles mesmos. As duas variáveis entram no `release-guard` na Task 2, quando somem das bibliotecas, porque cada uma aponta o app para código arbitrário.
- **O bundler do Tauri 2.13 assina de dentro para fora** (`crates/tauri-bundler/src/bundle/macos/app.rs` na tag `tauri-cli-v2.13.0`, linhas 93–132): os `frameworks`, os `externalBin` e por fim o `.app`, com a identidade da config (`-` assina ad-hoc). Com credenciais da Apple, ele notariza e grampeia **só o `.app`** (linhas 134–141). O `.dmg` é assinado só quando a identidade não é `-` e não é notarizado nem grampeado (`dmg/mod.rs`, linhas 211–216). A notarização do `.dmg` é um passo nosso (Task 8).
- **Updater:**
  - `tauri-plugin-updater`, com artefatos assinados (`bundle.createUpdaterArtifacts: true`; chave em `tauri-utils-2.11.0/src/config.rs:1886`);
  - um `latest.json` estático no GitHub Releases, `https://github.com/gabrielaguiar96/linea/releases/latest/download/latest.json` (conta e repo públicos, spec 8, item 14);
  - as citações do plugin são do `tauri-plugin-updater` 2.14.1, o fonte publicado no crates.io (`src/updater.rs`). Ele procura primeiro `{os}-{arch}-{installer}` e depois `{os}-{arch}` no `latest.json` (linhas 746–760). `Update::download` baixa e confere a assinatura (linhas 819–894). `Update::install(bytes)` confere de novo e instala (linhas 921–925). `Update::restart_after_install(false)` faz o NSIS não reabrir o app (linha 951);
  - **o app baixa e instala sozinho, sem perguntar** (decisão 2). O pacote é baixado em segundo plano e aplicado **só na saída** do app, nunca no meio do uso. Dois donos, cada um uma função pura e testada:
    - `update::policy(bundle, exe, is_dev, writable)` decide **se** o app se atualiza:
      - **`SelfUpdate`:** `.app` (só quando o executável está mesmo dentro de um `.app` e não é `tauri dev`), AppImage e NSIS, com a pasta do pacote gravável;
      - **`NotifyOnly`:** `.deb`, que só avisa, e um `.app` ou AppImage sem permissão de escrita onde o plugin troca os arquivos (um `.app` aberto de dentro do `.dmg` ou "transladado" pelo Gatekeeper roda numa pasta só de leitura);
      - **`Off`:** o resto (`cargo run`, `tauri dev`, um binário solto).
      - O `.app` precisa da conferência do caminho porque `tauri::utils::platform::bundle_type()` devolve `Some(App)` para **qualquer** binário de Mac sem o marcador do bundler (`tauri-utils-2.11.0/src/platform.rs`, linhas 411–428).
    - `update::exit_action(os, reason, pending)` decide **quando** a atualização é aplicada. É a regra "Instalação na saída", em Global Constraints.
  - o webview não ganha permissão do plugin. Quem fala com o plugin é o Rust. O estado vai para a bandeja e, só em `NotifyOnly` (`.deb`, ou `.app`/AppImage numa pasta só de leitura), também para um aviso na janela.
- **Release:**
  - `release.yml`, disparado por tag `v*`, monta os pacotes em três jobs, roda o `release-guard` **nos binários de dentro dos pacotes** e cria um **rascunho** de release;
  - o dono publica o rascunho à mão (spec 7.4: o merge e a publicação esperam o OK dele).
- **Assinatura do Mac em dois caminhos, escolhidos por uma variável do repo** (`vars.LINEA_MAC_SIGNING`):
  - **`adhoc`:** caminho A, o que funciona hoje, sem conta Apple;
  - **`developer-id`:** caminho B, com Developer ID e notarização, que só existe depois que o dono comprar a conta (decisão 1).
  - Um modo sem os segredos dele reprova o job; nunca cai no outro.

**Tech Stack:** Tauri 2.13 (`tauri` 2.13.0, `tauri-utils` 2.11.0, `tauri-build` 2.8.0 e `@tauri-apps/cli` 2.13.0, conferidos no `Cargo.lock` e no `bun.lock`), `tauri-plugin-updater` 2 (versão fixada na Task 5), `tracing-subscriber` 0.3 (o mesmo da `linea-sync`, `crates/linea-sync/Cargo.toml:31`), minisign (as chaves do updater do Tauri), NSIS 3, AppImage com `linuxdeploy` e o plugin de GStreamer do Tauri, `.deb`, `codesign`/`notarytool`/`stapler` (só no caminho B), GitHub Actions e Releases, bun para scripts e testes.

**Spec:** `docs/specs/2026-12-05-linea-revival-design.md`.
- **Escopo:** 7.2, item 8, e 4.7 (distribuição).
- **Também valem:**
  - 2, item 5 (instalação sem atrito, app notarizado no Mac);
  - 3 (conta Apple);
  - 4.7 (GitHub Releases com updater assinado; Mac notarizado, Homebrew como bônus; Windows sem Authenticode; Linux AppImage e `.deb`; CI hospedado; diagnóstico só local; modelos baixados sob demanda);
  - 7.3, 7.4 (CLI ausente do release; nada abre janela nem toca som na máquina de quem desenvolve);
  - 8, itens 5, 7 e 14;
  - 9 ("detalhes de empacotamento por plataforma" ficam para quem constrói).

**O que planos anteriores deixaram para este:**
- `docs/plans/2026-12-07-fase1-fontes-de-midia.md:45`: empacotar e assinar o `MediaRemoteAdapter.framework` dentro do `.app` (hoje o adapter vem de `LINEA_MEDIAREMOTE_DIR`, `crates/linea-media/src/mediaremote/adapter_io.rs:21-24` e `:69`).
- `docs/plans/2026-12-07-fase1-sincronia-por-audio.md:60`: o CrispASR do Mac dentro do app (hoje vem de `LINEA_CRISPASR_BIN`, `crates/linea-sync/src/asr/provision.rs:51-55`, e é compilado por `scripts/macos/build-crispasr.sh`).
- `docs/plans/2026-12-07-fase1-sincronia-por-audio.md:127` e `crates/linea-sync/src/asr/system.rs:9`: instalar o runtime do Visual C++ no Windows.
- `docs/plans/2026-12-08-fase1-player-youtube.md:86` e `:133`: o GStreamer embutido no AppImage. O `.deb` com `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav` é do plano 5 (Task 5 põe `bundle.linux.deb.depends` no `tauri.conf.json` e o teste `deb_declares_the_gstreamer_codecs` no `scripts/bundle-config.test.ts`, linhas 457 e 511 de lá); este plano move os dois para um dono só (Task 1).
- `docs/plans/2026-12-08-fase1-player-youtube.md`, Task 8, Step 3: conferir no **app empacotado** que a sessão de mídia do próprio webview não toma o relógio (`OwnIdentity`, `crates/linea-media/src/own.rs`). Linux: o `source` com o hash do executável. Mac e Windows: o `source` do webview (`mediaremote:com.apple.WebKit.GPU`, `gsmtc:msedgewebview2.exe`) **e** o artista terminado em `OWN_MARK`, que o `page.js` escreve. O `source` do Mac foi medido com o binário solto; dentro de um `.app`, com `CFBundleIdentifier` próprio, ainda não: se mudar, o Linea seguiria a própria página.

## Global Constraints

- **Ordem e dependências:**
  - Este plano parte de `feat/youtube-music` (PR #20). O player é a página do YouTube Music num segundo webview da janela `main` (`src-tauri/src/ytmusic/`); o quadro, o `FrameServer` e o `embed-gate.yml` do plano 5 saíram, e o `tiny_http` só entra no build `control`. O plano usa o abridor de URL (`player::window::open_in_browser`, que no build `control` grava em `state.control.openedUrls` em vez de abrir), o `scripts/run-app.ts` e o `tests/e2e/player-youtube.e2e.test.ts`, que já existem.
  - **Superado em 2026-12-26:** a tradução vem de um servidor do Linea (plano 6), e nada dela entra nos pacotes: nem `llama-server`, nem CTranslate2, nem as DLLs e bibliotecas deles, nem o `LINEA_TRANSLATE_FAKE`. O que este plano diz sobre eles, daqui em diante, não se aplica.
  - **O plano 6 (tradução, `docs/plans/2026-12-14-fase1-traducao-romanizacao.md`) ainda não tem código** (não há `linea-translate` nem `linea-runtime`). Tudo o que segue sobre ele é condicional: vale para quem entrar por último, e nenhuma task daqui espera por ele. Ele baixa os modelos e o `llama-server` no primeiro uso, nunca no instalador (linhas 24 e 124 de lá); por isso nada da tradução entra nos pacotes, salvo:
    - o que ele liga **dentro** do `linea`: o IPADIC do Lindera (cerca de 51 MB, linha 59 de lá) e o CTranslate2 pelo `ct2rs` (C++, linha 230 de lá). Os tamanhos dos pacotes medidos nas Tasks 2 a 4 já os incluem, e no Windows o `linea.exe` pode passar a importar DLLs do Visual C++ (Task 4 confere);
    - o `llama-server` do Mac, se a release fixada do llama.cpp não tiver build macOS arm64 e o projeto tiver de compilá-lo como o CrispASR (plano 6, Task 1, Step 2). Nesse caso ele entra pelo mesmo `scripts/macos/stage-bundle.sh` da Task 2 e é conferido pelo mesmo `scripts/release/verify-macos.sh`. O caminho dele segue a regra do `LINEA_CRISPASR_BIN`: o `LINEA_LLAMA_BIN` do plano 6 (linha 493 de lá) passa pelo `src-tauri/src/helpers.rs` (`fn mac_llama() -> Option<PathBuf>`, ao lado de `mac_crispasr`), só é lido no build `control`, e no release o caminho vem de `Contents/MacOS/llama-server`; o `LINEA_LLAMA_BIN` entra no `forbidden-strings.txt` junto com os da Task 2. Nada de um segundo caminho;
    - o seam `LINEA_TRANSLATE_FAKE`, que o plano 6 põe no `release-guard` (linha 532 de lá) e que a Task 1 leva para a lista única;
    - as DLLs do Visual C++ que o `llama-server` exige no Windows (plano 6, Task 1, Step 2, linha 246 de lá), que o instalador também garante (Task 4).
  - O plano 7 (extensão, `docs/plans/2026-12-14-fase1-extensao.md`) corre em paralelo e empacota a extensão ele mesmo: nada dela aqui. A ponte dele traz o `tiny_http` de volta ao release; os seams dele entram no `forbidden-strings.txt` pelo merge.
- **Identidade** (spec 8, item 14):
  - `identifier` `app.linea.desktop` e `productName` `Linea`, como hoje (`src-tauri/tauri.conf.json`);
  - repositório `gabrielaguiar96/linea`;
  - executável `linea`.
- **Versão:**
  - fonte única: `version` em `src-tauri/Cargo.toml` (hoje `0.1.0`);
  - o `tauri.conf.json` não tem `version`, e o `package.json` repete o mesmo valor;
  - a tag é `v` + essa versão, sem sufixo. Uma release com sufixo (`-rc`, `-beta`) seria marcada como pré-release, e o `releases/latest` do GitHub pula pré-releases e rascunhos: o updater nunca a veria (decisão 3).
- **Alvos:**
  - **Mac:** só `aarch64-apple-darwin`, `.app` e `.dmg`, e o `.app.tar.gz` do updater; `minimumSystemVersion` `15.0` (decisão 8). O `minimumSystemVersion` só vale para o `linea`: o CrispASR e o adapter são compilados à parte, sem alvo declarado, e saem com o `minos` do SDK de quem compila (num Mac com macOS 27, não abririam no 15). Os dois scripts passam a fixar `CMAKE_OSX_DEPLOYMENT_TARGET=15.0`, e o `verify-macos.sh` confere o `minos` dos três;
  - **Windows:** `x86_64-pc-windows-msvc`, instalador NSIS em `currentUser` (decisão 5). O instalador do NSIS é 32 bits por padrão (`NsisInstallerTarget::X86Unicode`, `tauri-utils-2.11.0/src/config.rs:1098-1105`), o que pesa na Task 4;
  - **Linux:** `x86_64-unknown-linux-gnu`, `.deb` e AppImage, montados em `ubuntu-24.04` (decisão 6, revista em 2026-12-24). Mínimo: Ubuntu 24.04 ou Debian 13 (glibc 2.39, WebKitGTK 2.52), escrito nas dependências do `.deb`, no README e nas notas da release.
- **Nenhum build mira a CPU da máquina que compila:**
  - nada de `-mcpu=native`, `-march=native`, `target-cpu=native` ou `+i8mm`;
  - o Mac do GitHub é um M1 virtual, e um binário de M2 ou mais novo morre com SIGILL num M1 (`scripts/macos/build-crispasr.sh`, comentário das linhas 18–20).
- **Release sem seams:**
  - a lista de textos proibidos mora num arquivo só, `scripts/release/forbidden-strings.txt`, lido por `scripts/release/guard.sh`;
  - quem confere é esse script, tanto no `ci.yml` (`release-guard`, hoje com a lista inline) quanto no `release.yml`, sobre o binário de **dentro** de cada pacote;
  - cada task acrescenta à lista os textos que ela mesma tira do release, no mesmo commit:
    - Task 1: a lista inline do `release-guard` de hoje, inteira (`.github/workflows/ci.yml`, step "Release build has no control endpoint nor test seam");
    - Task 2: `LINEA_MEDIAREMOTE_DIR`, `LINEA_CRISPASR_BIN` e, se existir, o `LINEA_LLAMA_BIN` do plano 6 (hoje a mensagem de `AsrError::NoMacBinary` cita a segunda em todo SO, `crates/linea-sync/src/asr/mod.rs:37`, e o `release-guard` do Linux a acharia);
    - Task 5: `LINEA_UPDATER_URL` e `LINEA_UPDATER_POLICY`.
- **O updater nunca fala com o GitHub em teste:**
  - no build `control`, sem `LINEA_UPDATER_URL`, o updater fica desligado;
  - com ela, usa só essa URL;
  - no release a variável não existe (`release-guard`) e o endpoint é o do `tauri.conf.json`.
- **Chaves do updater:**
  - par minisign novo, gerado pelo dono (decisão 4);
  - a chave pública vai no `tauri.conf.json` (`plugins.updater.pubkey`) e um teste a fixa, **no commit em que o dono a passar**. Até lá não há chave de mentira no repo: o `tauri.conf.json` fica sem `plugins.updater` e sem `createUpdaterArtifacts`, o app só registra o plugin quando a configuração tem `plugins.updater` (`UpdatePolicy::Off` sem ela), e o `release.yml` reprova no `check` se ela faltar. Os builds de teste recebem a pública descartável e `createUpdaterArtifacts` por `--config`;
  - `plugins.updater.requireSignedVersion: true` desde a primeira release: o `latest.json` não é assinado, e sem isso quem o adulterasse poderia anunciar uma versão nova apontando para um pacote antigo, de assinatura válida. O CLI 2.13 já grava a versão na assinatura (`tauri-cli`, `helpers/updater_signature.rs`), e não há release antiga para reassinar;
  - a privada e a senha ficam só nos segredos do GitHub Actions `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, com cópia off-line com o dono;
  - o `release.yml` reprova se faltar qualquer uma;
  - nenhuma chave do repo arquivado é reaproveitada, e nenhum endpoint de lá é copiado.
- **Pacotes de PR e de teste usam chave descartável:**
  - com `createUpdaterArtifacts: true` (Task 5), o `tauri build` exige uma chave privada;
  - todo job de pacote fora do `release.yml` (o `package.yml` de PR e o `update-e2e-*`) gera um par no próprio job (`bunx tauri signer generate --ci`) e passa a pública por `--config`;
  - o teste que fixa a chave pública do repo continua valendo.
- **Atualização em si (decisão 2):**
  - checa 30 s depois da partida e a cada 6 h, se `Settings.check_updates` estiver ligado (ligado por padrão). O valor é lido de novo a cada checagem, sem reiniciar o app;
  - com `SelfUpdate`, uma versão nova é **baixada em segundo plano**, sem perguntar, sem janela e sem tocar no player. `Update::download` confere a assinatura. O pacote conferido vai para um arquivo temporário da sessão, na pasta de cache do app (`updates/`), e só o `Update` e o caminho do arquivo ficam na memória (`Pending`); o estado vira `ready`;
  - uma falha no download ou na assinatura não guarda nada nem instala nada. O estado vira `failed`, e a próxima checagem (6 h depois, ou a da próxima partida) tenta de novo do zero;
  - uma checagem que acha uma versão mais nova que a do `Pending` baixa essa versão e troca o `Pending` quando o download termina;
  - desligar a checagem na bandeja descarta o `Pending`;
  - **descartar o `Pending` apaga o arquivo** (`tempfile::NamedTempFile`, apagado no `drop`): na troca por uma versão mais nova, ao desligar a checagem, depois de instalar e no `Discard`. A partida apaga o que sobrou em `updates/` de uma sessão que morreu;
  - **nunca reinicia o app no meio do uso.** A atualização é aplicada só na saída, pela regra abaixo, ou quando a pessoa escolhe "Reiniciar agora" na bandeja;
  - **por que arquivo e não memória:** o AppImage com o GStreamer e o `.app` com o CrispASR têm dezenas de MB (medidos nas Tasks 2 e 3), e um app de bandeja fica aberto por dias; segurar o pacote na RAM esse tempo todo não se justifica. Gravar em disco não abre brecha: o `install(bytes)` confere a assinatura de novo antes de instalar (`updater.rs:921-925`), então um arquivo trocado no disco é recusado. O download em si ainda monta o pacote na memória (`updater.rs:881-888`); esse buffer é solto logo depois de gravado;
  - o arquivo **não** é reaproveitado entre execuções: o `install` precisa do `Update` de uma checagem da sessão em que roda. Se o app morrer sem passar pela regra de saída (queda, `kill`, fim de sessão onde a regra não instala), a próxima partida apaga o arquivo e baixa de novo;
  - com `NotifyOnly` (`.deb`, ou uma pasta sem permissão de escrita), o app só avisa a versão nova e abre a página da release. Nunca chama `download` nem `install`, e nunca `pkexec` (o plugin instalaria um `.deb` por `pkexec dpkg -i`, `updater.rs:1329-1390`).
- **Instalação na saída: a regra.** O único dono é `update::exit_action(os, reason, pending) -> ExitAction { Install, InstallAndRestart, Discard, Nothing }`. Sem `Pending`, é sempre `Nothing`. As razões de saída são três:
  - **`Quit`:** o item "Sair do Linea" da bandeja (`window.rs:36`, hoje `app.exit(0)`) e a rota `POST quit` do controle, que chamam a mesma função `app::quit(app, reason)`;
  - **`RestartNow`:** o item "Reiniciar agora" da bandeja e a rota `POST update/restart`;
  - **`SystemExit`:** o `RunEvent::Exit` sem uma razão nossa registrada antes. No Mac e no Linux, também o `SIGTERM`: o tratador que já existe (`player::window::save_on_sigterm`) chama `app.exit(143)`, que passa pelo `ExitRequested` e pelo `Exit`. No Mac, é o Cmd-Q, o "Encerrar" do Dock e o fim de sessão (o `applicationWillTerminate:` do tao, `tao-0.38.0/src/platform_impl/macos/app_delegate.rs:76-81`, chama `LoopDestroyed`, `app_state.rs:271-274`, que vira `RunEvent::Exit`). No Windows, é o fim de sessão (`WM_ENDSESSION`: o tao destrói o laço e chama `std::process::exit(0)`, `tao-0.38.0/src/platform_impl/windows/event_loop.rs:2343-2354`).
  - **O `install` roda sempre na thread principal, em todo sistema.** O item da bandeja e o `RunEvent::Exit` já rodam nela; as rotas do controle respondem primeiro e depois mandam `app::quit` para ela por `AppHandle::run_on_main_thread`. O motivo é o Mac: quando a troca do bundle esbarra em `PermissionDenied`, o plugin pede senha de administrador por `run_on_main_thread` e espera a resposta num canal (`updater.rs:1579-1600`). Chamado **na** thread principal, o `run_on_main_thread` executa a tarefa ali mesmo, antes de voltar (`tauri-runtime-wry-2.13.0/src/lib.rs:261-278`), então a espera nunca trava; durante a saída, se o laço já foi desfeito, ele devolve `EventLoopClosed` e o `install` falha sem mexer no app. Chamado de outra thread enquanto a principal espera por ela, travaria. Por isso nenhum `install` roda fora da thread principal.
  - **Uma tarefa mandada por `run_on_main_thread` de outra thread roda dentro do callback do tao.** O tao a entrega em `AppState::cleared` → `handle_user_events`, que segura o mutex `callback` durante a tarefa (`tao-0.38.0/src/platform_impl/macos/app_state.rs:213-217` e `:401`). `app.exit(0)` e `app.request_restart()` ali dentro só enfileiram o pedido de saída e voltam, então `app::quit` pode ir por esse caminho. Já `NSApplication::terminate` chama `applicationWillTerminate:` na hora (`app_delegate.rs:76-81`), que chama `AppState::exit` → `handle_nonuser_event`, que pega o mesmo mutex de novo na mesma thread (`app_state.rs:202-203` e `:271-274`): trava. Por isso a rota de teste `quit?as=system` (Task 5) **nunca** usa `run_on_main_thread`.
  - **O pedido de senha não chega a acontecer:** imediatamente antes do `install`, o app confere de novo a permissão de escrita (a mesma conferência da partida, abaixo). Sem ela, a ação vira `Discard`, e o `install` não é chamado.

  | Sistema | `Quit` | `RestartNow` | `SystemExit` |
  |---|---|---|---|
  | **Mac (`.app`)** | `Install`: `Update::install` extrai o pacote e troca o bundle por `renamex_np(RENAME_SWAP)`, ou por duas renomeações com volta atrás (`updater.rs:1486-1662`), e depois `app.exit(0)` | `InstallAndRestart`: `install` e depois `AppHandle::request_restart` | `Install`, no `RunEvent::Exit`. A troca é atômica: um fim de sessão que mata o processo no meio deixa o `.app` antigo inteiro |
  | **Linux (AppImage)** | `Install`: `install` move o AppImage atual para uma pasta temporária de backup no mesmo disco e grava o novo em `$APPIMAGE` com `std::fs::write`; se a gravação falha, devolve o backup (`updater.rs:1221-1316`). Depois, `app.exit(0)`. A gravação não é atômica: um `kill` no meio deixa um AppImage incompleto, com o antigo no backup; por isso o Linux só instala em `Quit` e `RestartNow`, nunca no fim de sessão | `InstallAndRestart`: `install` e depois `request_restart` | `Discard`: o fim de sessão manda `SIGTERM`, que hoje chega ao `RunEvent::Exit` (`app.exit(143)`). Sem esta célula explícita, um logout dispararia a gravação não atômica do AppImage |
  | **Windows (NSIS)** | `Install` com `restart_after_install(false)`: o plugin abre o instalador com `/P /UPDATE`, **sem** `/R`, e sai com `exit(0)` (`updater.rs:1009-1082`, `config.rs:41-58`). Aparece a barra do modo passivo e o app **não** reabre | `InstallAndRestart`: `restart_after_install(true)`, com `/R`; o instalador reabre o app | `Discard`: o instalador seria morto pelo fim da sessão no meio da instalação |

  - Com `NotifyOnly` ou `Off` não existe `Pending`, então a regra não faz nada.
  - Uma instalação que falha na saída vai para o log (stderr). O app sai mesmo assim, e a próxima partida checa de novo.
  - O motivo de não aplicar "na próxima abertura": o `install` precisa de um `Update` vindo de uma checagem, que na partida seria um pedido de rede antes de instalar, e no Windows a partida viraria "abre, sai, o instalador roda, abre de novo". A saída é um ponto só, com a razão conhecida, testável nos três sistemas pela rota `POST quit`.
  - **`RestartNow` usa `AppHandle::request_restart`, nunca `restart`:** chamado fora da thread principal, o `restart` para a thread com `sleep(Duration::MAX)` (`tauri-2.13.0/src/app.rs:696-733`); o `request_restart` passa pelo `ExitRequested` e pelo `Exit` e reinicia. A razão já registrada impede o `RunEvent::Exit` de instalar de novo.
  - **O processo reaberto não herda o ambiente** no Mac (`open -n -g`, `tauri-2.13.0/src/process.rs:114-125`) nem no Windows (o `/R` do NSIS reabre por `nsis_tauri_utils::RunAsUser`, `installer.nsi:517` na tag `tauri-cli-v2.13.0`). No release isso quase não importa (o app só lê `LINEA_CONFIG_DIR` e `LINEA_CACHE_DIR`, que ninguém comum define); nos testes, pesa na Task 7.
- **Log: um dono só para o assinante.** Ele é instalado uma vez, em `run()`, em todo build, e escreve no stderr, sem cores ANSI, sem arquivo e sem envio a lugar nenhum (spec 8, item 5).
  - **Hoje:** o `tracing-subscriber` é dependência opcional da feature `control`, e só esse build instala um assinante (`control::log::init()`, `src-tauri/src/control/log.rs`). No release todo `tracing::*!` se perde.
  - **Muda:** o módulo vai para `src-tauri/src/log.rs`, compilado nos dois builds, com o assinante. O `EXIT_LINE` e o `exit_reached`, que o e2e do `SIGTERM` lê, ficam em `control/log.rs`. Nunca há dois `set_global_default`.
  - **A regra de nível é uma função do tipo de build, num lugar só:**
    - `control`: a de hoje, sem mudança (`linea_sync`, `linea_core::playback`, `linea_media` e `linea_lib::ytmusic` em `INFO`, o resto em `WARN`), porque os e2e a leem e o `AGENTS.md` conta com "um aviso é um problema de verdade";
    - release: `linea_media` e `linea_lib` em `INFO`, `linea_sync` em `ERROR`, o resto em `WARN`. Os avisos do `linea_sync` repetem as palavras do yt-dlp (que citam o id do vídeo) e do servidor de fala; e o erro de rede do `linea_core` perde o endereço (`without_url`), cuja consulta é o título e o artista. O `linea_core::playback` e o `linea_sync` em `INFO` dizem o título e o artista do que toca, e num desktop Linux o stderr de um app vai para o journal, que fica: o release não grava ali o que a pessoa ouve.
    - Isto substitui o "INFO em tudo" da emenda do PR #14.
  - **O teste** `the_pipeline_logs_at_info_and_the_rest_only_at_warn` vai junto, e ganha o par do release: `a_release_never_logs_what_plays`.
  - **A linha de erro de partida também passa para ele.** O `startup_failed` (`lib.rs`), que hoje escreve direto no stderr porque o release não tem assinante, vira um `tracing::error!` com o mesmo texto; o teste `a_startup_failure_reaches_stderr` continua conferindo o texto, agora pelo assinante.
  - No Windows, o release usa `windows_subsystem = "windows"` e não tem console: o stderr só é lido quando alguém redireciona (os testes redirecionam).
- **O que o plano 5 mudou (PR #10) e este plano deve saber:**
  - **Sair do app grava a posição do player.** O "Sair" da bandeja, o Cmd+Q, o `RunEvent::ExitRequested`, o `RunEvent::Exit` e, no Unix, o `SIGTERM` passam todos por `player::window::before_exit`. O `RunEvent::Exit` da regra de instalação do updater (a tabela da saída, acima) vem **depois** desse ponto, exceto no `Install` do Windows, que a Task 5 resolve. `before_exit` é idempotente e nunca espera a entrega de um comando de outra thread: grava ele mesmo, e só espera uma gravação que já esteja em curso. No Linux, o fim de sessão chega como `SIGTERM`, que agora tem um tratador (tokio, feature `signal`), que não sai da própria thread: pede `app.exit(143)`, a gravação corre no `RunEvent::ExitRequested`, na thread principal, e o processo sai com 143 (e2e `a_sigterm_saves_the_position_and_exits_143`). Se este plano quiser agir no `SIGTERM`, usa esse mesmo tratador e não instala outro.
  - **`cargo clippy -p linea --all-targets -- -D warnings` sem `control`** roda no `release-guard` desde o plano 5. A Task 1, que mexe no `release-guard`, mantém esse passo.
- **Mac, caminho A (`adhoc`):**
  - `signingIdentity: "-"`, com `hardenedRuntime: true` (padrão, `tauri-utils-2.11.0/src/config.rs:911,937`);
  - o `Entitlements.plist` continua só com os dois de JIT (`scripts/bundle-config.test.ts`);
  - todo código de dentro do `.app` fica assinado ad-hoc pelo bundler (`linea`, `crispasr` e o framework);
  - `codesign --verify --deep --strict` passa.
  - O Gatekeeper barra a primeira abertura numa máquina que baixou o `.dmg` pelo navegador. O README explica "Abrir assim mesmo" em Ajustes → Privacidade e Segurança e a alternativa `xattr -dr com.apple.quarantine /Applications/Linea.app`.
  - Uma atualização baixada pelo próprio app não ganha o atributo de quarentena, então não passa pelo Gatekeeper de novo. Isso é conferido no Mac do GitHub, na Task 7.
- **Mac, caminho B (`developer-id`):**
  - a identidade e a notarização vêm dos segredos `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_API_ISSUER`, `APPLE_API_KEY` e `APPLE_API_KEY_P8` (o conteúdo do `.p8`, gravado num arquivo temporário apontado por `APPLE_API_KEY_PATH`; os nomes que o bundler lê estão em `crates/tauri-bundler/src/bundle/macos/sign.rs`, linhas 19–40 e 100–125, na tag `tauri-cli-v2.13.0`);
  - o `signingIdentity` da config é o mesmo texto do certificado: o bundler recusa um certificado de `APPLE_CERTIFICATE` cuja identidade não contenha a da config (`sign.rs`, linhas 28–34);
  - o `.app` sai notarizado e grampeado pelo bundler; o `.dmg`, notarizado e grampeado por um passo nosso;
  - `spctl -a -vv` aceita o `.app` e o `.dmg`.
- **Windows:**
  - sem Authenticode (spec 8, item 7); o README explica o SmartScreen ("Mais informações" → "Executar assim mesmo");
  - o instalador instala o runtime do Visual C++ só quando falta algum dos DLLs do Visual C++ que o app ou os servidores dele importam, e confere no `System32` de 64 bits, como o app (`GetSystemDirectoryW`, `system.rs:29-33`). A lista é exatamente a união das duas listas do Rust: os DLLs do Visual C++ que a sessão de sincronia confere (`MSVCP140`, `VCRUNTIME140`, `VCRUNTIME140_1`, `VCOMP140`, em `crates/linea-sync/src/asr/system.rs:10-11`) e os da lista do `llama-server` do plano 6 (Task 5 de lá). O `linea.exe` não acrescenta nada: o plano 6 proíbe o `ct2rs` de importar DLL do Visual C++ fora da lista da sincronia (linha 235 de lá), e a Task 4 confere que os imports do `linea.exe` cabem na união;
  - a lista do instalador e as do Rust batem, e testes conferem (Task 4);
  - o Media Foundation (edições "N") não vem de instalador nenhum: continua `unavailable("windows-runtime")`, e o README aponta o Media Feature Pack;
  - o WebView2 segue o padrão do Tauri (`webviewInstallMode` padrão, `tauri-utils-2.11.0/src/config.rs:1352`).
- **Linux:**
  - **`.deb`:** `depends` com `libc6 (>= 2.39)`, `libwebkit2gtk-4.1-0 (>= 2.52)`, `gstreamer1.0-plugins-good`, `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav`. O `-good` não estava na lista do plano 5, mas traz o `matroskademux`, o `qtdemux` e o `vp9dec`, que o player usa; o e2e com o YouTube real instala os três (`.github/workflows/player.yml`, job `youtube-linux`, junto com `-base` e `-gl`). O `linea-media` liga a `libdbus`, então `libdbus-1-3` também é declarado (o bundler só acrescenta GTK, WebKitGTK e a bandeja).
  - **AppImage:** `bundleMediaFramework: true` (`tauri-utils-2.11.0/src/config.rs:331-336`). A máquina que monta tem os cinco pacotes do GStreamer do job `youtube-linux` do `player.yml` instalados (`-base`, `-good`, `-bad`, `-libav`, `-gl`), porque o plugin copia os do sistema. No Ubuntu 24.04 o AV1 vem do `libgstaom.so` (o `gstreamer1.0-plugins-bad` de lá não tem `libgstdav1d.so`, e o pacote `gstreamer1.0-dav1d` só existe a partir do 26.10; listas de arquivos em `packages.ubuntu.com/{jammy,noble}/amd64/gstreamer1.0-plugins-bad/filelist`).
- **Prova em máquina limpa:**
  - as máquinas do GitHub e a VM Windows de testes já têm o runtime do VC++, e os jobs de Linux instalam os codecs (`ci.yml`, `player.yml`);
  - por isso "o instalador instala o runtime" e "o AppImage leva o GStreamer" só valem quando provados onde eles **não** estão: um contêiner `ubuntu:24.04` sem nenhum pacote `*gstreamer*` e um Windows sem o redistributable (Task 3, Task 4).
- **Diagnóstico só local** (spec 8, item 5). O único pedido que o app faz por conta própria, além das fontes de letra, da capa e da sincronia, é o `GET` do `latest.json`. O README diz isso.
- **Testes:**
  - nenhum toca som nem abre janela na máquina de quem desenvolve (AGENTS.md, regra 4);
  - nada de build pesado no Mac do dono;
  - nenhum clique simulado: o app empacotado de teste é um build `control` com o mesmo layout do pacote de release, dirigido pela CLI (Tasks 3, 4 e 7);
  - o pacote de release, que não tem CLI, é conferido por arquivo, por assinatura e pelo log de partida;
  - um passo que precisa de clique de gente (UAC numa máquina sem o runtime, "Abrir assim mesmo" no Mac) é feito pelo dono, uma vez, e está marcado como tal.
- **Origem:** todo arquivo que traz lógica dos `scripts/verify-*-package.mjs` do repo arquivado começa com `// Origem: lyric-overlay-plus <ref>:<path>` (AGENTS.md, regra 6).
- **Sem infraestrutura pessoal** (AGENTS.md, regra 7):
  - as máquinas de teste aparecem como "máquina Linux de testes" e "VM Windows de testes";
  - nada de hostname, IP ou caminho de máquina nos scripts.
- **Textos de tela:** pt-BR e inglês, em `src/lib/i18n.ts`.
- **Toolchain:** Rust 1.100.1 (`rust-toolchain.toml`).

## Review Focus

1. **Um `cargo build` comum no Mac depois deste plano** (`ui.yml`, `player.yml`, `tauri dev`).
   - Tem de compilar sem o CrispASR nem o framework preparados. Nada de bundle entra nos arquivos de plataforma que o `tauri-build` lê sempre.
   - Testes: `platform_configs_reference_no_staged_files` (Task 1) e o `ui.yml` verde sem mudança no passo de build (Task 2).
2. **O release pega o adapter e o CrispASR de dentro do `.app`, e nunca de uma variável de ambiente; e um binário de Mac fora de um `.app` nunca se atualiza.**
   - Testes: `release_takes_the_helpers_from_the_bundle` e `bundle_paths_follow_the_app_layout` (Task 2); a linha de log do adapter no `.app` de release (Task 2, Step 4); `a_bare_mac_binary_is_off` e `dev_is_off` (Task 5).
3. **Atualização com assinatura errada, `latest.json` quebrado ou sem rede.**
   - O app não guarda nem instala nada, sai na versão de antes e tenta de novo na próxima checagem. Uma falha nunca vira diálogo.
   - Testes: `a_bad_signature_installs_nothing_and_retries` e `an_unreachable_endpoint_is_a_quiet_failure` (Task 7); `a_failed_download_keeps_nothing` (Task 5).
4. **A atualização nunca interrompe o uso, e cada saída segue a tabela "Instalação na saída".**
   - O download não troca o pid, não abre janela e não para o relógio do player. A saída pela bandeja instala e não reabre o app (no Windows, sem `/R`). O fim de sessão no Windows nunca abre o instalador.
   - Nenhum `install` roda fora da thread principal, nem sem a permissão de escrita conferida logo antes (no Mac, sem ela o plugin pediria senha), e a rota de saída responde antes de sair.
   - Testes: `exit_action_follows_the_table`, `windows_never_installs_on_session_end`, `mac_writable_checks_the_bundle_and_its_parent`, `exit_rechecks_writable` e `quit_responds_before_exiting` (Task 5); `an_update_downloads_without_interrupting`, `quitting_applies_the_update`, `restart_now_relaunches_on_the_new_version` e, no Mac, `system_quit_applies_the_update` (Task 7).
5. **Instalação pelo `.deb`, ou numa pasta sem permissão de escrita.**
   - O app não tenta se substituir (o `dpkg` é dono dos arquivos; um `.app` transladado roda numa pasta só de leitura). Ele avisa e abre a página da release, sem `pkexec` e sem pedido de senha.
   - Testes: `deb_installs_only_notify`, `deb_learns_the_new_version` e `an_unwritable_install_dir_only_notifies` (Task 5); `notify_only_never_downloads` (Task 7); `deb_is_never_an_update_target` e `plain_platform_keys_are_always_present` (Task 6).
6. **Primeira instalação numa máquina limpa.**
   - Windows sem o runtime do VC++: o instalador o instala, e a sincronia não fica `unavailable("windows-runtime")`. Windows que já o tem: nenhum UAC, nem na instalação nem na atualização.
   - Linux sem os codecs: o AppImage toca o player e o `.deb` puxa os pacotes.
   - Testes: `nsis_hook_lists_the_same_dlls_as_the_sync` e `nsis_hook_checks_the_64_bit_system_dir` (Task 4) e as provas em máquina limpa das Tasks 3 e 4.
7. **Um seam esquecido dentro de um pacote** (o guard de hoje só olha o `target/release/linea` do Linux).
   - Teste: `guard_rejects_a_binary_with_a_seam` (Task 1) e o guard rodando sobre os binários de dentro do `.app`, do AppImage, do `.deb` e do NSIS instalado (Task 6).
8. **A bandeja desliga a checagem e a UI salva o resto das configurações por cima.**
   - Testes: `set_settings_preserves_check_updates` e `turning_off_discards_the_pending_update` (Task 5).

---

### Task 1: Versão única, configuração de bundle por plataforma e guarda de release num lugar só

**Files:**
- **Create:**
  - `src-tauri/tauri.linux.conf.json`: `bundle.linux.deb.depends` e `bundle.linux.appimage.bundleMediaFramework`;
  - `scripts/release/forbidden-strings.txt`: um texto por linha;
  - `scripts/release/guard.sh FILE...`: sai com 1 e mostra o texto se algum arquivo tiver algum texto da lista;
  - `scripts/release/release-config.test.ts`.
- **Modify:**
  - `src-tauri/tauri.windows.conf.json` (já existe, com a CSP do Windows, que não muda): ganha `bundle.windows.nsis.installMode: "currentUser"`;
  - `src-tauri/tauri.conf.json`:
    - tira `version`;
    - tira o `bundle.linux` que o plano 5 (Task 5) pôs;
    - ganha `bundle.macOS.minimumSystemVersion: "15.0"`, `bundle.category: "Music"`, `bundle.publisher: "Linea"`, `bundle.shortDescription` (o `description` do `Cargo.toml`);
    - ganha `bundle.resources: {"../LICENSE": "LICENSE", "../THIRD_PARTY.md": "THIRD_PARTY.md"}`: arquivos do repo, que existem em todo build;
  - `scripts/bundle-config.test.ts`: tira o `deb_declares_the_gstreamer_codecs` do plano 5 (o teste passa a ser `deb_declares_the_player_codecs`, em `release-config.test.ts`, sobre o `tauri.linux.conf.json`);
  - `.github/workflows/ci.yml`: o `release-guard` chama `sh scripts/release/guard.sh target/release/linea` no lugar do `grep` inline.

**Interfaces:**
- **Produces:**
  - `guard.sh`: entrada, caminhos de arquivo; saída, código 0 ou 1; no 1, cada texto achado vai para o stderr como `guard: <texto> in <arquivo>`;
  - `forbidden-strings.txt`, nesta task: `__linea_control`, `LINEA_LRCLIB_URL`, `LINEA_NETEASE_URL`, `LINEA_ITUNES_URL`, `LINEA_SYNC_OFFLINE`, `LINEA_INNERTUBE_URL`, `LINEA_YTMUSIC_URL`, `LINEA_YTMUSIC_STORED`, `openedUrls`, `resizeHeld`, `LINEA_CONTROL_PORT`, `LINEA_BACKGROUND`, `LINEA_FAKE_TRACK` e `seenSizes`: a lista inline de hoje, inteira. Os planos 6 e 7 acrescentam os seus. As Tasks 2 e 5 acrescentam as suas (Global Constraints, "Release sem seams").

- [ ] **Step 1: Testes que falham** (`scripts/release/release-config.test.ts`, bun):
  - `version_lives_in_cargo_only`: `tauri.conf.json` sem `version`; `package.json.version` igual ao `version` de `src-tauri/Cargo.toml`.
  - `identity_is_pinned`: `identifier == "app.linea.desktop"`, `productName == "Linea"`, `minimumSystemVersion == "15.0"`.
  - `deb_declares_the_player_codecs`: o `depends` do `tauri.linux.conf.json` é o das Global Constraints: o mínimo (`libc6`, `libwebkit2gtk-4.1-0`), os três do GStreamer e o `libdbus-1-3`.
  - `one_owner_for_linux_bundle_keys`: `tauri.conf.json` sem `bundle.linux`, e nenhum outro teste além de `release-config.test.ts` lê `deb.depends`.
  - `appimage_bundles_gstreamer`: `bundleMediaFramework === true`.
  - `platform_configs_reference_no_staged_files`: nenhum `tauri.{linux,windows,macos}.conf.json` nem o `tauri.conf.json` tem `externalBin`, `macOS.frameworks` ou `macOS.files`, e todo `resources` aponta para um arquivo que está no git.
  - `guard_rejects_a_binary_with_a_seam`: num arquivo temporário com `xx __linea_control xx`, `guard.sh` sai com 1 e cita o texto; num arquivo sem nenhum, sai com 0.
  - `every_seam_is_forbidden`: toda variável `LINEA_*` que `src-tauri/src` e `crates/*/src` leem do ambiente está na lista, menos `LINEA_CONFIG_DIR` e `LINEA_CACHE_DIR` (que o release lê) e as dos arquivos de teste; nas Tasks 2 e 5 as exceções provisórias (`LINEA_MEDIAREMOTE_DIR`, `LINEA_CRISPASR_BIN`) saem.
  - `one_list_of_forbidden_strings`: nenhum workflow em `.github/workflows/` contém `grep -a -q -e` (a lista inline acabou), e o `ci.yml` chama `scripts/release/guard.sh`.
  - `no_build_targets_the_build_machine_cpu`:
    - varre `.cargo/` (se existir; hoje não existe), `.github/workflows/` e `scripts/`, sem ler o próprio arquivo de teste;
    - os padrões são montados por concatenação no teste (`"-mcpu" + "=native"`), para não casarem com o próprio texto;
    - em `scripts/macos/build-crispasr.sh`, aceita só o comentário das linhas 18–20 e a linha de checagem (`-m(cpu|arch)=native`); qualquer outra ocorrência reprova.
- [ ] **Step 2:** `bun test scripts/release` falha.
- [ ] **Step 3:** criar os arquivos e mudar o `tauri.conf.json`, o `bundle-config.test.ts` e o `ci.yml`.
- [ ] **Step 4: Verificar.** `bun test` passa. No CI, `release-guard` e `app-linux` passam: o `cargo build` lê o `tauri.linux.conf.json` sem reclamar, o que prova que a chave existe no schema fixado.
- [ ] **Step 5:** commit `build(release): versão única, bundle por plataforma e lista única de seams proibidos`.

### Task 2: Mac: o adapter e o CrispASR dentro do `.app` (caminho A)

**Files:**
- **Create:**
  - `scripts/macos/stage-bundle.sh OUT [--crispasr PATH]`:
    - compila o adapter (`build-mediaremote-adapter.sh`);
    - com `--crispasr PATH` (o binário do cache do CI, chaveado pelo `COMMIT` do `build-crispasr.sh`), usa esse binário; sem ele, compila (`build-crispasr.sh`, uns 6 min no M1 virtual);
    - põe o binário em `src-tauri/binaries/crispasr-aarch64-apple-darwin` (o nome que o `externalBin` pede);
    - escreve `OUT/tauri.bundle-macos.conf.json` a partir do modelo, com os caminhos absolutos e o `signingIdentity` do modo (`-` em `adhoc`; o valor de `APPLE_SIGNING_IDENTITY` em `developer-id`), e imprime o caminho dele.
  - `src-tauri/tauri.bundle-macos.conf.json.in`: o modelo desse arquivo:
    - `bundle.externalBin: ["binaries/crispasr"]`;
    - `bundle.macOS.frameworks: ["@ADAPTER@/MediaRemoteAdapter.framework"]`;
    - `bundle.macOS.files: {"Resources/mediaremote-adapter.pl": "@ADAPTER@/mediaremote-adapter.pl"}`;
    - `bundle.macOS.signingIdentity: "@IDENTITY@"`.
  - `crates/linea-media/src/mediaremote/paths.rs`: `AdapterPaths`, sem `cfg` de SO.
  - `src-tauri/src/helpers.rs`: onde o app acha os ajudantes.
  - `scripts/release/verify-macos.sh APP [DMG]`.
- **Modify:**
  - `crates/linea-media/src/mediaremote/{adapter_io.rs,mod.rs}` (`mod paths;` sem `cfg`, `pub use paths::AdapterPaths`), `crates/linea-media/src/lib.rs` (`pub use mediaremote::AdapterPaths`; `system_source`; hoje `mod mediaremote;` é privado, linha 9, e o `adapter_io` só existe no Mac, `mediaremote/mod.rs:9-10`), `crates/linea-media/examples/probe.rs` (lê `LINEA_MEDIAREMOTE_DIR` ele mesmo; `tests/media/system-source.test.ts:54` continua passando a variável pelo ambiente);
  - `crates/linea-sync/src/asr/{provision.rs,mod.rs,tests.rs}` (`ensure_crispasr`, `start_for_machine`, `OnDemandServer`, `AsrError::NoMacBinary`; o `tests.rs` chama `OnDemandServer::new` nas linhas 1005 e 1014), `crates/linea-sync/examples/{transcribe.rs,sync_probe.rs,parts_probe.rs}` (os três chamam `start_for_machine`, e o `sync_probe` também `OnDemandServer::new`);
  - `scripts/macos/{build-crispasr.sh,build-mediaremote-adapter.sh}`: `CMAKE_OSX_DEPLOYMENT_TARGET=15.0` (Global Constraints, "Alvos");
  - `src-tauri/src/lib.rs`: `RunEvent::Reopen` (Mac) mostra a janela por `player::window::show_main`. O `hide_on_close` promete que o ícone do Dock a traz de volta, e hoje ninguém trata o evento;
  - `src-tauri/Cargo.toml` (o `tracing-subscriber`, que hoje é `optional = true` e entra só pela feature `control`, passa a ser dependência normal, com as mesmas features `fmt`; a feature `control` deixa de citar `dep:tracing-subscriber`), `src-tauri/src/{app_state.rs,lib.rs}` (o assinante do log em `run()`, em todo build, stderr; ele substitui `control::log::init()`, e `startup_failed` passa a escrever por ele), `src-tauri/src/log.rs` (novo: o assinante e a regra) e `src-tauri/src/control/log.rs` (fica só com o `EXIT_LINE`);
  - `scripts/release/forbidden-strings.txt`: `LINEA_MEDIAREMOTE_DIR` e `LINEA_CRISPASR_BIN`, e `LINEA_LLAMA_BIN` se o plano 6 o tiver criado (o `llama-server` compilado pelo projeto no Mac, Global Constraints, "Ordem e dependências");
  - `.gitignore`: `src-tauri/binaries/`.

**Interfaces:**
- **Produces:**
  - `linea_media::AdapterPaths { framework: PathBuf, script: PathBuf }`, em todo SO, com:
    - `AdapterPaths::in_dir(dir: &Path) -> Self`: o layout de hoje (`dir/MediaRemoteAdapter.framework`, `dir/mediaremote-adapter.pl`);
    - `AdapterPaths::in_bundle(exe: &Path) -> Self`: `exe/../../Frameworks/MediaRemoteAdapter.framework` e `exe/../../Resources/mediaremote-adapter.pl`;
    - `fn present(&self) -> bool`: o framework é pasta e o script é arquivo.
  - `MediaRemoteSource::start(paths: AdapterPaths, own: OwnIdentity) -> Option<Arc<Self>>`:
    - `None` quando `!paths.present()`, com o aviso `no system source: mediaremote-adapter missing at <framework>, <script>`;
    - quando parte, registra em `info` a linha `mediaremote adapter: <framework>`.
  - `linea_media::system_source(adapter: Option<AdapterPaths>)` e `source_but(own: OwnIdentity, adapter: Option<AdapterPaths>)` (a que o `probe` usa): fora do Mac, o caminho é ignorado.
  - `linea_sync::asr`:
    - `ensure_crispasr(cache: &Path, backend: Backend, mac_binary: Option<&Path>)`;
    - `start_for_machine(cache: &Path, model: PathBuf, mac_binary: Option<&Path>)`;
    - `OnDemandServer::new(cache: PathBuf, mac_binary: Option<PathBuf>)`;
    - `AsrError::NoMacBinary(Option<PathBuf>)`: `None` dá "no CrispASR binary for this Mac"; `Some(p)` dá "the CrispASR binary is missing: {p}". Nenhuma das duas cita nome de variável de ambiente.
  - `src-tauri/src/helpers.rs`:
    - `fn adapter_paths() -> Option<AdapterPaths>` e `fn mac_crispasr() -> Option<PathBuf>`;
    - com `#[cfg(feature = "control")]`, leem `LINEA_MEDIAREMOTE_DIR` (`in_dir`) e `LINEA_CRISPASR_BIN`;
    - com `#[cfg(not(feature = "control"))]`, usam `in_bundle(current_exe)` e `current_exe().parent()/crispasr`;
    - fora do Mac, os dois dão `None`.

- [ ] **Step 1: Testes que falham:**
  - `bundle_paths_follow_the_app_layout` (`linea-media`, roda em qualquer SO): `in_bundle("/A/Linea.app/Contents/MacOS/linea")` dá `/A/Linea.app/Contents/Frameworks/MediaRemoteAdapter.framework` e `/A/Linea.app/Contents/Resources/mediaremote-adapter.pl`.
  - `adapter_paths_need_both_files` (`linea-media`): numa pasta temporária, só o framework, ou só o script, dá `present() == false`; os dois dão `true`.
  - `a_missing_mac_binary_names_its_path` (`linea-sync`, `cfg(target_os = "macos")`, roda no `asr.yml`): `ensure_crispasr` com um caminho inexistente dá `NoMacBinary(Some(caminho))`; com `None`, `NoMacBinary(None)`.
  - `release_takes_the_helpers_from_the_bundle` (`src-tauri`, `#[cfg(not(feature = "control"))]`, Mac): com `LINEA_MEDIAREMOTE_DIR` e `LINEA_CRISPASR_BIN` apontando para uma pasta temporária válida, `adapter_paths()` e `mac_crispasr()` continuam apontando para o layout do bundle a partir de `current_exe()`.
  - `libraries_read_no_environment` (bun, em `release-config.test.ts`): `crates/linea-media/src`, `crates/linea-sync/src` e `crates/linea-translate/src` (se existir) não contêm `LINEA_MEDIAREMOTE_DIR`, `LINEA_CRISPASR_BIN` nem `LINEA_LLAMA_BIN` (só os exemplos e os comentários de `scripts/macos/`).
  - `one_subscriber_in_every_build` (`src-tauri`, com e sem `control`): o assinante de `run()` é o único `set_global_default` do crate (o teste confere pela fonte, como `libraries_read_no_environment`), e a regra segue o tipo de build (Global Constraints, "Log"), sem ANSI.
  - `verify-macos.sh`, testado pelo próprio CI no Step 4.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
  - **Mudanças de API** das Interfaces; os exemplos leem a variável e chamam `in_dir`; `app_state.rs` passa `helpers::mac_crispasr()` ao `OnDemandServer` e `helpers::adapter_paths()` ao `system_source`.
  - **`verify-macos.sh APP [DMG]`, nesta ordem:**
    1. `codesign --verify --deep --strict --verbose=2 "$APP"`;
    2. `codesign -dv` de `Contents/MacOS/crispasr` e de `Contents/Frameworks/MediaRemoteAdapter.framework` mostra uma assinatura (ad-hoc no caminho A; o bundler os assina antes do `.app`, `app.rs:93-132`);
    3. `Contents/MacOS/crispasr --help` sai com 0;
    4. `/usr/bin/perl Contents/Resources/mediaremote-adapter.pl Contents/Frameworks/MediaRemoteAdapter.framework get` sai com 0 (sem sessão de mídia, ele devolve `null`; conferir no Step 4 e registrar a saída);
    5. `otool -L` do `linea` e do `crispasr` só cita `/usr/lib/` e `/System/Library/` (o mesmo teste do `build-crispasr.sh`);
    6. `scripts/release/guard.sh "$APP/Contents/MacOS/linea"`;
    7. `LC_BUILD_VERSION` do `linea`, do `crispasr` e do binário do framework: `minos` no máximo `15.0`;
    8. `Contents/Resources` tem o `LICENSE` e o `THIRD_PARTY.md` (o CrispASR e o adapter vão dentro do `.app`, e a licença de cada um pede o aviso junto);
    9. `Info.plist`: `CFBundleIdentifier == app.linea.desktop`, `LSMinimumSystemVersion == 15.0`, `CFBundleShortVersionString` igual à versão do Cargo;
    10. com `DMG`: o `.dmg` monta (`hdiutil attach -nobrowse -readonly`) e tem o mesmo `.app`. As conferências de assinatura e notarização do `.dmg` são da Task 8.
- [ ] **Step 4: Verificar no `macos-15`** (job novo `package-macos` em `.github/workflows/package.yml`; `workflow_dispatch` e PR com filtro de caminho em `scripts/macos/**`, `scripts/release/**`, `src-tauri/tauri*.json*`, `src-tauri/Cargo.toml`):
  - o CrispASR vem do cache (`actions/cache`, chave com o `COMMIT` do `build-crispasr.sh`) e entra por `--crispasr`;
  - `bunx tauri build --target aarch64-apple-darwin --bundles app --config "$(sh scripts/macos/stage-bundle.sh "$RUNNER_TEMP/stage" --crispasr …)"` (sem chave de updater até a Task 5 ligar `createUpdaterArtifacts`);
  - `verify-macos.sh APP DMG` passa;
  - registrar no PR o tamanho do `.app`, o do `crispasr` e o do `.dmg` (decisão 7);
  - **o `.app` de release acha os próprios ajudantes:**
    - `cargo test -p linea` **sem** `control` roda no `package-macos` (o único job que roda `release_takes_the_helpers_from_the_bundle`; o `ui.yml` só usa `--features control`);
    - o `Contents/MacOS/linea` de release parte por 15 s (no CI pode abrir janela; só a máquina de quem desenvolve não pode), com o stderr num arquivo;
    - o log tem a linha `mediaremote adapter: <caminho dentro do .app>` e não tem `no system source`;
    - o stderr do `Contents/MacOS/linea` de release tem a linha `mediaremote adapter: …` **porque agora há assinante no release**. Sem este plano, ela não apareceria.
  - **O `.app` com `control` ainda reconhece a própria página:** o mesmo layout, montado com `--features control`, roda `ytmusic.e2e.test.ts` pelo `run-app.ts` com `LINEA_APP_BIN`, `LINEA_E2E_SYSTEM=1` e `LINEA_YTMUSIC_STORED=1`. É o único lugar que mede o `source` que o MediaRemote dá a uma página de dentro de um `.app`;
  - **O teste de partida do release não chega ao YouTube:** o release abre no Início, que carrega a página de verdade, e não tem seam para trocá-la. No CI, o passo aponta `music.youtube.com` e `accounts.google.com` para `127.0.0.1` no `/etc/hosts` da máquina descartável, antes de abrir o app; o mesmo nas partidas do release no Linux e no Windows;
  - o `ui.yml`, sem mudança no passo de build, continua verde;
  - o `release-guard` do Linux continua verde com as duas variáveis novas na lista.
  - **No Mac de quem desenvolve** pode-se montar o mesmo pacote (`nice -n 10`), sem abrir o app; o `.dmg` sai do `scripts/release/make-dmg.sh`, que escreve a janela dele sem abrir o Finder: o `verify-macos.sh` não o abre. O CrispASR vem do CI, e só entra se o `minos` e o commit baterem.
- [ ] **Step 5:** commit `feat(mac): adapter e CrispASR dentro do .app, caminho escolhido pelo tipo de build`.

### Task 3: Linux: `.deb` com os codecs e AppImage com o GStreamer, provados num contêiner limpo

**Files:**
- **Create:**
  - `scripts/release/verify-linux.sh DEB APPIMAGE`;
  - `scripts/release/linux-clean.Dockerfile`:
    - `ubuntu:24.04`, com `apt-get update` e `DEBIAN_FRONTEND=noninteractive`;
    - só `xvfb`, `dbus`, `dbus-x11`, `curl`, `ca-certificates`, o `bun` fixado e as bibliotecas de base que o AppImage deixa de fora de propósito (a lista de exclusão do `linuxdeploy`): `libgl1`, `libegl1`, `libgl1-mesa-dri`, `libgbm1`, `libfontconfig1`, `libfreetype6`, `libx11-6`, `libx11-xcb1`, `libxcb1`, `libasound2t64`;
    - a lista final é a que o AppImage pedir no primeiro run (`ldd` dos `.so` do `squashfs-root` dentro do contêiner), registrada no Dockerfile;
    - o último passo confere que `dpkg -l '*gstreamer*'` não lista nada instalado.
- **Modify:**
  - `scripts/headless/run-linux.sh`: o `LINEA_APP_BIN` que já existe (plano 5, Task 8; ele roda outro build no lugar de `target/debug/linea` e passa ao comando `LINEA_APP_PID`, que para um AppImage é o do lançador, e o pid do app é o `control.pid` do estado) ganha o caso do AppImage. Quando ele termina em `.AppImage`, o script exporta `APPIMAGE_EXTRACT_AND_RUN=1` e roda o próprio arquivo `.AppImage`, não um `squashfs-root/AppRun` extraído. Só assim o runtime do AppImage define `APPIMAGE`, que o updater usa para achar o arquivo a substituir (a documentação do builder do plugin, `updater.rs:288`, e `tauri-utils-2.11.0/src/lib.rs:293`). Sem `LINEA_APP_BIN`, nada muda. Com um binário que não é AppImage, nada muda em relação ao plano 5. Não se cria uma segunda variável.
  - `.github/workflows/package.yml`: job `package-linux` em `ubuntu-24.04` (decisão 6).

- [ ] **Step 1: Testes que falham:**
  - `verify-linux.sh` sobre o `.deb`:
    - `dpkg-deb -f DEB Depends` contém os três pacotes;
    - `dpkg-deb -x` e `guard.sh` no `usr/bin/linea`.
  - `verify-linux.sh` sobre o AppImage:
    - `--appimage-extract` e `guard.sh` no `usr/bin/linea`;
    - os plugins `libgstlibav.so`, `libgstmatroska.so`, `libgstisomp4.so`, `libgstvpx.so`, `libgstopus.so` e `libgstaom.so` existem dentro do `squashfs-root` (a lista exata dos `.so` é registrada no PR; o `libgstdav1d.so` não existe no 24.04).
  - **Licença do que vai junto:** registrar `ffmpeg -version` da máquina de build (se tem `--enable-gpl`) e a lista dos `.so` embutidos (decisão 6).
- [ ] **Step 2:** `package-linux` falha antes da config da Task 1 (sem `depends`, sem plugins).
- [ ] **Step 3:** a montagem com `bunx tauri build --bundles deb,appimage` em `ubuntu-24.04`, com os pacotes de build do `ci.yml` mais os cinco do GStreamer (`-base`, `-good`, `-bad`, `-libav`, `-gl`).
- [ ] **Step 4: Prova em máquina limpa.**
  - **No CI:**
    - no contêiner de `linux-clean.Dockerfile`, `apt-get update && apt-get install -y ./linea_*.deb` instala os três codecs como dependência (`dpkg -s gstreamer1.0-libav`);
    - num contêiner novo do mesmo Dockerfile, o AppImage de release parte sob Xvfb (`APPIMAGE_EXTRACT_AND_RUN=1`, o arquivo `.AppImage`), fica vivo 20 s e o log não tem `panic` nem `GStreamer` com erro de plugin faltando. Isso só prova que ele abre;
    - **que ele toca** quem prova é um AppImage igual, com `control`, no mesmo contêiner: `page-audio.e2e.test.ts` e `ytmusic.e2e.test.ts` pelo `run-linux.sh` com `LINEA_APP_BIN`. A página falsa tem uma fonte de mídia de verdade (WebM/Opus), decodificada só com o que veio no AppImage, sem rede.
  - **Na máquina Linux de testes (IP residencial, a mesma do plano 5):**
    - um AppImage montado com `--features control` e o mesmo layout;
    - no contêiner limpo, `LINEA_APP_BIN=<cópia gravável de Linea_*.AppImage> LINEA_E2E=1 LINEA_E2E_YOUTUBE=1 LINEA_SYNC_OFFLINE=0 sh scripts/headless/run-linux.sh "bun test tests/e2e/player-youtube.e2e.test.ts"` passa (com os exemplos `transcribe` e `probe` compilados, e `LINEA_E2E_RUNTIME_DIR`, como no `AGENTS.md`): a página do YouTube Music toca só com o GStreamer do AppImage (Opus, e o clipe em VP9 ou AV1);
    - o mesmo teste prova o `OwnIdentity` no app empacotado (plano 5, Task 8, Step 3): no Linux, o `source` é `mpris:org.webkit.app-<sha256 do executável>`, com o executável de dentro da extração do AppImage, que muda a cada partida e é recalculado na partida (plano 5, linha 355). O `OwnIdentity` do AppImage é conferido pelo `control.pid` do estado, já que o `LINEA_APP_PID` é o do lançador.
  - **Separar a causa de uma falha:** o WebKitGTK da API GTK 3 não liga o sandbox (bubblewrap) sem o app pedir, e nem o wry nem o Linea pedem; se mesmo assim ele aparecer no log, dentro de um contêiner ele pode falhar por si, com ou sem codecs. O step registra à parte o erro do processo do WebKit (`WebKitWebProcess`, `bwrap`) e o do GStreamer (`GST_DEBUG=2`), para uma falha de sandbox não ser lida como "GStreamer faltando". O contêiner roda com `--security-opt seccomp=unconfined` só se o erro for do `bwrap`, e o step diz isso.
  - **Se o AppImage não abrir no Ubuntu 24.04** (a restrição de namespaces sem privilégio do AppArmor atinge o sandbox do WebKitGTK; não medido): registrar o erro e levar ao dono, sem contorno silencioso.
- [ ] **Step 5:** commit `feat(linux): .deb com os codecs do player e AppImage com GStreamer, provados em contêiner limpo`.

### Task 4: Windows: instalador NSIS com o runtime do Visual C++, provado numa máquina sem ele

**Files:**
- **Create:**
  - `src-tauri/windows/hooks.nsh`: `NSIS_HOOK_POSTINSTALL` (chave `installerHooks`, `tauri-utils-2.11.0/src/config.rs:1236`):
    - `!include "x64.nsh"`; a conferência dos DLLs roda entre `${DisableX64FSRedirection}` e `${EnableX64FSRedirection}`. O instalador é de 32 bits (Global Constraints, "Alvos"): sem isso, `$SYSDIR` seria o `SysWOW64`, que guarda os DLLs de 32 bits, e o hook erraria nos dois sentidos (pediria UAC a cada atualização numa máquina que tem o runtime de 64 bits, ou pularia a instalação numa máquina que só tem o de 32);
    - se faltar algum DLL da lista (hoje `MSVCP140.dll`, `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` e `VCOMP140.dll`; mais os da lista do `llama-server` do plano 6, Global Constraints, "Windows"), roda `ExecShellWait "runas" "$INSTDIR\vc_redist.x64.exe" "/install /quiet /norestart"`. O `vc_redist` exige administrador, e o instalador em `currentUser` não é elevado: um `ExecWait` falharia com o erro 740 (`ERROR_ELEVATION_REQUIRED`) sem mostrar o UAC; o `runas` mostra o UAC;
    - o `ExecShellWait` não devolve o código de saída. O resultado é julgado **conferindo de novo os DLLs da lista** no `System32` de 64 bits, a mesma regra do app (`system.rs`), e não pelo código;
    - se continuar faltando, avisa com `MessageBox MB_OK|MB_ICONINFORMATION "…" /SD IDOK` (o `/SD` faz o aviso não travar uma instalação `/S` nem a atualização `passive`) e segue: o app abre, e a sincronia mostra `unavailable("windows-runtime")`;
    - no fim, apaga o `vc_redist.x64.exe` de `$INSTDIR`;
    - `NSIS_HOOK_POSTUNINSTALL`: com a caixa "apagar os dados do app" marcada (`$DeleteAppDataCheckboxState = 1` e `$UpdateMode <> 1`, a mesma condição do modelo do Tauri), apaga também `$LOCALAPPDATA\linea\Linea` e `$APPDATA\linea\Linea`. O modelo só apaga as pastas com o nome do `identifier` (as do WebView2); o cache do Linea (o modelo de voz tem 504 MB) mora noutra (`linea_core::cache_root`), que ainda por cima fica **dentro** de `$INSTDIR` (`%LOCALAPPDATA%\Linea`, sem diferença de maiúsculas). Uma atualização nunca passa por aqui. Só essas duas pastas, escritas por inteiro no hook, e o `$LOCALAPPDATA\linea` e o `$APPDATA\linea` de cima só saem vazios (`RMDir` sem `/r`): nada que não seja do Linea é apagado;
    - o recurso vai para a raiz de `$INSTDIR` pelo mapeamento abaixo. Conferir no primeiro build NSIS e, se o bundler o puser noutro lugar, mudar o hook, o mapeamento e o `verify-windows.ps1` juntos. Conferir também que o NSIS que o bundler baixa tem `ExecShellWait` (NSIS 3.03 ou mais novo).
  - `src-tauri/tauri.bundle-windows.conf.json.in`: `bundle.resources: {"@REDIST@": "vc_redist.x64.exe"}` e `bundle.windows.nsis.installerHooks: "windows/hooks.nsh"`;
  - `scripts/release/stage-windows.ps1 OUT`:
    - baixa o `vc_redist.x64.exe` da URL permanente da Microsoft e confere o sha256 fixado no próprio script (versão e hash registrados no comentário; quando a Microsoft trocar o arquivo, o job falha e o hash é atualizado num PR);
    - escreve `OUT/tauri.bundle-windows.conf.json` a partir do modelo, com o caminho do arquivo baixado, e imprime o caminho dele (como o `stage-bundle.sh` do Mac);
  - `scripts/release/verify-windows.ps1 INSTALLER`;
  - `scripts/release/nsis-hook.test.ts`.
- **Uma instância só**, nos três sistemas (no Mac o LaunchServices só cuida de uma mesma cópia do app: uma no volume do `.dmg` e outra em Aplicativos abriam as duas). Fechar a janela esconde o Linea na bandeja; quem o abre de novo pelo menu ou pelo atalho, e no GNOME sem bandeja não há outro jeito, abriria hoje um segundo Linea, com a mesma fila gravada por dois processos e um deles vivo durante a atualização. `tauri-plugin-single-instance`, só no release: a segunda partida mostra a janela da primeira (`player::window::show_main`) e sai. O build `control` não o registra (os e2e abrem vários, cada um na sua porta), nem um release com `LINEA_CONFIG_DIR` próprio (o app de quem o abre lado a lado, com a sua fila), nem o `tauri dev`: a regra é uma função testada, `one_instance(control, dev, own_config)`. Teste: `a_second_start_shows_the_first` (a função que o plugin chama) e, no `verify-windows.ps1`, no contêiner do Linux e no `opens-macos.sh` (só nas máquinas da CI), duas partidas deixam um processo só; no Windows e no Mac, com a janela da primeira na frente.
- **Modify:** `.github/workflows/package.yml` (job `package-windows`, `windows-2025`, com `bunx tauri build --bundles nsis --config "$(pwsh scripts/release/stage-windows.ps1 $RUNNER_TEMP/stage)"`).

- [ ] **Step 1: Testes que falham:**
  - `nsis_hook_lists_the_same_dlls_as_the_sync`: os DLLs que o `hooks.nsh` confere são exatamente a união dos DLLs do Visual C++ (`MSVCP*`, `VCRUNTIME*`, `VCOMP*`, `CONCRT*`) de `WINDOWS_RUNTIME_DLLS` em `crates/linea-sync/src/asr/system.rs` e da lista do `llama-server` do plano 6, as duas lidas do fonte Rust pelo teste, onde estiverem depois do plano 6 (ele move a conferência para `crates/linea-runtime`, linha 312 de lá); sem os DLLs do Media Foundation nem os que não são do Visual C++.
  - `nsis_hook_checks_the_64_bit_system_dir`: o `hooks.nsh` inclui `x64.nsh` e toda conferência de DLL fica entre `DisableX64FSRedirection` e `EnableX64FSRedirection`.
  - `nsis_hook_elevates_and_rechecks`: o `vc_redist` é chamado por `ExecShellWait "runas"`, nunca por `ExecWait`, e depois dele há uma segunda conferência dos DLLs.
  - `nsis_hook_never_blocks_a_silent_install`: todo `MessageBox` do hook tem `/SD`.
  - `uninstall_with_the_data_box_takes_the_cache`: o `NSIS_HOOK_POSTUNINSTALL` só apaga dentro das duas condições, e as pastas são as de `ProjectDirs::from("app", "linea", "Linea")`; o `verify-windows.ps1` confere com um arquivo no cache: a desinstalação comum o deixa, a com `/DELETEAPPDATA` o apaga, a atualização por cima o deixa.
  - `the_redist_is_pinned`: `stage-windows.ps1` tem um sha256 de 64 dígitos hexadecimais e recusa um arquivo que não bate.
  - `verify-windows.ps1`:
    - instala em silêncio (`INSTALLER /S`) num diretório temporário do usuário;
    - `linea.exe` existe;
    - `the_hook_covers_the_app_imports`, uma guarda de subconjunto: os DLLs do Visual C++ (`MSVCP*`, `VCRUNTIME*`, `VCOMP*`, `CONCRT*`) que o `linea.exe` instalado importa estão todos contidos na lista do `hooks.nsh`; um import fora dela reprova. Os imports vêm do `dumpbin /dependents`, que não está no PATH do `windows-2025`: o script o acha pelo `vswhere.exe` no caminho fixo do instalador do Visual Studio (`${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find "VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe"`) e reprova se não achar. O runner tem o VSWhere 3.1.7 e o Visual Studio Enterprise 2022 com esse componente (`images/windows/Windows2025-Readme.md` do `actions/runner-images`). Os nomes são comparados sem diferenciar maiúsculas de minúsculas (o `dumpbin` escreve `VCRUNTIME140.dll`, e a lista pode ter outra grafia);
    - `guard.sh` (por `bash`) no `linea.exe` instalado;
    - nenhum `vc_redist.x64.exe` sobra em `$INSTDIR`;
    - desinstala em silêncio.
- [ ] **Step 2:** falham.
- [ ] **Step 3:** implementar. A versão `staticVCRuntime` do próprio `linea.exe` fica no padrão do Tauri (`tauri-utils-2.11.0/src/config.rs:4506-4510`). O hook existe para os servidores que importam esses DLLs: o CrispASR (`system.rs`, comentário das linhas 1–3) e o `llama-server` do plano 6.
- [ ] **Step 4: Prova numa máquina sem o runtime** (aceitação interativa, não CI):
  - O `windows-2025` do GitHub e a VM Windows de testes já têm o redistributable (a VM o instalou na recriação), então lá o hook só exercita o caminho "já tem": sem UAC.
  - O caminho "falta" pede um clique de gente no UAC (e o UAC não aparece numa sessão sem área de trabalho), então ele é uma aceitação feita **pelo dono**, uma vez, num instantâneo da VM Windows de testes sem o redistributable (ou numa VM nova sem ele):
    - o instalador de release, rodado por um usuário comum (não de um shell já elevado, que pularia o caminho do UAC), pede UAC uma vez e instala o redistributable;
    - os DLLs da lista aparecem em `System32`;
    - uma segunda instalação por cima (como faz a atualização) não pede UAC.
  - Registrar se o SmartScreen apareceu no instalador baixado pelo navegador (esperado: sim, sem Authenticode).
- [ ] **Step 5:** commit `feat(windows): instalador NSIS instala o runtime do Visual C++ quando falta`.

### Task 5: O updater dentro do app: baixa sozinho, instala na saída

**Files:**
- **Create:**
  - `src-tauri/src/update.rs`: a política, a regra de saída, a agenda e o `Pending`;
  - `src-tauri/src/app_exit.rs`: `app::quit(app, reason)`, o caminho único de saída do app;
  - `src/lib/update.ts`, `src/lib/update.test.ts`, `src/lib/UpdateNotice.svelte`: o aviso na janela, que existe só em `NotifyOnly` (`.deb`, ou `.app`/AppImage numa pasta só de leitura): um GNOME sem extensão de bandeja não mostra a bandeja (`window.rs:27`), e `NotifyOnly` é o único caso em que a pessoa tem de agir.
- **Modify:**
  - `src-tauri/Cargo.toml`:
    - `tauri-plugin-updater = "2.14.1"`, a versão lida para este plano. O reinício usa o `AppHandle::request_restart` do próprio `tauri` (`tauri-2.13.0/src/app.rs:723-733`), sem `tauri-plugin-process`;
    - `tempfile = "3"` passa de `[dev-dependencies]` para `[dependencies]` (o arquivo do `Pending`; hoje só os testes o usam, `src-tauri/Cargo.toml:43-44`);
    - `libc = "0.2"` em `[target.'cfg(unix)'.dependencies]` (o `access(W_OK)`);
    - `objc2 = "0.6"`, `objc2-app-kit = { version = "0.3", default-features = false, features = ["std", "NSApplication", "NSResponder"] }` (o `terminate` e o `sharedApplication` ficam no módulo `NSApplication`, e a classe só existe com `NSResponder`, `objc2-app-kit-0.3.2/src/generated/NSApplication.rs:449` e `:483`; sem os padrões, não entram o `objc2-core-video` nem o resto do AppKit, como o tao já faz, `tao-0.38.0/Cargo.toml:328-359`) e `dispatch2 = "0.3"` em `[target.'cfg(target_os = "macos")'.dependencies]`, opcionais e ligados só pela feature `control` (`control = ["dep:objc2", "dep:objc2-app-kit", "dep:dispatch2"]`): só a rota `quit?as=system` os usa. As versões são as que o `Cargo.lock` já resolve pelo tao (`objc2` 0.6.5, `objc2-app-kit` 0.3.2, `dispatch2` 0.3.1, `libc` 0.2.191, `tempfile` 3.27.0);
  - `src-tauri/src/lib.rs`: o `RunEvent::Exit` chama `update::on_exit(SystemExit)` quando nenhuma razão nossa foi registrada antes;
  - `src-tauri/src/window.rs`:
    - o item "Sair do Linea" passa a chamar `app::quit(app, Quit)`. A âncora antiga (`window.rs:36`, `app.exit(0)`) está velha: depois do plano 5, o "Sair" da bandeja chama `player::window::quit` (`src-tauri/src/window.rs`), e é essa chamada que `app::quit` absorve;
    - `app::quit` chama `player::window::before_exit` **antes** de `exit_action`, e absorve o `player::window::quit` do plano 5: um dono só para a saída. No Windows, o `Install` sai de dentro do plugin (`updater.rs:1050`) e nem `ExitRequested` nem `Exit` disparam, então sem isso `before_exit` nunca rodaria e sair com atualização pendente perderia a posição do player (além do limite de 10 s da gravação periódica). `before_exit` continua idempotente, então o `ExitRequested`/`Exit` que vier depois não grava de novo;
    - `tray_labels` vira uma struct com os textos novos em pt-BR e inglês;
    - itens novos: "Procurar atualizações automaticamente" (`CheckMenuItem`, liga e desliga `check_updates`); "Atualização pronta: reinicie para aplicar" (desabilitado, só em `ready`) com "Reiniciar agora" logo abaixo; "Linea {versão} disponível: ver novidades" (só em `available`, abre a página);
    - os itens são criados uma vez e só mudam (`set_text`, `set_enabled`, `insert`/`remove` no mesmo `Menu`), como o `SignOut` de hoje: refazer o menu com `set_menu` deixaria o `SignOut` guardado apontando para um item que saiu;
  - `src-tauri/src/settings.rs`, `tools/linea-ctl.ts`, `tools/linea-ctl.test.ts`;
  - `src-tauri/src/control/server.rs`: o `handle` passa a devolver, além de `(status, payload)`, uma ação opcional para depois da resposta (`AfterResponse`); o laço roda a ação só depois que `request.respond(response)` volta. Hoje o `handle` roda antes do `respond` (`control/server.rs:126-135`), e um `app::quit` disparado ali poderia encerrar o processo antes de o `202` sair;
  - `scripts/release/forbidden-strings.txt`: `LINEA_UPDATER_URL` e `LINEA_UPDATER_POLICY`;
  - `src-tauri/tauri.conf.json`:
    - no commit da chave do dono, e não antes (Global Constraints, "Chaves do updater"): `bundle.createUpdaterArtifacts: true`, `plugins.updater.pubkey` e `plugins.updater.requireSignedVersion: true`, com o que segue. Até lá esse bloco inteiro mora em `src-tauri/tauri.updater-test.conf.json.in`, com o lugar da pública descartável;
    - `plugins.updater.endpoints: ["https://github.com/gabrielaguiar96/linea/releases/latest/download/latest.json"]`;
    - `plugins.updater.windows.installMode: "passive"`;
  - `.github/workflows/package.yml`: cada job de pacote gera uma chave descartável e passa a pública por `--config` (Global Constraints);
  - `src/App.svelte` (onde o aviso do `.deb` aparece), `src/lib/i18n.ts`;
  - `scripts/release/release-config.test.ts`;
  - `THIRD_PARTY.md`, se o plugin trouxer código de terceiros fora da família Tauri.

**Interfaces:**
- **Produces:**
  - `enum UpdatePolicy { SelfUpdate, NotifyOnly, Off }` e `fn policy(bundle: Option<BundleType>, exe: &Path, is_dev: bool, writable: bool) -> UpdatePolicy`:
    - `is_dev` (`tauri::is_dev()`) → `Off`;
    - `App` → `SelfUpdate` só se `exe` estiver em `<qualquer>.app/Contents/MacOS/<arquivo>` e `writable`; dentro de um `.app` sem `writable` → `NotifyOnly`; fora de um `.app` → `Off` (o `bundle_type()` dá `App` para qualquer binário de Mac sem marcador);
    - `AppImage` → `SelfUpdate` com `writable`, senão `NotifyOnly`;
    - `Nsis` → `SelfUpdate` (instalado em `currentUser`, sempre numa pasta do usuário);
    - `Deb` → `NotifyOnly`;
    - `None` e o resto → `Off`.
    - `writable` é calculado na partida e de novo imediatamente antes de cada `install`, por `access(W_OK)` (`libc`), sem criar arquivo nenhum, e muito menos dentro do bundle assinado:
      - **Mac:** o próprio `Linea.app` (`exe/../../..`, três níveis acima de `Contents/MacOS/linea`) **e** a pasta que o contém (`exe/../../../..`, por exemplo `/Applications`). A troca de bundles renomeia o `.app` entre pastas, o que pede escrita nos dois; um `Linea.app` de `root` com `0755` dentro de um `/Applications` `0775 root:admin` falha no primeiro, e um `.app` transladado falha no segundo. Sem eles, o plugin cairia no `PermissionDenied` e pediria senha (`updater.rs:1561-1600`);
      - **AppImage:** a pasta de `$APPIMAGE`, onde o plugin move o atual e grava o novo (`updater.rs:1240-1312`).
  - `enum ExitReason { Quit, RestartNow, SystemExit }`, `enum ExitAction { Install, InstallAndRestart, Discard, Nothing }` e `fn exit_action(os: Os, reason: ExitReason, has_pending: bool) -> ExitAction`: a tabela "Instalação na saída", em Global Constraints, e nada além dela.
  - `app::quit(app, reason)`: só na thread principal (`debug_assert` pelo id da thread). Grava a razão (para o `RunEvent::Exit` não aplicar de novo), confere `writable` de novo, executa a `exit_action` e depois `app.exit(0)` ou `app.request_restart()`. No Windows, o `Install` não volta: o plugin sai com `exit(0)` depois de abrir o instalador (`updater.rs:1050`).
  - `Pending { update: tauri_plugin_updater::Update, file: tempfile::NamedTempFile }`, com o arquivo em `<cache do app>/updates/`. A instalação lê o arquivo e chama `install(bytes)`, que confere a assinatura de novo (`updater.rs:921-925`).
  - `UpdateState` (serde camelCase):
    - `{ current: String, policy, status }`;
    - `status`:
      - `idle`, `checking`, `upToDate`;
      - `downloading { version, percent }`;
      - `ready { version }`: o pacote conferido está no arquivo do `Pending`;
      - `available { version, notes, url }`: só com `NotifyOnly`;
      - `failed { reason: "network" | "signature" | "manifest" }`;
    - `url` é a página da release, `https://github.com/gabrielaguiar96/linea/releases/tag/v{version}` (o `latest.json` só traz as URLs dos pacotes);
    - uma instalação que falha na saída não tem estado (o app está saindo): vai para o log.
  - **A agenda, com a fonte de atualização injetada** (`trait UpdateSource { check, download }`, implementada pelo plugin e por um falso nos testes):
    - primeira checagem 30 s depois da partida, depois a cada 6 h, só com `check_updates` (relido do disco a cada vez) e `policy != Off`;
    - `SelfUpdate`: versão nova → `downloading` → `ready`. Com uma falha, `failed` e nenhum `Pending`. Uma versão mais nova que a do `Pending` troca o `Pending` só quando o download dela termina;
    - `NotifyOnly`: versão nova → `available`, sem `download`;
    - nenhuma mudança de estado abre janela ou diálogo, nem mexe no player.
  - **`NotifyOnly` sabe a versão pelo `check()` do plugin.** Numa instalação `.deb`, o plugin procura `linux-x86_64-deb` e depois `linux-x86_64` (`updater.rs:746-760`); a Task 6 garante a chave simples `linux-x86_64` no `latest.json`, então o `check()` acha a versão. O `NotifyOnly` lê só `version` e `body` do resultado e nunca chama `download` nem `install` (num `.deb`, o plugin chamaria `pkexec dpkg -i`, `updater.rs:1329-1390`).
  - **Comandos Tauri** (o webview não recebe `updater:*`):
    - `update_state() -> UpdateState`;
    - `update_open_release()`: só em `available`; abre `url` pelo abridor do plano 5 (`player::window`), que no build `control` grava em `state.control.openedUrls` em vez de abrir;
    - evento `linea://update` a cada mudança, só para a página do Linea (`emit_to("main", …)`): a janela tem outros webviews, de terceiros;
    - os comandos novos entram nos dois `generate_handler!` de `lib.rs`, e nenhuma capability os dá à página do YouTube Music.
  - `Settings.check_updates: bool`:
    - dono: o Rust. Liga e desliga pelo item da bandeja, que mostra a marca do estado. Desligar descarta o `Pending` e para a agenda;
    - o `set_settings` (chamado pela UI com o objeto inteiro, `src/App.svelte:140`) **preserva** o `check_updates` que está no disco: a UI não conhece esse campo e o apagaria (`set_settings`, `settings.rs:46`, grava o que recebe, `settings.rs:36`);
    - ler, trocar e gravar é uma operação só, sob um `Mutex` do módulo: a bandeja e a tela gravam o mesmo arquivo de threads diferentes;
    - o `Default` é escrito à mão, com `check_updates: true` (decisão 2), porque o `#[serde(default)]` do contêiner usa o `Default` da struct.
  - **Endpoint:**
    - no release, o do `tauri.conf.json`;
    - no build `control`, `LINEA_UPDATER_URL` pelo `updater_builder().endpoints(...)` do plugin; sem a variável, `policy` vira `Off`.
    - O teste do build `control` força a política por `LINEA_UPDATER_POLICY=self|notify`, porque o binário de `cargo build` não tem tipo de bundle. Essa variável também é só do `control`.
  - **Rotas de controle** (o servidor atende um pedido por vez, `control/server.rs:126-135`, então nenhuma rota espera a tarefa que dispara):
    - as que esperam rede (`update/check`, `update/open`) disparam a tarefa em `tauri::async_runtime::spawn` e respondem `202` na hora;
    - as que saem do app (`quit`, `quit?as=system`, `update/restart`) devolvem `202` e uma ação `AfterResponse`, que o laço do servidor executa só depois que `request.respond(response)` volta;
    - `GET update` → `UpdateState`;
    - `POST update/check` → `202`;
    - `POST update/restart` → `202` e, depois da resposta, `app::quit(app, RestartNow)` na thread principal: o mesmo caminho do item "Reiniciar agora";
    - `POST update/open` → `202`, e depois `update_open_release`: o mesmo caminho do botão "Ver novidades" e do item da bandeja;
    - `POST quit` → `202` e, depois da resposta, `app::quit(app, Quit)` na thread principal: o mesmo caminho do item "Sair do Linea";
    - `POST quit?as=system` (só no Mac, só no `control`) → `202` e, depois da resposta, `dispatch2::DispatchQueue::main().exec_async(...)` com `NSApplication::sharedApplication(MainThreadMarker::new().unwrap()).terminate(None)` dentro. A fila principal do GCD roda o bloco na thread principal, **fora** do callback do tao (`dispatch2-0.3.1/src/queue.rs:108-144`); **nunca** por `AppHandle::run_on_main_thread`, que travaria (Global Constraints, "Instalação na saída"). É o mesmo caminho do Cmd-Q, que passa pelo `applicationWillTerminate:` e chega ao `RunEvent::Exit` como `SystemExit`. Existe porque um `osascript` mandando `quit` a outro app depende da permissão de Automação do TCC (o erro `-1743`), que o Mac do GitHub não garante.
  - **`linea-ctl`:** `update`, `update check`, `update restart`, `update open`, `quit`, `quit --as-system` e `wait --update <status>`.
  - **UI:** `updateNotice(state: UpdateState, locale) -> { text, action } | null`: aviso só em `available`, que só existe em `NotifyOnly` ("Linea {versão} disponível" e o botão "Ver novidades"); em qualquer outro estado, `null`. O aviso segue os componentes do redesenho (`docs/plans/2026-12-16-redesenho-visual.md`), nunca sobre a letra nem sobre o lugar do clipe (`src/player/layout.ts`), e o desenho passa pelo dono antes do código.

- [ ] **Step 1: Conferir que o `Cargo.lock` resolveu o `tauri-plugin-updater` 2.14.1**, a versão em que este plano leu `download`, `verify`, `install`, `restart_after_install`, as chaves do `latest.json`, o `pkexec` do `.deb`, o `exit(0)` do Windows e o `APPIMAGE` (`updater.rs:288`). Se resolveu outra versão, reler esses pontos no fonte de `~/.cargo/registry` (sem compilar no Mac) e mudar no mesmo PR a regra que tiver mudado.
- [ ] **Step 2: Testes que falham:**
  - **Rust** (`update.rs`):
    - `deb_installs_only_notify`;
    - `deb_learns_the_new_version` (`#[cfg(target_os = "linux")]`: o plugin procura a chave do sistema em que foi compilado, `darwin-aarch64` no Mac e `windows-x86_64` no Windows, `updater.rs:753-760`, e um `latest.json` só com `linux-x86_64` daria `TargetsNotFound` neles): com `NotifyOnly` e um `latest.json` local da 0.0.2 só com a chave `linux-x86_64`, o estado vira `available { version: "0.0.2" }` sem nenhum pedido de pacote. O endpoint `http://` local passa porque `cargo test` compila com `debug_assertions`, em que o plugin só avisa (`config.rs:198-221`);
    - `bundles_that_replace_themselves_self_update` (`App` dentro de `/A/Linea.app/Contents/MacOS/linea`, `AppImage`, `Nsis`, todos com `writable`);
    - `an_unwritable_install_dir_only_notifies` (`App` dentro de um `.app` e `AppImage`, sem `writable`);
    - `mac_writable_checks_the_bundle_and_its_parent` (`cfg(unix)`): numa pasta temporária com `Linea.app/Contents/MacOS/linea`, tirar a escrita do `Linea.app` ou da pasta de cima dá `false`; com as duas, `true`; e nenhum arquivo é criado dentro do `.app`;
    - `exit_rechecks_writable`: com `Pending` e `writable` falso no momento da saída, a ação é `Discard` e o `install` da fonte falsa não é chamado;
    - `a_bare_mac_binary_is_off`: `App` com `exe = /x/target/release/linea` dá `Off`;
    - `dev_is_off`: `is_dev == true` dá `Off` com qualquer tipo;
    - `no_bundle_means_off`;
    - `exit_action_follows_the_table`: as nove células da tabela, com `Pending`;
    - `linux_never_installs_on_session_end`: Linux com `SystemExit` dá `Discard`, e o código de saída do `SIGTERM` continua 143 (o e2e `a_sigterm_saves_the_position_and_exits_143` não muda);
    - `no_updater_config_means_off`: sem `plugins.updater`, o app parte, o plugin não é registrado e a política é `Off`;
    - `windows_never_installs_on_session_end`: Windows com `SystemExit` dá `Discard`;
    - `nothing_pending_means_plain_exit`: sem `Pending`, `Nothing` em todo sistema e razão;
    - `a_new_version_downloads_without_asking`: com a fonte falsa, a agenda vai de `checking` a `downloading` a `ready { version: "0.0.2" }` sem nenhum comando da UI;
    - `a_failed_download_keeps_nothing`: um erro de rede e um de assinatura dão `failed`, nenhum `Pending` e nenhum arquivo em `updates/`; a checagem seguinte, com a fonte boa, chega a `ready`;
    - `a_newer_version_replaces_the_pending_one`: e o arquivo da versão anterior some;
    - `turning_off_discards_the_pending_update`: e o arquivo some;
    - `startup_clears_leftover_packages`: um arquivo em `updates/` de uma sessão anterior é apagado na partida;
    - `control_without_an_url_never_checks`: com `control` e sem `LINEA_UPDATER_URL`, a agenda não dispara nenhuma checagem.
  - **Rust** (`settings.rs`):
    - `check_updates_defaults_to_on`, e um `settings.json` antigo, sem o campo, carrega com `true`;
    - `set_settings_preserves_check_updates`: com `check_updates: false` no disco, um `set_settings` vindo da UI sem o campo mantém `false`.
  - **Rust** (`window.rs`): `tray_speaks_the_system_language` ganha os textos novos, em pt-BR e em inglês.
  - **Rust** (`app_exit.rs`): `quitting_with_a_pending_install_saves_the_player_first`: com um `Pending` e o player tocando em 60 s, `app::quit(Quit)` grava ~60 s antes de chamar o `install`.
  - **TS** (`update.test.ts`):
    - `only_notify_only_shows_a_notice`: `downloading`, `ready`, `failed` e `upToDate` dão `null`;
    - `deb_offers_the_release_page`.
  - **Rust** (`control/server.rs`): `quit_responds_before_exiting`: as rotas `quit`, `quit?as=system` e `update/restart` devolvem `202` e a ação `AfterResponse` correspondente, sem executá-la dentro do `handle`.
  - **Bun** (`release-config.test.ts`): `system_quit_goes_through_the_main_queue`: o fonte da rota `quit?as=system` (`src-tauri/src/app_exit.rs`) chama `terminate` só dentro de `DispatchQueue::main().exec_async`, e nunca dentro de `run_on_main_thread`.
  - **Bun** (`release-config.test.ts`):
    - `the_updater_trusts_only_the_owner_key`: enquanto o dono não passar a chave, nenhum `tauri*.conf.json` tem `plugins.updater`; depois, a `pubkey` é a dele (o valor entra no teste) e `requireSignedVersion` é `true`;
    - `the_release_config_allows_no_insecure_transport`: nenhum `tauri*.conf.json` do repo tem `dangerousInsecureTransportProtocol`;
    - `the_endpoint_is_github_releases`;
    - `createUpdaterArtifacts === true` e `installMode === "passive"` (no modelo de teste agora, no `tauri.conf.json` depois da chave);
    - `the_webview_gets_no_updater_permission`: `capabilities/default.json` sem `updater:`.
  - **`linea-ctl.test.ts`:** os pedidos de `update`, `update check`, `update restart`, `update open`, `quit` e `quit --as-system`.
- [ ] **Step 3:** falham. **Step 4:** implementar. **Step 5:** passam (`cargo test -p linea --features control`, `cargo test -p linea` e `bun test`, no CI e na máquina Linux de testes).
- [ ] **Step 6:** commit `feat(update): baixa a versão nova em segundo plano e instala na saída do app`.

### Task 6: Workflow de release: rascunho com os pacotes, o `latest.json` e a guarda nos binários empacotados

**Files:**
- **Create:**
  - `.github/workflows/release.yml`;
  - `scripts/release/latest-json.ts` e `scripts/release/latest-json.test.ts`;
  - `scripts/release/check-version.ts` e `scripts/release/check-version.test.ts`;
  - `scripts/release/mac-signing.sh MODE`, testado por `scripts/release/mac-signing.test.ts`.
- **Modify:** `.github/workflows/package.yml`: os três jobs `package-*` viram um workflow reutilizável (`workflow_call`, com a entrada `release: boolean`), chamado pelo `package.yml` (PR, sem publicar, chave descartável) e pelo `release.yml` (tag, publicando, chave do repo).

**Interfaces:**
- **Produces:**
  - `check-version.ts TAG`: sai com 0 só se `TAG == "v" + version do Cargo`. Recusa tag com sufixo.
  - `latestJson({ version, notes, pubDate, artifacts: { path, signature }[], baseUrl? }) -> object` (na linha de comando, `--base-url`):
    - `.app.tar.gz` → `darwin-aarch64` e `darwin-aarch64-app`;
    - `.AppImage` → `linux-x86_64` e `linux-x86_64-appimage`;
    - `-setup.exe` (NSIS) → `windows-x86_64` e `windows-x86_64-nsis`;
    - as chaves simples (`{os}-{arch}`) estão **sempre** presentes: é por elas que um `.deb` acha a versão (Task 5);
    - o `url` de cada um é `{baseUrl}/{arquivo}`. O padrão de `baseUrl` é `https://github.com/gabrielaguiar96/linea/releases/download/v{version}`; o `release.yml` nunca passa `--base-url`, e só o fixture da Task 7 passa `http://127.0.0.1:17920`;
    - o `signature` é o conteúdo do `.sig`;
    - erro se faltar o `.sig` de algum, ou se vier um `.deb`.
  - O `package-linux` descarta o `*.deb.sig` que o bundler gera junto (com `createUpdaterArtifacts`, ele assina também o `.deb`) e só passa ao `publish` o `.deb`, o `.AppImage` e o `.AppImage.sig`.
  - `mac-signing.sh MODE`:
    - `adhoc` → sai com 0 só se nenhum `APPLE_*` estiver definido;
    - `developer-id` → sai com 0 só se os seis segredos das Global Constraints estiverem definidos, e grava o `.p8` num arquivo temporário (`APPLE_API_KEY_PATH` vai para o `GITHUB_ENV`);
    - vazio ou qualquer outro valor → 1, com a mensagem "set the repository variable LINEA_MAC_SIGNING to adhoc or developer-id".

- [ ] **Step 1: Testes que falham:**
  - `latest_json_maps_each_artifact_to_its_platform`;
  - `the_base_url_defaults_to_the_github_release` e `a_base_url_replaces_it`;
  - `plain_platform_keys_are_always_present`;
  - `a_missing_signature_fails`;
  - `deb_is_never_an_update_target`;
  - `the_tag_must_match_the_cargo_version` (`v0.1.0` passa, `v0.1.1` e `v0.1.0-rc.1` reprovam);
  - `mac_signing_refuses_developer_id_without_its_secrets`, `mac_signing_refuses_adhoc_with_apple_secrets`, `mac_signing_refuses_an_unknown_mode` (vazio incluído);
  - `release_runs_the_guard_on_every_package`: o `release.yml` (ou o reutilizável) chama `verify-macos.sh`, `verify-linux.sh` e `verify-windows.ps1`, e os três chamam `guard.sh`.
- [ ] **Step 2:** falham. **Step 3: Implementar o `release.yml`:**
  - `on: push: tags: ["v*"]` e `workflow_dispatch` com a entrada `tag`;
  - `permissions: contents: read` no topo; `contents: write` só no job `publish`;
  - **jobs:**
    - `check` (`check-version.ts`);
    - `package-macos`, `package-linux`, `package-windows`:
      - pelo reutilizável;
      - com `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, reprovando se vazios;
      - o Mac com `mac-signing.sh "${{ vars.LINEA_MAC_SIGNING }}"` antes do build e o CrispASR do cache;
    - `update-e2e-linux` e `update-e2e-windows` (Task 7);
    - `publish` (precisa dos três pacotes e dos dois `update-e2e`):
      - baixa os artefatos;
      - gera o `latest.json`;
      - `gh release create "$TAG" --draft --verify-tag --title "Linea $VERSION" --notes-file …` com os pacotes, os `.sig` dos três pacotes de atualização e o `latest.json`.
  - As notas vêm de `docs/releases/v{version}.md` (obrigatório; o `check` reprova sem ele).
  - **Fila do Mac:** a fila de Macs do GitHub costuma travar. Numa tag, só **um** job de Mac entra na fila (`package-macos`, com `timeout-minutes: 120`); o `update-e2e-macos` não roda em tag (Task 7). O rascunho só nasce com os três pacotes.
- [ ] **Step 4: Ensaio sem publicar.** O GitHub só aceita `workflow_dispatch` de um workflow que já está na branch padrão, e tag nenhuma sai sem o aviso do dono. Por isso o `package.yml`, no gatilho de PR, faz o caminho inteiro com a chave descartável até o último passo: junta os pacotes, gera o `latest.json`, confere que cada `url` e cada `signature` batem com os arquivos e sobe tudo como artefato (`release-dry-run`). Nenhum job de PR tem `contents: write` nem chama `gh release`.
- [ ] **Step 4b: Verificar com a tag** (só com o aviso do dono, depois do merge na `main`).
  - **Pré-requisito do dono:** a variável do repo `LINEA_MAC_SIGNING` com o valor `adhoc` (sem ela, o `mac-signing.sh` reprova o job de propósito) e os dois segredos do updater (decisão 4).
  - Um `workflow_dispatch` com `tag: v0.1.0`, sobre uma tag criada só para o ensaio (a tag e o rascunho são apagados depois, com o OK do dono), faz nascer o rascunho com:
    - `Linea_0.1.0_aarch64.dmg`, `Linea.app.tar.gz` (+ `.sig`);
    - `linea_0.1.0_amd64.deb`, `Linea_0.1.0_amd64.AppImage` (+ `.sig`);
    - `Linea_0.1.0_x64-setup.exe` (+ `.sig`);
    - `latest.json`.
  - Os nomes exatos vêm do bundler e são registrados no PR. O `latest-json.ts` casa por sufixo, não pelo nome inteiro.
- [ ] **Step 5:** commit `ci(release): rascunho de release com pacotes, latest.json e guarda nos binários empacotados`.

### Task 7: O updater de ponta a ponta, em background: baixa sem interromper, instala na saída

**Files:**
- **Create:**
  - `tests/release/update-server.ts`: um servidor HTTP local que serve um `latest.json` e um pacote a partir de uma pasta (`good/` ou `bad/`), conta os pedidos de pacote e troca de pasta por `POST /__serve?dir=good|bad`;
  - `tests/release/app-under-test.ts`: o ciclo de vida do app **por teste**, porque estes testes sobrescrevem a 0.0.1, saem e reabrem o app no meio, e cada um precisa de um ambiente próprio (`self` ou `notify`, servidor vivo ou porta fechada):
    - `install()`: uma 0.0.1 nova a cada teste, numa pasta temporária própria (Linux: cópia gravável do `.AppImage`; Mac: `ditto` do `.app`; Windows: o instalador NSIS da 0.0.1 com `/S /D=<pasta>`), mais `LINEA_CONFIG_DIR` e `LINEA_CACHE_DIR` novos;
    - `launch(env)`: parte o app com o ambiente do teste, sempre com `LINEA_YTMUSIC_URL` num endereço local onde nada responde (o Linea abre no Início, que sem isso carregaria o YouTube Music de verdade) e `LINEA_SYNC_OFFLINE=1` (AGENTS.md: todo script que roda o app para teste o define; no Linux o `run-linux.sh` já o exporta, linha 28, e no Mac e no Windows quem o define é o `launch`), e espera a CLI responder; sempre na porta padrão do controle, 17900 (`control/server.rs:17`), porque o processo reaberto pelo `request_restart` no Mac e pelo `/R` do NSIS no Windows não herda `LINEA_CONTROL_PORT` (Global Constraints). Pelo mesmo motivo, no Mac e no Windows o `launch` põe as variáveis do teste também no ambiente da sessão da máquina descartável (`launchctl setenv`; `HKCU\Environment` com o aviso `WM_SETTINGCHANGE`), e o `teardown` as tira: sem isso o app reaberto usaria a configuração padrão e abriria o YouTube Music de verdade. Se a medição no CI mostrar que o app reaberto não as recebe, vale o `/etc/hosts` da Task 2;
    - `teardown()`: `POST quit` se a CLI responder e, depois de 10 s, mata qualquer processo cujo executável esteja na pasta do teste (inclusive o reaberto, que não é filho do teste); no Windows, desinstala em silêncio; apaga a pasta;
    - recusa rodar fora de um ambiente sem tela: no Linux, sem `LINEA_HEADLESS=1` (que só o `run-linux.sh` define); no Mac e no Windows, sem `LINEA_ALLOW_WINDOWS=1`, a mesma guarda do `run-app.ts` do plano 5; neste plano, só os jobs do GitHub a definem. Assim nenhum desses testes abre janela na máquina de quem desenvolve (AGENTS.md, regra 4);
  - `tests/e2e/update.e2e.test.ts` (`LINEA_E2E_UPDATE=1`; sem ele, pula): cada teste chama `install`, `launch` e `teardown` ele mesmo;
  - `scripts/release/build-update-fixture.sh OS OUT` (em `bash`, também no `windows-2025`, com `shell: bash`; o executável e o instalador são achados pelo sufixo `.exe`/`-setup.exe`):
    - monta duas vezes o mesmo commit, com a feature `control`;
    - `--config` com `{"version":"0.0.1"}` e depois `{"version":"0.0.2"}`, junto com `{"plugins":{"updater":{"pubkey":"<pública descartável>","dangerousInsecureTransportProtocol":true}}}`. O `tauri build` compila sem `debug_assertions`, e aí o plugin recusa um endpoint `http://` com `InsecureTransportProtocol` (`config.rs:198-221`, chamado por `UpdaterBuilder::endpoints`, `updater.rs:277-285`); a chave só existe na configuração JSON do plugin, sem método no Rust. Ela entra **só** nesses dois builds de teste: `the_release_config_allows_no_insecure_transport` (Task 5) prova que nenhum arquivo do repo a tem;
    - a mesma chave descartável nos dois;
    - gera o `latest.json` da 0.0.2 por `latest-json.ts --base-url http://127.0.0.1:17920` e uma cópia com a assinatura trocada (`bad/`).
- **Modify:**
  - `scripts/headless/run-linux.sh`: o `LINEA_HEADLESS_ONLY=1` que já existe prepara o ambiente e roda o comando sem subir o app; falta só ele não exigir `target/debug/linea` nesse caso (o `update-e2e-linux` só monta AppImages). Não se cria outra variável. O teste novo fica em `run-linux.test.ts`;
  - `.github/workflows/package.yml`:
    - `update-e2e-linux` (`ubuntu-24.04`): `LINEA_HEADLESS_ONLY=1 LINEA_E2E_UPDATE=1 sh scripts/headless/run-linux.sh "bun test tests/e2e/update.e2e.test.ts"`;
    - `update-e2e-windows` (`windows-2025`) e `update-e2e-macos` (`macos-15`): `LINEA_ALLOW_WINDOWS=1 LINEA_E2E_UPDATE=1 bun test tests/e2e/update.e2e.test.ts`, direto no runner do GitHub, que é descartável e não é a máquina de ninguém;
    - os de Linux e Windows: em PR com filtro de caminho (`src-tauri/src/update.rs`, `src-tauri/src/app_exit.rs`, `scripts/release/**`, `tests/release/**`, `tests/e2e/update.e2e.test.ts`, `src-tauri/tauri*.json*`) e reutilizáveis;
    - o de Mac: em PR com o mesmo filtro e por `workflow_dispatch`; não roda em tag, para não pôr um segundo job na fila de Macs;
  - `.github/workflows/release.yml`: o `publish` passa a precisar de `update-e2e-linux` e `update-e2e-windows`.

- [ ] **Step 1: Testes que falham** (cada teste com a sua 0.0.1 nova, por `app-under-test.ts`; a 0.0.2 servida em `http://127.0.0.1:17920`; `LINEA_UPDATER_POLICY=self` e `LINEA_UPDATER_URL` apontando para o servidor, salvo onde o teste diz outra coisa; "o app saiu" quer dizer que a CLI parou de responder e nenhum processo da pasta do teste existe mais):
  - `an_update_downloads_without_interrupting`:
    - com uma reprodução falsa tocando (`fake`, plano 5), `update check` responde `202` e o estado chega a `ready { version: "0.0.2" }` sem nenhum outro comando;
    - durante e depois do download: o pid é o mesmo, `current == "0.0.1"`, `state.control.windows == 1` e a posição da reprodução falsa continua andando, sem voltar nem parar;
    - o servidor contou um pedido de pacote, e há um arquivo em `<LINEA_CACHE_DIR>/updates/`.
  - `quitting_applies_the_update`: a partir de `ready`, `quit` responde `202`, o app sai e **não reabre** (nenhum processo do app 15 s depois; no Windows, contados depois que o instalador termina). Partindo o app de novo, `GET update` dá `current == "0.0.2"`.
  - `restart_now_relaunches_on_the_new_version`: a partir de `ready`, `update restart` responde `202`, o app sai e volta (o pid muda; o teste espera a CLI responder na porta 17900) com `current == "0.0.2"`. No Mac e no Windows, o processo reaberto não é filho do teste: o teste só lê `current` dele, e o `teardown` o encerra pela pasta.
  - `a_bad_signature_installs_nothing_and_retries`:
    - com `bad/`, o estado chega a `failed { reason: "signature" }`, sem `Pending`;
    - `quit`: o app sai e o pacote instalado não mudou (sha256 do `.AppImage`, do `Contents/MacOS/linea` ou do `linea.exe` igual ao de antes);
    - partindo de novo, com o servidor trocado para `good/`, `update check` chega a `ready { version: "0.0.2" }`.
  - `an_unreachable_endpoint_is_a_quiet_failure`: com a URL numa porta fechada, `failed { reason: "network" }`, nenhum diálogo (`state.control.windows == 1`, plano 5).
  - `notify_only_never_downloads`: com `LINEA_UPDATER_POLICY=notify`, o estado chega a `available { version: "0.0.2" }`, o aviso aparece na janela (`dom`), o servidor contou zero pedidos de pacote, e `update open` grava `https://github.com/gabrielaguiar96/linea/releases/tag/v0.0.2` em `state.control.openedUrls`. `quit` não instala nada.
  - **Só no Mac:** `system_quit_applies_the_update`: a partir de `ready`, `quit --as-system` (o `NSApplication::terminate` da Task 5, o mesmo caminho do Cmd-Q, sem Apple Event e sem depender da permissão de Automação) faz o app sair pelo `RunEvent::Exit` como `SystemExit`; partindo de novo, `current == "0.0.2"`.
  - **Só no Linux:** `sigterm_installs_nothing`: a partir de `ready`, `kill -TERM` no `control.pid` faz o app sair pelo `RunEvent::Exit` com 143, o AppImage não mudou (sha256 igual) e `updates/` está vazia.
  - O fim de sessão do Windows (`WM_ENDSESSION`) não é simulado no CI; quem prova que ele nunca abre o instalador é `windows_never_installs_on_session_end` (Task 5).
- [ ] **Step 2:** falham.
- [ ] **Step 3: Rodar.**
  - **Linux:** o `app-under-test.ts` roda a cópia gravável do `.AppImage` com `APPIMAGE_EXTRACT_AND_RUN=1` (Task 3), dentro do `run-linux.sh` com `LINEA_HEADLESS_ONLY=1`; a partida e o reinício funcionam sem FUSE, e o plugin acha o arquivo por `APPIMAGE`. No Linux, o reinício herda o ambiente. Depois de `quit`, o teste confere que o AppImage foi trocado no lugar (o mesmo caminho, outro sha256).
  - **Mac:** o `.app` da 0.0.1 numa pasta temporária gravável, pelo `app-under-test.ts`, no `macos-15`. O `.app` ganha o atributo de quarentena antes da partida, com um valor válido de quatro campos (`xattr -w com.apple.quarantine "0081;$(printf %x "$(date +%s)");Safari;" Linea.app`), como um download do navegador, e o teste confere que a 0.0.2 instalada na saída **não** tem o atributo.
    - **Quarentena no framework (caminho A):** um download de verdade põe `com.apple.quarantine` em todos os arquivos do bundle. O adapter é carregado pelo `/usr/bin/perl`, outro processo. O step aplica a quarentena recursivamente (`xattr -r -w`, o mesmo valor) no `.app` **de release** do caminho A, roda o `get` do adapter pelo perl e registra se o framework carrega.
    - Isso mede só a quarentena **sem aprovação**. Se ela barrar o framework, falta saber se o "Abrir assim mesmo" do app (que marca a quarentena como aprovada) libera a carga pelo perl: isso é **uma** conferência manual no Mac do dono (baixar o `.dmg` pelo navegador, abrir pelo "Abrir assim mesmo", ver na janela de diagnóstico ou no log se a fonte de mídia do Mac existe). O resultado vai para a decisão 1 antes da primeira release.
    - **`OwnIdentity` no app empacotado** (plano 5, Task 8, Step 3): conferir que o `.app` (`control`, com `LINEA_MEDIAREMOTE_DIR` apontando para o adapter preparado) ainda vê a própria sessão como `mediaremote:com.apple.WebKit.GPU`, com o artista terminado em `OWN_MARK` (a Task 2 já o mede com a página falsa). A regra só muda se o empacotamento mudar o `source`. O teste com YouTube real roda no Mac do dono, uma vez, como no plano 5.
  - **Windows:** o NSIS da 0.0.1 instalado em silêncio numa pasta temporária, pelo `app-under-test.ts`, no `windows-2025`. No `quit`, o teste espera o processo do instalador (`*-setup.exe`, aberto pelo plugin em modo passivo) terminar antes de contar os 15 s sem o app; registra a linha de comando dele (`/P /UPDATE`, sem `/R`). Conferir que o app instalado ainda vê a própria sessão como `gsmtc:msedgewebview2.exe`, com o artista terminado em `OWN_MARK` (`ytmusic.e2e.test.ts` com `LINEA_E2E_SYSTEM=1` sobre o app instalado, com `control`); a regra só muda se o empacotamento mudar o `source`. O teste com YouTube real roda na VM Windows de testes.
- [ ] **Step 4: Verificar.**
  - `update-e2e-linux` e `update-e2e-windows` verdes no PR e na tag;
  - `update-e2e-macos` verde no PR (ou num `workflow_dispatch`);
  - registrar o tempo do download, o da instalação na saída em cada sistema e se apareceu algum diálogo do sistema no Windows (o instalador passivo mostra uma barra de progresso depois que o app sai; é esperado).
- [ ] **Step 5:** commit `test(update): baixa sem interromper, instala na saída, recusa assinatura errada e tenta de novo, nos três sistemas`.

### Task 8: Mac, caminho B: Developer ID e notarização (só depois da decisão 1)

Emenda (2026-12-26): o dono viu o bloqueio do Gatekeeper no próprio Mac e decidiu que a 0.1.0 espera a conta Apple. O código desta task foi escrito antes da conta (`with-apple.sh`, `notarize-dmg.sh`, `owner-apple.sh`, o modo `developer-id` do `verify-macos.sh`); os Steps 2 a 4, que precisam dela, rodam pelo `package-signed.yml`. O `.dmg` é assinado pelo `notarize-dmg.sh`, porque não sai mais do bundler. A config assina sempre ad-hoc, e a identidade vem só do `APPLE_SIGNING_IDENTITY` que o `with-apple.sh` dá ao build da release: os outros builds do mesmo job não têm o certificado. O framework do adapter não leva o hardened runtime, que é só de executáveis.

**Files:**
- **Create:** `scripts/release/notarize-dmg.sh DMG`: `xcrun notarytool submit "$DMG" --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" --wait` (reprova se o estado não for `Accepted`, e imprime o log da Apple) e depois `xcrun stapler staple "$DMG"`.
- **Modify:**
  - `scripts/release/verify-macos.sh`: com `LINEA_MAC_SIGNING=developer-id`, mais:
    - `spctl -a -vv -t exec` no `.app`;
    - `codesign -dv` mostrando a `TeamIdentifier` e o `flags=0x10000(runtime)` nos três executáveis (`linea`, `crispasr` e o binário do framework);
    - com `DMG`: `codesign --verify` no `.dmg` (o bundler o assina com a identidade, `dmg/mod.rs:211-216`), `spctl -a -vv -t open --context context:primary-signature` e `xcrun stapler validate`;
  - o reutilizável de pacote (`package.yml`): com `developer-id`, as variáveis `APPLE_*` vão para o `tauri build`, e depois dele roda `notarize-dmg.sh` (o bundler notariza e grampeia só o `.app`, `app.rs:134-141`) antes do `verify-macos.sh APP DMG`;
  - `README.md`: tira as instruções do Gatekeeper.

- [ ] **Step 1: Teste que falha:** `verify-macos.sh` em modo `developer-id` sobre o `.app` e o `.dmg` do caminho A reprova (`spctl` recusa).
- [ ] **Step 2:** um `workflow_dispatch` do `package-macos` com `LINEA_MAC_SIGNING=developer-id`:
  - a notarização do `.app` (pelo bundler) e a do `.dmg` (pelo `notarize-dmg.sh`) voltam `Accepted`;
  - o `verify-macos.sh APP DMG` passa.
  - O `signingIdentity` gerado pelo `stage-bundle.sh` é o texto de `APPLE_SIGNING_IDENTITY`, que precisa estar contido na identidade do certificado de `APPLE_CERTIFICATE`, senão o bundler para (`sign.rs:28-34`).
- [ ] **Step 3:** o `.dmg` notarizado, baixado pelo navegador no Mac do dono (uma vez, no horário que ele escolher), abre sem aviso do Gatekeeper, e a fonte de mídia do Mac existe.
- [ ] **Step 4:** `vars.LINEA_MAC_SIGNING` passa a `developer-id`. Commit `feat(mac): Developer ID e notarização no release`.

### Task 9: Documentação, primeira release e entrega ao dono

**Files:**
- **Create:** `docs/releases/v0.1.0.md`.
- **Modify:**
  - `README.md`: seção "Install":
    - **Mac:** `.dmg`, e no caminho A, o Gatekeeper ("Abrir assim mesmo" e a linha do `xattr`);
    - **Windows:** o SmartScreen; o pedido de UAC quando falta o runtime do Visual C++; o Media Feature Pack nas edições "N";
    - **Linux:** `sudo apt install ./linea_*.deb` (atualizações só avisam) ou o AppImage (`chmod +x`; se atualiza sozinho);
    - **atualizações:** o app baixa a versão nova sozinho e a instala quando a pessoa sai dele (no Windows, só pelo "Sair" da bandeja, com a barra do instalador depois que o app fecha); "Reiniciar agora" na bandeja aplica na hora; no `.deb` e numa pasta sem permissão de escrita, só avisa; o que o app pede ao GitHub e como desligar (o item "Procurar atualizações automaticamente" da bandeja).
    - O plano 9 cuida do resto do README.
  - `AGENTS.md`: uma seção "Release" curta (tag → rascunho → o dono publica; `vars.LINEA_MAC_SIGNING`; onde ficam as chaves; `forbidden-strings.txt` como a lista única de seams).
  - `THIRD_PARTY.md`:
    - CrispASR (MIT), agora dentro do `.app`;
    - os plugins do GStreamer e o FFmpeg do AppImage (LGPL, ou GPL se o Step 1 da Task 3 achou `--enable-gpl`), com a oferta de fonte que a licença pedir;
    - o Microsoft Visual C++ Redistributable, distribuído no instalador sob os termos de redistribuição da Microsoft.
  - `docs/heranca.md`: os módulos novos ("novos") e o que se aprendeu do empacotamento antigo (os `verify-*-package.mjs` do repo arquivado serviram de lista de conferência; nenhuma linha foi copiada sem o cabeçalho `// Origem:`).

- [ ] **Step 1:** `bun test` e o CI inteiro verdes.
- [ ] **Step 2:** a tag `v0.1.0`, depois do OK do dono, gera o rascunho. Eu baixo os três pacotes e rodo os `verify-*` de novo sobre os arquivos do rascunho (o que o usuário baixa, não o artefato do job).
- [ ] **Step 3: Mandar ao dono:**
  - o link do rascunho;
  - os tamanhos de cada pacote;
  - as capturas do app empacotado partindo (Linux sob Xvfb; Mac e Windows pelo `run-app.ts` com o pacote `control`);
  - a lista do que ficou para ele: as duas conferências manuais (UAC na VM sem o runtime, Task 4; "Abrir assim mesmo" no Mac, Task 7), publicar o rascunho e, antes do anúncio público, a conta Apple e o caminho B (decisão 1).
  - O merge e a publicação esperam o OK dele.
- [ ] **Step 4:** commit `docs(release): instalação, release e terceiros`.

---

## Como ficou, onde o texto das tasks diz outra coisa

- **Task 3:**
  - o teste do sistema limpo é `tests/e2e/packaged.e2e.test.ts` (toca uma música e decodifica Opus, VP9 e AV1 na página), e não o `page-audio`: aquele pede o modelo de voz, e o contêiner roda sem rede;
  - `scripts/release/stage-linux.sh` põe no AppImage os avisos de licença que o bundler deixa de fora (ele copia pastas inteiras de plugins), e `scripts/release/appimage-packages.sh` reprova uma biblioteca sem aviso e escreve `<AppImage>.packages.txt`, a lista de versões que a oferta de fonte do `THIRD_PARTY.md` cita. O FFmpeg do Ubuntu é GPL, e o AppImage o leva com x264 e x265.
- **Task 5:**
  - o módulo é uma pasta: `src-tauri/src/update/{mod,rules,agenda,plugin}.rs`;
  - `app_exit::quit` não exige a thread principal: ele mesmo vai para ela. E não há razão guardada: o `Pending` é tirado uma vez só, e depois da saída nada mais é guardado, então o `RunEvent::Exit` que vem depois de um `quit` não acha o que instalar;
  - uma versão **retirada** (o `latest.json` volta a uma que não é mais nova) descarta o `Pending`: ela não entra na saída;
  - o que já foi achado continua dito enquanto uma checagem nova corre ou falha;
  - `failed` tem mais uma razão, `disk`;
  - **o aviso na janela** (o dono aprovou em 2026-12-24) é a pílula do convite de entrar na conta, só no Linux e só no Início, nunca com a letra ou o clipe na tela, e passa à frente do convite (decidido em 2026-12-25: quem nunca entra na conta não o veria). Diz a versão que só é avisada (`.deb`, ou AppImage numa pasta sem permissão de escrita), com "Ver novidades"; e, num desktop sem bandeja, a que já foi baixada, com "Reiniciar agora": ali fechar a janela só a esconde e nada encerra o app. A regra é `src-tauri/src/update/notice.rs`, quem diz se há bandeja é `crates/linea-media/src/tray.rs`, e a vez de cada um é `invitation` (`src/home/home.ts`). Não existem `src/lib/update.ts` nem `UpdateNotice.svelte`;
  - `deb_learns_the_new_version` virou o e2e `notify_only_never_downloads`, com o plugin de verdade.
  - **"Reiniciar agora" e o que só um app pode ter:** o novo é aberto com o antigo ainda vivo (no Mac, 23 ms juntos, medido em 2026-12-25). A regra é uma só: o que é de um app só é devolvido no `RunEvent::Exit`, antes de abrir o próximo. A trava da instância única, pelo próprio plugin (`cleanup_before_exit`); as portas do app, a da ponte com a extensão e a de controle dos builds de teste, por `port::leave_all`. O e2e relança com a trava ligada (`LINEA_ONE_INSTANCE=1`) nos três sistemas;
- **Tasks 6 e 7:**
  - `packages.yml` e `update-e2e.yml` são os reutilizáveis; `package.yml` (PR) e `release.yml` (tag) os chamam. `scripts/release/assemble.sh` junta a release e escreve o `latest.json`: o ensaio do PR e o rascunho usam o mesmo;
  - os pacotes do e2e são de `--debug`, onde o plugin aceita um endereço `http://` só com um aviso: nenhuma configuração, nem de teste, precisa de `dangerousInsecureTransportProtocol`.

## Emenda de 2026-12-24

**O que mudou no código desde 14/12 e já está corrigido no texto acima:**
1. **O player é a página do YouTube Music**, num segundo webview. Saíram o quadro, o servidor dele, o fake dele e o `embed-gate.yml`. O pacote tem de provar que essa página toca (Task 3: fonte de mídia de verdade no contêiner limpo) e que a sessão dela continua reconhecida dentro do pacote (`OWN_MARK`, Tasks 2 e 7).
2. **O `SIGTERM` passa pelo `RunEvent::Exit`** (`app.exit(143)`). O plano dizia que o Linux não tinha evento no fim de sessão; sem a célula explícita da tabela, um logout instalaria a atualização. A regra da decisão 2 é a mesma, agora escrita e testada.
3. **O log do release** não leva o que a pessoa ouve; o do `control` não muda.
4. **O Linea abre no Início, que carrega a página de verdade.** Todo teste que abre o app aponta a página para um endereço local, e a partida do release, que não tem seam, roda com o YouTube fechado no `/etc/hosts` do CI.
5. **Os runners já têm** `LINEA_APP_BIN` e `LINEA_HEADLESS_ONLY`: nenhuma variável nova. As portas são as 179xx (17900 o controle, 17920 o servidor da atualização; `scripts/ports.test.ts`).
6. **A lista de seams** é a de hoje, e um teste novo a compara com o que o código lê.
7. **Os planos 6 e 7 não estão na árvore**: o que fala deles é condicional.

**O que faltava no plano e entrou, sem contrariar decisão nenhuma:**
1. `minos` 15.0 no CrispASR e no adapter (Task 2).
2. `RunEvent::Reopen`: o clique no Dock traz a janela de volta (Task 2).
3. Uma instância só no Linux e no Windows (Task 4).
4. A desinstalação do Windows que apaga os dados apaga também o cache e a configuração (Task 4).
5. `LICENSE` e `THIRD_PARTY.md` dentro de cada pacote (Task 1: `bundle.resources` do `tauri.conf.json`, um dono só para os três; conferido pelos `verify-*`).
6. `requireSignedVersion`, e nenhuma chave de mentira no repo (Task 5).
7. O ensaio do release dentro do PR, sem publicar (Task 6).

**A base do Linux (decisão 6): o dono escolheu a opção A em 2026-12-24.** A decisão dizia Ubuntu 22.04. Três fatos novos, conferidos em 24/12:
- o WebKitGTK do 22.04 parou na 2.50.4, de janeiro de 2026; o do 24.04 está na 2.52.6 e teve correção de segurança em agosto (`api.launchpad.net`, `webkit2gtk`). O AppImage leva o WebKitGTK de onde foi montado, e agora é nele que rodam a página do YouTube Music e a entrada na conta do Google;
- o Linea foi medido na 2.52 (`ytmusic/native.rs`), nunca na 2.50;
- o GitHub tira a máquina `ubuntu-22.04` em 17/04/2027, com cortes desde 23/03 (`actions/runner-images#14254`).

| Opção | Ganha | Perde |
|---|---|---|
| **A. Os dois pacotes no 24.04** (escolhida) | WebKitGTK corrigido e medido; máquina do GitHub com vida longa | Ubuntu 22.04, Debian 12 e outros com glibc anterior à 2.39 |
| **B. AppImage no 24.04, `.deb` no 22.04** | o `.deb` ainda abre no 22.04, com o WebKitGTK do sistema | duas bases para manter; o 22.04 fica com a 2.50.4, não medida |
| **C. Os dois no 22.04, num contêiner** | o maior alcance, como decidido | o AppImage leva um WebKitGTK sem correção há 11 meses a todos os usuários dele |

**O que depende do dono, e quando:**
- a chave do atualizador e os dois segredos (decisão 4): para a primeira release, não para o código;
- a variável do repo `LINEA_MAC_SIGNING=adhoc`: para a primeira tag;
- o clique do UAC na VM sem o runtime (Task 4, Step 4) e o "Abrir assim mesmo" no Mac (Task 7, Step 3): antes da primeira release.

## Decisões do dono

Todas decididas pelo dono em 2026-12-14.

1. **Conta Apple: comprar antes do anúncio público.** _Decidida pelo dono em 2026-12-14._
   - A primeira release e os primeiros usuários saem pelo caminho A (ad-hoc), com o Gatekeeper explicado no README. A conta (US$ 99 por ano) é comprada antes do anúncio público (plano 9, README e GIF), e a Task 8 entra nesse dia: Developer ID, notarização do `.app` pelo bundler e do `.dmg` pelo `notarize-dmg.sh`.
   - **Gatilho:** se a Task 7 mostrar que a quarentena barra o framework do adapter mesmo depois do "Abrir assim mesmo" (a conferência manual no Mac do dono), a compra passa para antes da primeira release.
   - **Pré-requisito:** a variável do repo `LINEA_MAC_SIGNING=adhoc` agora, e `developer-id` depois da Task 8.
2. **Atualização: checa e instala sozinho.** _Decidida pelo dono em 2026-12-14._
   - Ligado por padrão, a cada 6 h (a primeira checagem 30 s depois da partida); o item "Procurar atualizações automaticamente" da bandeja desliga.
   - A versão nova é baixada em segundo plano, sem perguntar e sem interromper a música, e aplicada **na saída** do app, pela tabela "Instalação na saída" (Global Constraints). O app nunca reinicia no meio do uso.
   - A bandeja mostra "Atualização pronta: reinicie para aplicar" e oferece "Reiniciar agora", por escolha da pessoa.
   - Uma falha no download ou na assinatura não instala nada e tenta de novo na próxima checagem.
   - O `.deb` só avisa e abre a página da release, sem `pkexec`.
3. **Canal: `latest.json` estático no GitHub Releases, sem canal beta.** _Decidida pelo dono em 2026-12-14._ Toda versão que deve chegar aos usuários é uma release normal (a versão `0.x` e o texto dizem "beta"); pré-releases e rascunhos nunca chegam ao updater.
4. **Chave do updater: par novo, gerado pelo dono.** _Decidida pelo dono em 2026-12-14._ O dono gera o par no Mac dele (`bunx tauri signer generate -w <arquivo>`), põe a privada e a senha nos segredos do repo (`TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`), guarda uma cópia off-line e passa a pública para o teste da Task 5. A chave do repo arquivado não é reaproveitada.
5. **Windows: NSIS por usuário, com o runtime do Visual C++ só quando falta.** _Decidida pelo dono em 2026-12-14._ O instalador leva o `vc_redist.x64.exe` e o roda só quando falta algum dos DLLs do Visual C++ da lista (Global Constraints, "Windows") no `System32` de 64 bits; só nesse caso aparece o UAC. Uma máquina que já tem o runtime nunca vê UAC, nem na instalação nem nas atualizações.
6. **Linux: `.deb` e AppImage, montados no Ubuntu 24.04.** _Decidida pelo dono em 2026-12-14 (com 22.04) e revista por ele em 2026-12-24: o WebKitGTK do 22.04 não recebe mais correção (ver a emenda)._ Ubuntu 22.04 e Debian 12 ficam de fora. Sem `.rpm`, Flatpak ou Snap no beta. O AppImage leva o GStreamer (`bundleMediaFramework`) e se atualiza sozinho; o `.deb` declara os codecs e só avisa da versão nova. A licença do FFmpeg embutido é conferida na Task 3 e registrada no `THIRD_PARTY.md`.
7. **CrispASR do Mac: dentro do `.app`.** _Decidida pelo dono em 2026-12-14._ Assinado pelo bundler junto com o app (e notarizado no caminho B); o tamanho é medido na Task 2.
8. **Mac: só Apple Silicon, macOS 15 ou mais novo.** _Decidida pelo dono em 2026-12-14._ Alvo `aarch64-apple-darwin`, `minimumSystemVersion` `15.0`.
9. **Homebrew: só depois da conta Apple.** _Decidida pelo dono em 2026-12-14._ Fica fora deste plano; entra depois da Task 8, com o app notarizado.
