# Fase 1, plano 8: empacotamento e updater

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** uma tag `vX.Y.Z` gera, nas máquinas do GitHub, um rascunho de release com os instaladores das três plataformas e o `latest.json` do updater assinado. Cada pacote leva o que o app precisa para funcionar numa máquina limpa:
- **Mac:** o `mediaremote-adapter` e o CrispASR dentro do `.app`;
- **Windows:** o runtime do Visual C++ instalado pelo instalador;
- **Linux:** os codecs do GStreamer declarados no `.deb` e embutidos no AppImage.

O app instalado se atualiza sozinho pelo GitHub Releases. Nenhum pacote leva a CLI de controle nem os seams de teste.

**Architecture:**
- **Uma versão só.** A versão mora em `src-tauri/Cargo.toml`. O `tauri.conf.json` deixa de declarar `version` e o Tauri lê a do Cargo. O `package.json` e a tag têm de bater com ela, e um teste confere.
- **Configuração de bundle em duas camadas:**
  - **o que não precisa de arquivo no build** fica nos arquivos de plataforma que o Tauri junta sozinho (`tauri.linux.conf.json`, `tauri.windows.conf.json`; conferido em `tauri-utils-2.11.0/src/config/parse.rs`, linhas 54–56): as dependências do `.deb`, o GStreamer do AppImage, o modo do NSIS;
  - **o que aponta para binário preparado antes** (o CrispASR e o framework no Mac, o `vc_redist` no Windows) fica em arquivos só de bundle (`tauri.bundle-macos.conf.json`, `tauri.bundle-windows.conf.json`), passados por `tauri build --config`.
  - O motivo é que o `tauri-build` copia `externalBin` e `macOS.frameworks` em **todo** `cargo build` e falha se o arquivo não existir (`tauri-build-2.8.0/src/lib.rs`, linhas 748–784 e 264–265). Num arquivo de plataforma, isso quebraria o `ui.yml`, o `embed-gate.yml` e qualquer build de desenvolvimento no Mac.
- **Os ajudantes do Mac por tipo de build, com uma regra só** (AGENTS.md, regra 1):
  - **build `control`:** o caminho vem de `LINEA_MEDIAREMOTE_DIR` e de `LINEA_CRISPASR_BIN`, como hoje;
  - **release:** o caminho vem do próprio bundle (`Contents/Frameworks/MediaRemoteAdapter.framework`, `Contents/Resources/mediaremote-adapter.pl`, `Contents/MacOS/crispasr`), calculado a partir de `current_exe()`.
  - As bibliotecas `linea-media` e `linea-sync` deixam de ler variável de ambiente: recebem o caminho de quem as chama. Os exemplos (`probe`, `transcribe`, `anchors`) leem a variável eles mesmos. As duas variáveis entram no `release-guard`, porque cada uma aponta o app para código arbitrário.
- **Updater:**
  - `tauri-plugin-updater`, com artefatos assinados (`bundle.createUpdaterArtifacts: true`; chave em `tauri-utils-2.11.0/src/config.rs:1886`);
  - um `latest.json` estático no GitHub Releases, `https://github.com/gabrielaguiar96/linea/releases/latest/download/latest.json` (conta e repo públicos, spec 8, item 14);
  - **quem decide o que fazer com uma versão nova** é `update::policy(bundle_type)`, sobre o `tauri::utils::platform::bundle_type()` que o CLI grava no binário (`tauri-utils-2.11.0/src/platform.rs`, linhas 407–422): `.app`, AppImage e NSIS se atualizam sozinhos; `.deb` só avisa e abre a página da release; sem tipo de bundle (`cargo run`, `tauri dev`), desligado;
  - o webview não ganha permissão do plugin. Ele chama dois comandos do próprio app (`update_state`, `update_install`), e quem fala com o plugin é o Rust.
- **Release:**
  - `release.yml`, disparado por tag `v*`, monta os pacotes em três jobs, roda o `release-guard` **nos binários de dentro dos pacotes** e cria um **rascunho** de release;
  - o dono publica o rascunho à mão (spec 7.4: o merge e a publicação esperam o OK dele).
- **Assinatura do Mac em dois caminhos, escolhidos por uma variável do repo** (`vars.LINEA_MAC_SIGNING`):
  - **`adhoc`:** caminho A, o que funciona hoje, sem conta Apple;
  - **`developer-id`:** caminho B, com Developer ID e notarização, que só existe depois que o dono comprar a conta (decisão 1).
  - Um modo sem os segredos dele reprova o job; nunca cai no outro.

**Tech Stack:** Tauri 2.13 (`tauri` 2.13.0, `tauri-utils` 2.11.0, `tauri-build` 2.8.0 e `@tauri-apps/cli` 2.13.0, conferidos no `Cargo.lock` e no `bun.lock`), `tauri-plugin-updater` 2 (versão fixada na Task 5), minisign (as chaves do updater do Tauri), NSIS, AppImage com `linuxdeploy` e o plugin de GStreamer do Tauri, `.deb`, `codesign`/`notarytool`/`stapler` (só no caminho B), GitHub Actions e Releases, bun para scripts e testes.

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
- `docs/plans/2026-12-08-fase1-player-youtube.md:86` e `:133`: o GStreamer embutido no AppImage. O `.deb` com `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav` também é uma Global Constraint de lá (linha 85), mas o `tauri.conf.json` de hoje ainda não tem nenhuma seção `linux`.
- `docs/plans/2026-12-08-fase1-player-youtube.md`, Task 8, Step 3: conferir no **app empacotado** que a sessão de mídia do próprio webview não toma o relógio (`OwnIdentity`), porque o bundle id e o executável mudam entre o build `control` e o pacote.

## Global Constraints

- **Ordem e dependências:**
  - Este plano parte do plano 5 já mergeado (o branch atual está sobre o PR #10, ainda rascunho). Ele usa o `FrameServer` (`tiny_http` no release, `src-tauri/Cargo.toml`), o `scripts/run-app.ts` e o `tests/e2e/player-youtube.e2e.test.ts` (plano 5, Tasks 7 e 8; nenhum dos dois existe ainda no branch).
  - Os planos 6 (tradução) e 7 (extensão) ainda não foram escritos. Este plano supõe:
    - os modelos e o runtime de tradução baixados sob demanda, como o ASR (spec 4.6), e por isso fora dos pacotes;
    - a extensão empacotada e publicada pelo plano 7, e por isso nada da extensão aqui.
  - Se o plano 6 precisar de um binário dentro do `.app` (por exemplo um llama.cpp com Metal compilado pelo projeto, como o CrispASR), ele entra pelo mesmo `scripts/macos/stage-bundle.sh` da Task 2 e é conferido pelo mesmo `scripts/release/verify-macos.sh`. Nada de um segundo caminho.
- **Identidade** (spec 8, item 14):
  - `identifier` `app.linea.desktop` e `productName` `Linea`, como hoje (`src-tauri/tauri.conf.json`);
  - repositório `gabrielaguiar96/linea`;
  - executável `linea`.
- **Versão:**
  - fonte única: `version` em `src-tauri/Cargo.toml` (hoje `0.1.0`);
  - o `tauri.conf.json` não tem `version`, e o `package.json` repete o mesmo valor;
  - a tag é `v` + essa versão, sem sufixo. Uma release com sufixo (`-rc`, `-beta`) seria marcada como pré-release, e o `releases/latest` do GitHub pula pré-releases e rascunhos: o updater nunca a veria (decisão 3).
- **Alvos:**
  - **Mac:** só `aarch64-apple-darwin`, `.app` e `.dmg`, e o `.app.tar.gz` do updater; `minimumSystemVersion` `15.0` (decisão 8);
  - **Windows:** `x86_64-pc-windows-msvc`, instalador NSIS em `currentUser` (decisão 5);
  - **Linux:** `x86_64-unknown-linux-gnu`, `.deb` e AppImage, montados em `ubuntu-22.04` (decisão 6).
- **Nenhum build mira a CPU da máquina que compila:**
  - nada de `-mcpu=native`, `-march=native`, `target-cpu=native` ou `+i8mm`;
  - o Mac do GitHub é um M1 virtual, e um binário de M2 ou mais novo morre com SIGILL num M1 (`scripts/macos/build-crispasr.sh`, comentário das linhas 18–20).
- **Release sem seams:**
  - a lista de textos proibidos mora num arquivo só, `scripts/release/forbidden-strings.txt`, lido por `scripts/release/guard.sh`;
  - quem confere é esse script, tanto no `ci.yml` (`release-guard`, hoje com a lista inline) quanto no `release.yml`, sobre o binário de **dentro** de cada pacote;
  - a lista de hoje (`.github/workflows/ci.yml`, step "Release build has no control endpoint nor the embed gate") mais as do plano 5 e as deste plano: `LINEA_MEDIAREMOTE_DIR`, `LINEA_CRISPASR_BIN`, `LINEA_UPDATER_URL`, `LINEA_UPDATER_POLICY`.
- **O updater nunca fala com o GitHub em teste:**
  - no build `control`, sem `LINEA_UPDATER_URL`, o updater fica desligado;
  - com ela, usa só essa URL;
  - no release a variável não existe (`release-guard`) e o endpoint é o do `tauri.conf.json`.
- **Chaves do updater:**
  - par minisign novo, gerado pelo dono (decisão 4);
  - a chave pública vai no `tauri.conf.json` (`plugins.updater.pubkey`) e um teste a fixa;
  - a privada e a senha ficam só nos segredos do GitHub Actions `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, com cópia off-line com o dono;
  - o `release.yml` reprova se faltar qualquer uma;
  - nenhuma chave do repo arquivado é reaproveitada, e nenhum endpoint de lá é copiado.
- **Testes de pacote usam chave descartável:**
  - o teste de ponta a ponta do updater (Task 7) gera um par no próprio job (`bunx tauri signer generate --ci`) e passa a pública por `--config`;
  - o teste que fixa a chave pública do repo continua valendo.
- **Atualização em si:**
  - checa 30 s depois da partida e a cada 6 h, se `Settings.check_updates` estiver ligado (padrão: decisão 2);
  - baixa e instala só quando a pessoa clica "Reiniciar e atualizar";
  - nunca instala sozinha, nunca reinicia sem clique;
  - no Windows, o instalador roda em modo `passive` (o padrão do plugin; a conferir na Task 5).
- **Mac, caminho A (`adhoc`):**
  - `signingIdentity: "-"`, com `hardenedRuntime: true` (padrão, `tauri-utils-2.11.0/src/config.rs:911,937`);
  - o `Entitlements.plist` continua só com os dois de JIT (`scripts/bundle-config.test.ts`);
  - todo código de dentro do `.app` fica assinado: `linea`, `crispasr` e o framework;
  - `codesign --verify --deep --strict` passa.
  - O Gatekeeper barra a primeira abertura numa máquina que baixou o `.dmg` pelo navegador. O README explica "Abrir assim mesmo" em Ajustes → Privacidade e Segurança e a alternativa `xattr -dr com.apple.quarantine /Applications/Linea.app`.
  - Uma atualização baixada pelo próprio app não ganha o atributo de quarentena, então não passa pelo Gatekeeper de novo. Isso é conferido no Mac do GitHub, na Task 7.
- **Mac, caminho B (`developer-id`):**
  - a identidade e a notarização vêm dos segredos `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_API_ISSUER`, `APPLE_API_KEY` e `APPLE_API_KEY_P8` (o conteúdo do `.p8`, gravado num arquivo temporário apontado por `APPLE_API_KEY_PATH`);
  - o `.dmg` sai notarizado e grampeado;
  - `spctl -a -vv` aceita o `.app` e o `.dmg`.
- **Windows:**
  - sem Authenticode (spec 8, item 7); o README explica o SmartScreen ("Mais informações" → "Executar assim mesmo");
  - o instalador instala o runtime do Visual C++ só quando falta algum dos DLLs que a sessão de sincronia confere (`MSVCP140`, `VCRUNTIME140`, `VCRUNTIME140_1`, `VCOMP140`, em `crates/linea-sync/src/asr/system.rs:10-11`);
  - a lista do instalador e a do Rust são a mesma, e um teste confere;
  - o Media Foundation (edições "N") não vem de instalador nenhum: continua `unavailable("windows-runtime")`, e o README aponta o Media Feature Pack;
  - o WebView2 segue o padrão do Tauri (`webviewInstallMode` padrão, `tauri-utils-2.11.0/src/config.rs:1352`).
- **Linux:**
  - **`.deb`:** `depends` com `gstreamer1.0-plugins-good`, `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav`. O `-good` não estava na lista do plano 5, mas traz o `matroskademux`, o `qtdemux` e o `vp9dec`, que o player usa; o spike instalou os três (`.github/workflows/embed-gate.yml`, job `gate-linux`).
  - **AppImage:** `bundleMediaFramework: true` (`tauri-utils-2.11.0/src/config.rs:331-336`). A máquina que monta tem os mesmos pacotes instalados, porque o plugin copia os do sistema.
- **Prova em máquina limpa:**
  - as máquinas do GitHub e a VM Windows de testes já têm o runtime do VC++, e os jobs de Linux instalam os codecs (`ci.yml`, `embed-gate.yml`);
  - por isso "o instalador instala o runtime" e "o AppImage leva o GStreamer" só valem quando provados onde eles **não** estão: um contêiner `ubuntu:24.04` sem os pacotes e um Windows sem o redistributable (Task 3, Task 4).
- **Diagnóstico só local** (spec 8, item 5). O único pedido que o app faz por conta própria, além das fontes de letra, da capa e da sincronia, é o `GET` do `latest.json`. O README diz isso.
- **Testes:**
  - nenhum toca som nem abre janela na máquina de quem desenvolve (AGENTS.md, regra 4);
  - nada de build pesado no Mac do dono;
  - nenhum clique simulado: o app empacotado de teste é um build `control` com o mesmo layout do pacote de release, dirigido pela CLI (Tasks 3, 4 e 7);
  - o pacote de release, que não tem CLI, é conferido por arquivo, por assinatura e pelo log de partida.
- **Origem:** todo arquivo que traz lógica dos `scripts/verify-*-package.mjs` do repo arquivado começa com `// Origem: lyric-overlay-plus <ref>:<path>` (AGENTS.md, regra 6).
- **Sem infraestrutura pessoal** (AGENTS.md, regra 7):
  - as máquinas de teste aparecem como "máquina Linux de testes" e "VM Windows de testes";
  - nada de hostname, IP ou caminho de máquina nos scripts.
- **Textos de tela:** pt-BR e inglês, em `src/lib/i18n.ts`.
- **Toolchain:** Rust 1.100.1 (`rust-toolchain.toml`).

## Review Focus

1. **Um `cargo build` comum no Mac depois deste plano** (`ui.yml`, `embed-gate.yml`, `tauri dev`).
   - Tem de compilar sem o CrispASR nem o framework preparados. Nada de bundle entra nos arquivos de plataforma que o `tauri-build` lê sempre.
   - Testes: `platform_configs_reference_no_staged_files` (Task 1) e o `ui.yml` verde sem mudança no passo de build (Task 2).
2. **O release pega o adapter e o CrispASR de dentro do `.app`, e nunca de uma variável de ambiente.**
   - Testes: `release_takes_the_helpers_from_the_bundle` e `bundle_paths_follow_the_app_layout` (Task 2); `LINEA_MEDIAREMOTE_DIR` e `LINEA_CRISPASR_BIN` no `forbidden-strings.txt` (Task 1).
3. **Atualização com assinatura errada, `latest.json` quebrado ou sem rede.**
   - O app não instala, mostra o erro e continua na versão de antes. Uma checagem falha nunca vira um diálogo.
   - Testes: `an_update_with_a_bad_signature_is_refused` e `an_unreachable_endpoint_is_a_quiet_failure` (Task 7); `failed_checks_show_no_notice` (Task 5).
4. **Instalação pelo `.deb`.**
   - O app não tenta se substituir (o `dpkg` é dono dos arquivos); avisa e abre a página da release.
   - Testes: `deb_installs_only_notify` (Task 5) e `deb_is_never_an_update_target` (Task 6).
5. **Primeira instalação numa máquina limpa.**
   - Windows sem o runtime do VC++: o instalador o instala, e a sincronia não fica `unavailable("windows-runtime")`.
   - Linux sem os codecs: o AppImage toca o player e o `.deb` puxa os pacotes.
   - Testes: `nsis_hook_lists_the_same_dlls_as_the_sync` (Task 4) e as provas em máquina limpa das Tasks 3 e 4.
6. **Um seam esquecido dentro de um pacote** (o guard de hoje só olha o `target/release/linea` do Linux).
   - Teste: `guard_rejects_a_binary_with_a_seam` (Task 1) e o guard rodando sobre os binários de dentro do `.app`, do AppImage, do `.deb` e do NSIS instalado (Task 6).

---

### Task 1: Versão única, configuração de bundle por plataforma e guarda de release num lugar só

**Files:**
- **Create:**
  - `src-tauri/tauri.linux.conf.json`: `bundle.linux.deb.depends` e `bundle.linux.appimage.bundleMediaFramework`;
  - `src-tauri/tauri.windows.conf.json`: `bundle.windows.nsis.installMode: "currentUser"`;
  - `scripts/release/forbidden-strings.txt`: um texto por linha;
  - `scripts/release/guard.sh FILE...`: sai com 1 e mostra o texto se algum arquivo tiver algum texto da lista;
  - `scripts/release/release-config.test.ts`.
- **Modify:**
  - `src-tauri/tauri.conf.json`: tira `version`; ganha `bundle.macOS.minimumSystemVersion: "15.0"`, `bundle.category: "Music"`, `bundle.publisher: "Linea"`, `bundle.shortDescription` (o `description` do `Cargo.toml`);
  - `.github/workflows/ci.yml`: o `release-guard` chama `sh scripts/release/guard.sh target/release/linea` no lugar do `grep` inline.

**Interfaces:**
- **Produces:**
  - `guard.sh`: entrada, caminhos de arquivo; saída, código 0 ou 1; no 1, cada texto achado vai para o stderr como `guard: <texto> in <arquivo>`;
  - `forbidden-strings.txt`, com as linhas: `__linea_control`, `LINEA_LRCLIB_URL`, `LINEA_NETEASE_URL`, `LINEA_SYNC_OFFLINE`, `gate-record`, `LINEA_INNERTUBE_URL`, `LINEA_DATA_API_URL`, `LINEA_YT_FAKE`, `yt-fake`, `openedUrls`, `LINEA_MEDIAREMOTE_DIR`, `LINEA_CRISPASR_BIN`, `LINEA_UPDATER_URL`, `LINEA_UPDATER_POLICY`. Os do plano 5 entram só se o plano 5 já os tiver criado; senão, o plano 5 os acrescenta aqui.

- [ ] **Step 1: Testes que falham** (`scripts/release/release-config.test.ts`, bun):
  - `version_lives_in_cargo_only`: `tauri.conf.json` sem `version`; `package.json.version` igual ao `version` de `src-tauri/Cargo.toml`.
  - `identity_is_pinned`: `identifier == "app.linea.desktop"`, `productName == "Linea"`, `minimumSystemVersion == "15.0"`.
  - `deb_declares_the_player_codecs`: o `depends` do `tauri.linux.conf.json` contém os três pacotes das Global Constraints.
  - `appimage_bundles_gstreamer`: `bundleMediaFramework === true`.
  - `platform_configs_reference_no_staged_files`: nenhum `tauri.{linux,windows,macos}.conf.json` nem o `tauri.conf.json` tem `externalBin`, `resources`, `macOS.frameworks` ou `macOS.files`.
  - `guard_rejects_a_binary_with_a_seam`: num arquivo temporário com `xx LINEA_UPDATER_URL xx`, `guard.sh` sai com 1 e cita o texto; num arquivo sem nenhum, sai com 0.
  - `one_list_of_forbidden_strings`: nenhum workflow em `.github/workflows/` contém `grep -a -q -e` (a lista inline acabou), e o `ci.yml` chama `scripts/release/guard.sh`.
  - `no_build_targets_the_build_machine_cpu`: nenhum arquivo em `.cargo/`, `.github/workflows/` e `scripts/` contém `target-cpu=native`, `-mcpu=native` ou `-march=native`, fora da linha de checagem do `build-crispasr.sh`.
- [ ] **Step 2:** `bun test scripts/release` falha.
- [ ] **Step 3:** criar os arquivos e mudar o `tauri.conf.json` e o `ci.yml`.
- [ ] **Step 4: Verificar.** `bun test` passa. No CI, `release-guard` e `app-linux` passam: o `cargo build` lê o `tauri.linux.conf.json` sem reclamar, o que prova que a chave existe no schema fixado.
- [ ] **Step 5:** commit `build(release): versão única, bundle por plataforma e lista única de seams proibidos`.

### Task 2: Mac: o adapter e o CrispASR dentro do `.app` (caminho A)

**Files:**
- **Create:**
  - `scripts/macos/stage-bundle.sh OUT`:
    - compila o adapter (`build-mediaremote-adapter.sh`) e o CrispASR (`build-crispasr.sh`);
    - põe o binário em `src-tauri/binaries/crispasr-aarch64-apple-darwin` (o nome que o `externalBin` pede);
    - escreve `OUT/tauri.bundle-macos.conf.json` com os caminhos absolutos.
  - `src-tauri/tauri.bundle-macos.conf.json.in`: o modelo desse arquivo:
    - `bundle.externalBin: ["binaries/crispasr"]`;
    - `bundle.macOS.frameworks: ["<adapter>/MediaRemoteAdapter.framework"]`;
    - `bundle.macOS.files: {"Resources/mediaremote-adapter.pl": "<adapter>/mediaremote-adapter.pl"}`;
    - `bundle.macOS.signingIdentity: "-"`.
  - `src-tauri/src/helpers.rs`: onde o app acha os ajudantes.
  - `scripts/release/verify-macos.sh APP`.
- **Modify:**
  - `crates/linea-media/src/mediaremote/{adapter_io.rs,mod.rs}`, `crates/linea-media/src/lib.rs` (`system_source`), `crates/linea-media/examples/probe.rs` (lê `LINEA_MEDIAREMOTE_DIR` ele mesmo; `tests/media/system-source.test.ts:54` continua passando a variável pelo ambiente);
  - `crates/linea-sync/src/asr/{provision.rs,mod.rs}` (`ensure_crispasr`, `OnDemandServer`, `AsrError::NoMacBinary`), `crates/linea-sync/examples/{transcribe.rs,anchors.rs}`;
  - `src-tauri/src/{app_state.rs,lib.rs}`;
  - `.gitignore`: `src-tauri/binaries/`.

**Interfaces:**
- **Produces:**
  - `linea_media::mediaremote::AdapterPaths { framework: PathBuf, script: PathBuf }`, com:
    - `AdapterPaths::in_dir(dir: &Path) -> Self`: o layout de hoje (`dir/MediaRemoteAdapter.framework`, `dir/mediaremote-adapter.pl`);
    - `AdapterPaths::in_bundle(exe: &Path) -> Self`: `exe/../../Frameworks/MediaRemoteAdapter.framework` e `exe/../../Resources/mediaremote-adapter.pl`;
    - `fn present(&self) -> bool`: o framework é pasta e o script é arquivo.
  - `MediaRemoteSource::start(paths: AdapterPaths) -> Option<Arc<Self>>`: `None` (com o aviso de hoje, agora citando os dois caminhos) quando `!paths.present()`.
  - `linea_media::system_source(adapter: Option<AdapterPaths>)`: fora do Mac, o argumento é ignorado.
  - `linea_sync::asr::OnDemandServer::new(cache: PathBuf, mac_binary: Option<PathBuf>)` e `ensure_crispasr(cache, backend, mac_binary: Option<&Path>)`. No Mac, `None` ou um caminho que não é arquivo dá `AsrError::NoMacBinary(PathBuf)`, com a mensagem "the CrispASR binary is missing from the app: {path}".
  - `src-tauri/src/helpers.rs`:
    - `fn adapter_paths() -> Option<AdapterPaths>` e `fn mac_crispasr() -> Option<PathBuf>`;
    - com `#[cfg(feature = "control")]`, leem `LINEA_MEDIAREMOTE_DIR` (`in_dir`) e `LINEA_CRISPASR_BIN`;
    - com `#[cfg(not(feature = "control"))]`, usam `in_bundle(current_exe)` e `current_exe().parent()/crispasr`;
    - fora do Mac, os dois dão `None`.

- [ ] **Step 1: Testes que falham:**
  - `bundle_paths_follow_the_app_layout` (`linea-media`, roda em qualquer SO): `in_bundle("/A/Linea.app/Contents/MacOS/linea")` dá `/A/Linea.app/Contents/Frameworks/MediaRemoteAdapter.framework` e `/A/Linea.app/Contents/Resources/mediaremote-adapter.pl`.
  - `adapter_paths_need_both_files` (`linea-media`): numa pasta temporária, só o framework, ou só o script, dá `present() == false`; os dois dão `true`.
  - `a_missing_mac_binary_names_its_path` (`linea-sync`): `ensure_crispasr` no Mac com um caminho inexistente dá `NoMacBinary` com esse caminho (o teste roda só com `cfg(target_os = "macos")`, no `asr.yml`).
  - `release_takes_the_helpers_from_the_bundle` (`src-tauri`, `#[cfg(not(feature = "control"))]`, Mac): com `LINEA_MEDIAREMOTE_DIR` e `LINEA_CRISPASR_BIN` apontando para uma pasta temporária válida, `adapter_paths()` e `mac_crispasr()` continuam apontando para o layout do bundle a partir de `current_exe()`.
  - `linea_media_reads_no_environment` (bun, em `release-config.test.ts`): `crates/linea-media/src` e `crates/linea-sync/src` não contêm `LINEA_MEDIAREMOTE_DIR` nem `LINEA_CRISPASR_BIN` (só os exemplos e os comentários de `scripts/macos/`).
  - `verify-macos.sh`, testado pelo próprio CI no Step 4.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
  - **Mudanças de API** das Interfaces; os exemplos leem a variável e chamam `in_dir`.
  - **`stage-bundle.sh`:**
    - o CrispASR fica em cache no CI por `COMMIT` do `build-crispasr.sh`;
    - imprime o caminho do `tauri.bundle-macos.conf.json` gerado.
  - **`verify-macos.sh APP`, nesta ordem:**
    1. `codesign --verify --deep --strict --verbose=2 "$APP"`;
    2. `codesign -dv` de `Contents/MacOS/crispasr` e de `Contents/Frameworks/MediaRemoteAdapter.framework` mostra uma assinatura (ad-hoc no caminho A);
    3. `Contents/MacOS/crispasr --help` sai com 0;
    4. `/usr/bin/perl Contents/Resources/mediaremote-adapter.pl Contents/Frameworks/MediaRemoteAdapter.framework get` sai com 0 (sem sessão de mídia, ele devolve `null`; conferir no Step 4 e registrar a saída);
    5. `otool -L` de `crispasr` só cita `/usr/lib/` e `/System/Library/` (o mesmo teste do `build-crispasr.sh`);
    6. `scripts/release/guard.sh "$APP/Contents/MacOS/linea"`;
    7. `Info.plist`: `CFBundleIdentifier == app.linea.desktop`, `LSMinimumSystemVersion == 15.0`, `CFBundleShortVersionString` igual à versão do Cargo.
  - **Assinatura do código de dentro:** se o `codesign --verify --deep --strict` reclamar do framework ou do `crispasr`, o `stage-bundle.sh` os assina antes do bundle (`codesign --force --options runtime -s -`). Ninguém conferiu ainda se o bundler do Tauri 2.13 assina os `frameworks`: o verify decide.
- [ ] **Step 4: Verificar no `macos-15`** (job novo `package-macos` em `.github/workflows/package.yml`; `workflow_dispatch` e PR com filtro de caminho em `scripts/macos/**`, `scripts/release/**`, `src-tauri/tauri*.json`, `src-tauri/Cargo.toml`):
  - `bunx tauri build --target aarch64-apple-darwin --bundles app,dmg --config "$(sh scripts/macos/stage-bundle.sh "$RUNNER_TEMP/stage")"`, com uma chave descartável do updater;
  - `verify-macos.sh` passa;
  - registrar no PR o tamanho do `.app`, o do `crispasr` e o do `.dmg` (decisão 7);
  - **o `.app` de release acha os próprios ajudantes:**
    - `cargo test -p linea` **sem** `control` roda no `package-macos` (o único job que roda `release_takes_the_helpers_from_the_bundle`; o `ui.yml` só usa `--features control`);
    - o `Contents/MacOS/linea` de release parte por 15 s (no CI pode abrir janela; só a máquina de quem desenvolve não pode), com o log em arquivo;
    - o log tem a linha `mediaremote adapter: <caminho dentro do .app>` (o `MediaRemoteSource::start` passa a registrar o caminho que usou, em `info`) e não tem o aviso de "no system source";
  - o `ui.yml`, sem mudança no passo de build, continua verde.
- [ ] **Step 5:** commit `feat(mac): adapter e CrispASR dentro do .app, caminho escolhido pelo tipo de build`.

### Task 3: Linux: `.deb` com os codecs e AppImage com o GStreamer, provados num contêiner limpo

**Files:**
- **Create:**
  - `scripts/release/verify-linux.sh DEB APPIMAGE`;
  - `scripts/release/linux-clean.Dockerfile`: `ubuntu:24.04` com só `xvfb`, `dbus`, `dbus-x11`, `curl`, `ca-certificates` e o `bun` fixado. Nenhum `gstreamer1.0-plugins-bad`, `-libav` nem `-good`.
- **Modify:**
  - `scripts/headless/run-linux.sh`: `LINEA_APP` (opcional) troca o binário de `target/debug/linea` por outro, por exemplo um AppImage extraído (`squashfs-root/AppRun`). Sem ela, nada muda.
  - `.github/workflows/package.yml`: job `package-linux` em `ubuntu-22.04` (decisão 6).

- [ ] **Step 1: Testes que falham:**
  - `verify-linux.sh` sobre o `.deb`:
    - `dpkg-deb -f DEB Depends` contém os três pacotes;
    - `dpkg-deb -x` e `guard.sh` no `usr/bin/linea`.
  - `verify-linux.sh` sobre o AppImage:
    - `--appimage-extract` e `guard.sh` no `usr/bin/linea`;
    - os plugins `libgstlibav.so`, `libgstmatroska.so`, `libgstisomp4.so`, `libgstvpx.so`, `libgstopus.so` e `libgstdav1d.so` existem dentro do `squashfs-root`.
  - **Licença do que vai junto:** registrar `ffmpeg -version` da máquina de build (se tem `--enable-gpl`) e a lista dos `.so` embutidos (decisão 6).
- [ ] **Step 2:** `package-linux` falha antes da config da Task 1 (sem `depends`, sem plugins).
- [ ] **Step 3:** a montagem com `bunx tauri build --bundles deb,appimage` em `ubuntu-22.04`, com os pacotes de build do `ci.yml` mais os seis do GStreamer do `embed-gate.yml`.
- [ ] **Step 4: Prova em máquina limpa.**
  - **No CI:**
    - no contêiner de `linux-clean.Dockerfile`, `apt-get install -y ./linea_*.deb` instala os três codecs como dependência (`dpkg -s gstreamer1.0-libav`);
    - num contêiner novo do mesmo Dockerfile, o AppImage de release parte sob Xvfb (`APPIMAGE_EXTRACT_AND_RUN=1`), fica vivo 20 s e o log não tem `panic` nem `GStreamer` com erro de plugin faltando.
  - **Na máquina Linux de testes (IP residencial, a mesma do plano 5):**
    - um AppImage montado com `--features control` e o mesmo layout;
    - no contêiner limpo, `LINEA_APP=squashfs-root/AppRun LINEA_E2E_YOUTUBE=1 sh scripts/headless/run-linux.sh "bun test tests/e2e/player-youtube.e2e.test.ts"` passa: o player oficial toca só com o GStreamer do AppImage;
    - o mesmo teste prova o `OwnIdentity` no app empacotado (plano 5, Task 8, Step 3).
  - **Separar a causa de uma falha:** dentro de um contêiner, o sandbox do WebKitGTK (bubblewrap) pode falhar por si, com ou sem codecs. O step registra à parte o erro do processo do WebKit (`WebKitWebProcess`, `bwrap`) e o do GStreamer (`GST_DEBUG=2`), para uma falha de sandbox não ser lida como "GStreamer faltando". O contêiner roda com `--security-opt seccomp=unconfined` só se o erro for do `bwrap`, e o step diz isso.
  - **Se o AppImage não abrir no Ubuntu 24.04** (a restrição de namespaces sem privilégio do AppArmor atinge o sandbox do WebKitGTK; não medido): registrar o erro e levar ao dono, sem contorno silencioso.
- [ ] **Step 5:** commit `feat(linux): .deb com os codecs do player e AppImage com GStreamer, provados em contêiner limpo`.

### Task 4: Windows: instalador NSIS com o runtime do Visual C++, provado numa máquina sem ele

**Files:**
- **Create:**
  - `src-tauri/windows/hooks.nsh`: `NSIS_HOOK_POSTINSTALL` (chave `installerHooks`, `tauri-utils-2.11.0/src/config.rs:1236`):
    - se faltar em `$SYSDIR` algum de `MSVCP140.dll`, `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` ou `VCOMP140.dll`, roda `$INSTDIR\vc_redist.x64.exe /install /quiet /norestart` (o recurso vai para a raiz de `$INSTDIR`, pelo mapeamento abaixo; conferir no primeiro build NSIS e, se o bundler o puser noutro lugar, mudar o hook, o mapeamento e o `verify-windows.ps1` juntos);
    - aceita os códigos de saída 0, 1638 (versão igual ou mais nova já instalada) e 3010 (pede reinício);
    - em qualquer outro, avisa e segue: o app abre, e a sincronia mostra `unavailable("windows-runtime")`;
    - no fim, apaga o `vc_redist.x64.exe` de `$INSTDIR`.
  - `src-tauri/tauri.bundle-windows.conf.json`: `bundle.resources: {"<staged>/vc_redist.x64.exe": "vc_redist.x64.exe"}` e `bundle.windows.nsis.installerHooks: "windows/hooks.nsh"`;
  - `scripts/release/stage-windows.ps1 OUT`: baixa o `vc_redist.x64.exe` da URL permanente da Microsoft e confere o sha256 fixado no próprio script (versão e hash registrados no comentário; quando a Microsoft trocar o arquivo, o job falha e o hash é atualizado num PR);
  - `scripts/release/verify-windows.ps1 INSTALLER`;
  - `scripts/release/nsis-hook.test.ts`.
- **Modify:** `.github/workflows/package.yml` (job `package-windows`, `windows-2025`).

- [ ] **Step 1: Testes que falham:**
  - `nsis_hook_lists_the_same_dlls_as_the_sync`: os quatro DLLs do VC++ que o `hooks.nsh` confere são exatamente os quatro primeiros de `WINDOWS_RUNTIME_DLLS` em `crates/linea-sync/src/asr/system.rs` (lidos do fonte Rust pelo teste), sem os dois do Media Foundation.
  - `the_redist_is_pinned`: `stage-windows.ps1` tem um sha256 de 64 dígitos hexadecimais e recusa um arquivo que não bate.
  - `verify-windows.ps1`:
    - instala em silêncio (`INSTALLER /S`) num diretório temporário do usuário;
    - `linea.exe` existe;
    - `guard.sh` (por `bash`) no `linea.exe` instalado;
    - nenhum `vc_redist.x64.exe` sobra em `$INSTDIR`;
    - desinstala em silêncio.
- [ ] **Step 2:** falham.
- [ ] **Step 3:** implementar. A versão `staticVCRuntime` do próprio `linea.exe` fica no padrão do Tauri (`tauri-utils-2.11.0/src/config.rs:4506-4510`). O hook existe só para o CrispASR, que importa esses DLLs (`system.rs`, comentário das linhas 1–3).
- [ ] **Step 4: Prova numa máquina sem o runtime.**
  - O `windows-2025` do GitHub e a VM Windows de testes já têm o redistributable (a VM o instalou na recriação), então lá o hook só exercita o caminho "já tem".
  - A prova do caminho "falta" roda no Windows Sandbox dentro da VM de testes. Se a virtualização aninhada não deixar o Sandbox abrir, roda numa VM nova, sem o redistributable.
  - Lá:
    - o instalador de release instala o redistributable (um único pedido de UAC, esperado no modo `currentUser`);
    - os quatro DLLs aparecem em `System32`.
  - Registrar se o SmartScreen apareceu no instalador baixado pelo navegador (esperado: sim, sem Authenticode).
- [ ] **Step 5:** commit `feat(windows): instalador NSIS instala o runtime do Visual C++ quando falta`.

### Task 5: O updater dentro do app

**Files:**
- **Create:**
  - `src-tauri/src/update.rs`;
  - `src/lib/update.ts`, `src/lib/update.test.ts`, `src/lib/UpdateNotice.svelte`.
- **Modify:**
  - `src-tauri/Cargo.toml`: `tauri-plugin-updater = "2"` (fixado pelo `Cargo.lock`) e `tauri-plugin-process` só se o restart do próprio `tauri` não bastar (conferir no Step 1);
  - `src-tauri/src/{lib.rs,settings.rs,window.rs}` (o item "Procurar atualizações automaticamente" na bandeja, que liga e desliga `check_updates`), `src-tauri/src/control/server.rs`, `tools/linea-ctl.ts`, `tools/linea-ctl.test.ts`;
  - `scripts/release/forbidden-strings.txt`, se a Task 1 ainda não tiver `LINEA_UPDATER_URL` e `LINEA_UPDATER_POLICY`;
  - `src-tauri/tauri.conf.json`:
    - `bundle.createUpdaterArtifacts: true`;
    - `plugins.updater.pubkey: "<chave pública do dono>"`;
    - `plugins.updater.endpoints: ["https://github.com/gabrielaguiar96/linea/releases/latest/download/latest.json"]`;
  - `src/App.svelte` (onde o aviso aparece), `src/lib/i18n.ts`;
  - `scripts/release/release-config.test.ts`;
  - `THIRD_PARTY.md`, se o plugin trouxer código de terceiros fora da família Tauri.

**Interfaces:**
- **Produces:**
  - `enum UpdatePolicy { SelfUpdate, NotifyOnly, Off }` e `fn policy(bundle: Option<BundleType>) -> UpdatePolicy`:
    - `App`, `AppImage`, `Nsis` → `SelfUpdate`;
    - `Deb`, `Rpm` → `NotifyOnly`;
    - `Msi` → `SelfUpdate`, só se a decisão 5 escolher MSI;
    - `None` → `Off`;
    - o resto → `Off`.
  - `UpdateState` (serde camelCase):
    - `{ current: String, policy, status }`;
    - `status`: `idle`, `checking`, `available { version, notes, url }`, `downloading { percent }`, `ready`, `failed { reason: "network" | "signature" | "manifest" | "install" }`, `upToDate`.
  - **Comandos Tauri** (o webview não recebe `updater:*`):
    - `update_state() -> UpdateState`;
    - `update_install()`: com `SelfUpdate` e `available`, baixa, instala e reinicia; com `NotifyOnly`, abre o `url` da release no navegador;
    - evento `linea://update` a cada mudança.
  - `Settings.check_updates: bool`, ligado e desligado pelo item da bandeja (`window::install_tray`), que mostra a marca do estado. O `Default` é escrito à mão, com o valor da decisão 2, porque o `#[serde(default)]` do contêiner usa o `Default` da struct.
  - **Agenda:**
    - primeira checagem 30 s depois da partida, depois a cada 6 h, só com `check_updates` e `policy != Off`;
    - uma checagem falha vai para o estado e para o log, sem diálogo.
  - **Endpoint:**
    - no release, o do `tauri.conf.json`;
    - no build `control`, `LINEA_UPDATER_URL` pelo `updater_builder().endpoints(...)` do plugin; sem a variável, `policy` vira `Off`.
    - O teste do build `control` força a política por `LINEA_UPDATER_POLICY=self|notify`, porque o binário de `cargo build` não tem tipo de bundle. Essa variável também é só do `control` e já está no `forbidden-strings.txt` (Task 1).
  - **Rotas de controle:** `GET update` → `UpdateState`; `POST update/check`; `POST update/install`.
  - **`linea-ctl`:** `update`, `update check`, `update install` e `wait --update <status>`.
  - **UI:**
    - `updateNotice(state: UpdateState, locale) -> { text, action } | null`: aviso só em `available`, `downloading` e `ready`;
    - com `NotifyOnly`, o botão é "Ver novidades" e abre a página;
    - com `SelfUpdate`, "Reiniciar e atualizar";
    - em `failed` e `upToDate`, nenhum aviso;
    - o aviso nunca cobre a letra: fica na faixa de cima, como os controles da janela, e nunca na superfície `youtube` sobre o vídeo (plano 5, Global Constraints).

- [ ] **Step 1: Conferir o plugin na versão fixada** (ler o fonte baixado em `~/.cargo/registry` depois do `cargo add`, sem compilar no Mac) e registrar no PR:
  - quais chaves de plataforma o `latest.json` aceita: `{os}-{arch}` e/ou `{os}-{arch}-{installer}`. A documentação pública só cita `{os}-{arch}`; **não verificado**;
  - o que o plugin faz numa instalação `.deb` (instala por `pkexec`/`dpkg`, ou recusa);
  - o modo padrão do instalador no Windows;
  - como reinicia (`AppHandle::restart`).
  - A `policy` acima não depende da resposta: `.deb` só avisa de qualquer jeito. O `latest.json` da Task 6 usa as chaves que o plugin aceita.
  - **Como o `NotifyOnly` sabe a versão:** se o `check()` do plugin rodar numa instalação `.deb` e devolver a versão sem instalar nada, o `NotifyOnly` usa o `check()`. Se ele der erro fora do AppImage, o `NotifyOnly` faz o próprio `GET` do mesmo endpoint e lê só `version` e `notes`, sem baixar pacote. A escolha fica registrada no PR e coberta por `deb_learns_the_new_version` (Step 2).
- [ ] **Step 2: Testes que falham:**
  - **Rust** (`update.rs`):
    - `deb_installs_only_notify`;
    - `deb_learns_the_new_version`: com `NotifyOnly` e um `latest.json` local da 0.0.2, o estado vira `available { version: "0.0.2" }` sem nenhum pedido de pacote;
    - `bundles_that_replace_themselves_self_update` (`App`, `AppImage`, `Nsis`);
    - `no_bundle_means_off`;
    - `control_without_an_url_never_checks`: com `control` e sem `LINEA_UPDATER_URL`, a agenda não dispara nenhuma checagem.
  - **Rust** (`settings.rs`): `check_updates_defaults_to_the_owner_choice`, e um `settings.json` antigo, sem o campo, carrega com o padrão.
  - **TS** (`update.test.ts`):
    - `failed_checks_show_no_notice`;
    - `deb_offers_the_release_page`;
    - `self_update_offers_restart`;
    - `progress_is_shown_while_downloading`.
  - **Bun** (`release-config.test.ts`):
    - `the_updater_trusts_only_the_owner_key`: a `pubkey` é a da decisão 4 (o valor entra no teste);
    - `the_endpoint_is_github_releases`;
    - `createUpdaterArtifacts === true`;
    - `the_webview_gets_no_updater_permission`: `capabilities/default.json` sem `updater:`.
  - **`linea-ctl.test.ts`:** os pedidos de `update`, `update check` e `update install`.
- [ ] **Step 3:** falham. **Step 4:** implementar. **Step 5:** passam (`cargo test -p linea --features control` e `bun test`, no CI e na máquina Linux de testes).
- [ ] **Step 6:** commit `feat(update): updater assinado pelo GitHub Releases, com regra por tipo de pacote`.

### Task 6: Workflow de release: rascunho com os pacotes, o `latest.json` e a guarda nos binários empacotados

**Files:**
- **Create:**
  - `.github/workflows/release.yml`;
  - `scripts/release/latest-json.ts` e `scripts/release/latest-json.test.ts`;
  - `scripts/release/check-version.ts` e `scripts/release/check-version.test.ts`;
  - `scripts/release/mac-signing.sh MODE`, testado por `scripts/release/mac-signing.test.ts`.
- **Modify:** `.github/workflows/package.yml`: os três jobs `package-*` viram um workflow reutilizável (`workflow_call`), chamado pelo `package.yml` (PR, sem publicar) e pelo `release.yml` (tag, publicando).

**Interfaces:**
- **Produces:**
  - `check-version.ts TAG`: sai com 0 só se `TAG == "v" + version do Cargo`. Recusa tag com sufixo.
  - `latestJson({ version, notes, pubDate, artifacts: { path, signature }[] }) -> object`:
    - `.app.tar.gz` → `darwin-aarch64`;
    - `.AppImage` → `linux-x86_64`;
    - `-setup.exe` (NSIS) → `windows-x86_64`;
    - mais as chaves `{os}-{arch}-{installer}`, se a Task 5, Step 1, mostrar que o plugin as lê;
    - o `url` de cada um é `https://github.com/gabrielaguiar96/linea/releases/download/v{version}/{arquivo}`;
    - o `signature` é o conteúdo do `.sig`;
    - erro se faltar o `.sig` de algum, ou se vier um `.deb`.
  - `mac-signing.sh MODE`:
    - `adhoc` → sai com 0 só se nenhum `APPLE_*` estiver definido;
    - `developer-id` → sai com 0 só se os seis segredos das Global Constraints estiverem definidos, e grava o `.p8` num arquivo temporário (`APPLE_API_KEY_PATH` vai para o `GITHUB_ENV`);
    - qualquer outro valor → 1.

- [ ] **Step 1: Testes que falham:**
  - `latest_json_maps_each_artifact_to_its_platform`;
  - `a_missing_signature_fails`;
  - `deb_is_never_an_update_target`;
  - `the_tag_must_match_the_cargo_version` (`v0.1.0` passa, `v0.1.1` e `v0.1.0-rc.1` reprovam);
  - `mac_signing_refuses_developer_id_without_its_secrets`, `mac_signing_refuses_adhoc_with_apple_secrets`, `mac_signing_refuses_an_unknown_mode`;
  - `release_runs_the_guard_on_every_package`: o `release.yml` (ou o reutilizável) chama `verify-macos.sh`, `verify-linux.sh` e `verify-windows.ps1`, e os três chamam `guard.sh`.
- [ ] **Step 2:** falham. **Step 3: Implementar o `release.yml`:**
  - `on: push: tags: ["v*"]` e `workflow_dispatch` com a entrada `tag`;
  - `permissions: contents: read` no topo; `contents: write` só no job `publish`;
  - **jobs:**
    - `check` (`check-version.ts`);
    - `package-macos`, `package-linux`, `package-windows`:
      - pelo reutilizável;
      - com `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, reprovando se vazios;
      - o Mac com `mac-signing.sh "${{ vars.LINEA_MAC_SIGNING }}"` antes do build;
    - `publish` (precisa dos três):
      - baixa os artefatos;
      - gera o `latest.json`;
      - `gh release create "$TAG" --draft --verify-tag --title "Linea $VERSION" --notes-file …` com os pacotes, os `.sig` e o `latest.json`.
  - As notas vêm de `docs/releases/v{version}.md` (obrigatório; o `check` reprova sem ele).
  - **Fila do Mac:** a fila de Macs do GitHub costuma travar. O `package-macos` tem `timeout-minutes: 120` e nenhum job espera o Mac para mais nada; o rascunho só nasce com os três.
- [ ] **Step 4: Verificar.**
  - Um `workflow_dispatch` com `tag: v0.1.0`, sobre uma tag criada só para o ensaio (a tag e o rascunho são apagados depois, com o OK do dono), faz nascer o rascunho com:
    - `Linea_0.1.0_aarch64.dmg`, `Linea.app.tar.gz` (+ `.sig`);
    - `linea_0.1.0_amd64.deb`, `Linea_0.1.0_amd64.AppImage` (+ `.sig`);
    - `Linea_0.1.0_x64-setup.exe` (+ `.sig`);
    - `latest.json`.
  - Os nomes exatos vêm do bundler e são registrados no PR. O `latest-json.ts` casa por sufixo, não pelo nome inteiro.
- [ ] **Step 5:** commit `ci(release): rascunho de release com pacotes, latest.json e guarda nos binários empacotados`.

### Task 7: O updater de ponta a ponta, em background

**Files:**
- **Create:**
  - `tests/release/update-server.ts`: um servidor HTTP local que serve um `latest.json` e um pacote a partir de uma pasta, contando os acessos;
  - `tests/e2e/update.e2e.test.ts` (`LINEA_E2E_UPDATE=1`; sem ele, pula);
  - `scripts/release/build-update-fixture.sh OS OUT`:
    - monta duas vezes o mesmo commit, com a feature `control`;
    - `--config '{"version":"0.0.1"}'` e `'{"version":"0.0.2"}'`;
    - a mesma chave descartável e `--config` com a `pubkey` dela;
    - gera o `latest.json` da 0.0.2 por `latest-json.ts` e uma cópia com a assinatura trocada (`bad/`).
- **Modify:** `.github/workflows/package.yml`: job `update-e2e-linux` (PR) e `update-e2e-macos` e `update-e2e-windows` (`workflow_dispatch` e toda tag, antes do `publish`).

- [ ] **Step 1: Testes que falham** (a 0.0.1 instalada, a 0.0.2 servida em `http://127.0.0.1:47920`; `LINEA_UPDATER_POLICY=self`, `LINEA_UPDATER_URL` apontando para o servidor):
  - `an_update_installs_and_relaunches`:
    - `update check` dá `available { version: "0.0.2" }`;
    - `update install` passa por `downloading` e reinicia;
    - depois do reinício, `GET update` dá `current == "0.0.2"`.
  - `an_update_with_a_bad_signature_is_refused`: com o `latest.json` de `bad/`, `failed { reason: "signature" }`, `current` continua `0.0.1` e o arquivo do app não mudou (sha256 igual).
  - `an_unreachable_endpoint_is_a_quiet_failure`: com a URL numa porta fechada, `failed { reason: "network" }`, nenhum diálogo (`state.control.windows == 1`, plano 5).
  - `notify_only_never_downloads`: com `LINEA_UPDATER_POLICY=notify`, `update install` não pede o pacote ao servidor (contador em 0) e grava a URL da release em `state.control.openedUrls`.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Rodar.**
  - **Linux:** o AppImage da 0.0.1 sob `run-linux.sh` com `LINEA_APP`. O `on_exit` também mata o processo que o reinício cria (pelo caminho do AppImage). O reinício troca o pid: o teste espera a CLI voltar a responder, não o pid.
  - **Mac:** o `.app` da 0.0.1 numa pasta temporária, pelo `scripts/run-app.ts` do plano 5. O `.app` instalado ganha o atributo de quarentena antes da partida (`xattr -w com.apple.quarantine …`), como um download do navegador, e o teste confere que a 0.0.2 instalada pelo updater **não** tem o atributo.
    - **Quarentena no framework (caminho A):** um download de verdade põe `com.apple.quarantine` em todos os arquivos do bundle. O adapter é carregado pelo `/usr/bin/perl`, outro processo, e ninguém sabe se o "Abrir assim mesmo" do app cobre essa carga. O step aplica a quarentena recursivamente (`xattr -r -w`) no `.app` **de release** do caminho A, roda o `get` do adapter pelo perl e registra se o framework carrega. Se não carregar, a instalação baixada pelo navegador fica sem MediaRemoteSource, que é a cena principal: o resultado vai para a decisão 1 antes da primeira release.
    - **`OwnIdentity` no app empacotado** (plano 5, Task 8, Step 3): o `.app` `control` mantém `app.linea.desktop`, então a conferência vale aqui, com `LINEA_MEDIAREMOTE_DIR` apontando para o adapter preparado; o teste real com YouTube roda no Mac do dono, uma vez, como no plano 5.
  - **Windows:** o NSIS da 0.0.1 instalado em silêncio num diretório temporário, e o teste pelo `run-app.ts`. Registrar qual identidade (AUMID ou nome do executável) o GSMTC dá ao app instalado e conferir o `OwnIdentity` com ela (plano 5, Task 8, Step 3); o teste com YouTube real roda na VM Windows de testes.
- [ ] **Step 4: Verificar.**
  - `update-e2e-linux` verde no PR;
  - `update-e2e-macos` e `update-e2e-windows` verdes num `workflow_dispatch`;
  - registrar os tempos e se apareceu algum diálogo do sistema no Windows (o instalador `passive` mostra uma barra de progresso; é esperado).
- [ ] **Step 5:** commit `test(update): atualização instalada, assinatura recusada e falha silenciosa nos três sistemas`.

### Task 8: Mac, caminho B: Developer ID e notarização (só depois da decisão 1)

Esta task só começa quando o dono tiver a conta Apple Developer e os segredos estiverem no repo. Até lá, a release sai pelo caminho A, e o `README` diz isso.

**Files:**
- **Modify:**
  - `scripts/release/verify-macos.sh`: com `LINEA_MAC_SIGNING=developer-id`, mais `spctl -a -vv -t exec` no `.app`, `spctl -a -vv -t open --context context:primary-signature` no `.dmg`, `xcrun stapler validate` no `.dmg`, e `codesign -dv` mostrando a `TeamIdentifier` e o `flags=0x10000(runtime)` nos três executáveis (`linea`, `crispasr` e o binário do framework);
  - `.github/workflows/release.yml`: com `developer-id`, as variáveis `APPLE_*` vão para o `tauri build`;
  - `src-tauri/tauri.bundle-macos.conf.json.in`: o `signingIdentity` passa a ser escrito pelo `stage-bundle.sh` a partir do modo (`-` ou o valor de `APPLE_SIGNING_IDENTITY`);
  - `README.md`: tira as instruções do Gatekeeper.

- [ ] **Step 1: Teste que falha:** `verify-macos.sh` em modo `developer-id` sobre o `.app` do caminho A reprova (`spctl` recusa).
- [ ] **Step 2:** um `workflow_dispatch` do `package-macos` com `LINEA_MAC_SIGNING=developer-id`:
  - a notarização volta `Accepted`;
  - o `verify-macos.sh` passa.
  - Se a Apple recusar por código de dentro sem assinatura ou sem hardened runtime (o `crispasr`, o framework), o `stage-bundle.sh` os assina com a identidade e `--options runtime --timestamp` antes do bundle, e o verify confere.
  - Ninguém mediu se o bundler do Tauri assina o `externalBin` e os `frameworks` com a identidade de Developer ID nem se o `APPLE_SIGNING_IDENTITY` passa por cima do `signingIdentity` da config; **não verificado**.
- [ ] **Step 3:** o `.dmg` notarizado, baixado pelo navegador no Mac do dono (uma vez, no horário que ele escolher), abre sem aviso do Gatekeeper.
- [ ] **Step 4:** `vars.LINEA_MAC_SIGNING` passa a `developer-id`. Commit `feat(mac): Developer ID e notarização no release`.

### Task 9: Documentação, primeira release e entrega ao dono

**Files:**
- **Create:** `docs/releases/v0.1.0.md`.
- **Modify:**
  - `README.md`: seção "Install":
    - **Mac:** `.dmg`, e no caminho A, o Gatekeeper ("Abrir assim mesmo" e a linha do `xattr`);
    - **Windows:** o SmartScreen; o Media Feature Pack nas edições "N";
    - **Linux:** `sudo apt install ./linea_*.deb` ou o AppImage (`chmod +x`);
    - **atualizações:** o que o app pede ao GitHub e como desligar (o item "Procurar atualizações automaticamente" da bandeja).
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
  - a lista do que ficou para ele: publicar o rascunho e, se escolher, o caminho B.
  - O merge e a publicação esperam o OK dele.
- [ ] **Step 4:** commit `docs(release): instalação, release e terceiros`.

---

## Decisões para o dono

1. **Conta Apple: quando.**
   - O spec diz "conta Apple paga" e "app notarizado no Mac" (seções 2, item 5, e 3). Hoje não há conta: o `tauri.conf.json` não tem identidade de assinatura, e sem Team ID não há notarização.
   - **Recomendo** sair já pelo caminho A (ad-hoc) para os testes e para os primeiros usuários, e comprar a conta antes do anúncio público (plano 9, README e GIF). A Task 8 fica pronta para o dia da compra.
   - **Custo:**
     - no caminho A, cada pessoa no Mac passa pela tela do Gatekeeper uma vez, o que fere a "instalação sem atrito" do spec;
     - no caminho B, US$ 99 por ano e a guarda de mais seis segredos.
   - **Depende de uma medida da Task 7:** se o framework do adapter, em quarentena, não carregar pelo perl depois do "Abrir assim mesmo", o caminho A perde a fonte de mídia do Mac para quem baixou pelo navegador. Nesse caso, recomendo comprar a conta antes da primeira release pública, não só antes do anúncio.
2. **Atualização automática: padrão ligado ou desligado.**
   - **Recomendo** checar sozinho (ligado), avisar, e instalar só no clique.
   - **Custo:** um pedido ao GitHub a cada 6 h, que revela o IP e a versão ao GitHub. Desligado por padrão, quase ninguém atualiza, e uma correção do yt-dlp ou da InnerTube não chega.
3. **Canal e hospedagem do updater.**
   - **Recomendo** o `latest.json` estático no GitHub Releases (spec 4.7), sem servidor.
   - **Custo:**
     - o `releases/latest` ignora pré-releases e rascunhos, então toda versão que deve chegar aos usuários é uma release normal (a versão `0.x` e o texto dizem "beta");
     - não há canal beta separado; um canal desses pediria um segundo `latest.json` fixo numa tag (por exemplo `channel-beta`).
4. **Chave do updater: quem gera e onde fica.**
   - **Recomendo** que o dono gere um par novo no Mac dele (`bunx tauri signer generate -w <arquivo>`, um comando leve) e:
     - ponha a privada e a senha nos segredos do repo;
     - guarde uma cópia off-line (gerenciador de senhas);
     - não reaproveite a chave do repo arquivado.
   - **Custo:** perder a chave quebra a atualização de todo mundo que já instalou: cada um teria de baixar de novo à mão. Vazar a chave deixa alguém publicar uma "atualização" que os apps aceitam.
5. **Windows: tipo de instalador e o runtime do Visual C++ dentro dele.**
   - **Recomendo** NSIS em `currentUser`, levando o `vc_redist.x64.exe` (cerca de 25 MB a mais; tamanho medido na Task 4) e instalando-o só quando falta.
   - **A favor:** instala sem administrador; tem ganchos para o runtime; o updater o roda em modo `passive`.
   - **Custo:**
     - o MSI é o formato que empresas distribuem por política (GPO), e o NSIS não;
     - em `currentUser`, instalar o redistributable (só quando falta) pede UAC uma vez;
     - sem levar o runtime, quem não o tem fica sem sincronia por áudio até instalá-lo à mão: o app mostra `unavailable("windows-runtime")`, mas a pessoa não sabe o que fazer.
6. **Linux: formatos, GStreamer embutido e base do build.**
   - **Recomendo** `.deb` e AppImage, como no spec, montados em `ubuntu-22.04` (glibc 2.35: Debian 12, Ubuntu 22.04 e 24.04, Mint 21+). Sem `.rpm`, Flatpak ou Snap no beta.
   - **Custo:**
     - o AppImage com `bundleMediaFramework` leva os plugins do GStreamer e o `gst-libav` com o FFmpeg do Ubuntu. Se esse FFmpeg for `--enable-gpl` (a Task 3 confere), o pacote leva código GPL dentro de um app MIT, o que pede a oferta de fonte e o registro no `THIRD_PARTY.md`; os decodificadores H.264/AAC têm patentes em alguns países. A alternativa, um AppImage sem codecs, é mais simples de licenciar, mas o player pode não tocar;
     - o `ubuntu-24.04` exigiria glibc 2.39 na máquina do usuário; o `ubuntu-22.04` dos runners do GitHub tem prazo de aposentadoria, não conferido para 2027, e um WebKitGTK mais velho que o do 24.04, onde o plano 5 mediu o player.
7. **CrispASR do Mac: dentro do `.app` ou baixado no primeiro uso.**
   - **Recomendo** dentro do `.app`: uma regra só no Mac; assinado e, no caminho B, notarizado junto; funciona sem rede logo depois de instalar (o modelo ainda vem sob demanda, spec 4.7).
   - **Custo:** o tamanho do binário em todo download (medido na Task 2; não medido ainda). A alternativa é publicar o binário do Mac como asset da release e baixá-lo com sha256 fixado, como no Linux e no Windows (`provision.rs:63-79`).
8. **Mac: só Apple Silicon e macOS 15 ou mais novo.**
   - **Recomendo** só arm64 (o CrispASR do projeto é Metal em arm64, e o spec só mediu Apple Silicon) e mínimo 15.0 (a menor versão em que alguém mediu o app, o `macos-15` do GitHub).
   - **Custo:** Macs Intel e quem está no macOS 14 ou antes ficam de fora. Baixar o mínimo pede medir o `mediaremote-adapter` e o WKWebView do player nessas versões.
9. **Homebrew (o "bônus" do spec 4.7).**
   - **Recomendo** só depois do caminho B.
   - O Homebrew 5.0 marcou para desativar, em setembro de 2026, os casks que não passam no Gatekeeper, e tirou o `--no-quarantine` (notas do Homebrew 5.0.0 e 6.0.0). Não conferi se a desativação aconteceu.
   - Um tap próprio com o app ad-hoc teria o mesmo atrito do `.dmg` e mais um repo para manter.
