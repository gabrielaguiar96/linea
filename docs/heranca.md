# Herança do código antigo

O Linea foi reescrito a partir do repo privado `lyric-overlay-plus` por transplante seletivo. Os módulos vieram com os seus testes, e o resto ficou arquivado lá. Este arquivo registra de onde veio cada parte.

## Módulos transplantados

| Módulo no repo novo | Origem (`ref:caminho`) | Testes que vieram |
|---|---|---|
| `src-tauri/Entitlements.plist`, `Info.plist`, `tauri.conf.json` (entitlements) | `48e7fbb4` (só a config) | `scripts/bundle-config.test.ts` (novo) |

## Inventário das branches nunca mergeadas (spec 7.1)

São 25 branches remotas fora do master. Só 4 commits trazem correção de produto que ainda falta:

| Commit | O que é | Destino |
|---|---|---|
| `f31057fe` | Letras: identidade corrigida no mesmo vídeo, `LyricTimingQuality`, cache v4 | **Trazer.** Fonte dos arquivos de letra (plano 1) |
| `48e7fbb4` | Assinatura macOS: entitlements separados do `Info.plist` | **Trazer** só a config (plano 1, Task 1), sem `automation.apple-events` |
| `5fa935bc` | Fundo compartilhado do painel flutuante (`FloatingPanel.svelte`) | **Trazer** no plano da UI flutuante |
| `3e474418` | Ação de superfície tipada (`resolveSurfaceAction`) | **Trazer só o padrão** no plano da UI; os comandos dependiam do player antigo |

O resto foi descartado:

| Branches | Por quê |
|---|---|
| `chore/beta2..4-*-provenance`, `chore/beta4-windows-build`, `fix/lyrics-metadata-correction` | Cadeia da beta: só o que está acima é produto; o restante é CI, versão, evidência e Swift |
| `fix/moss-vulkan-runtime`, `feat/private-beta-delivery` | Já no master antigo; empacotamento da beta privada |
| `fix/linux-mpris-metadata`, `fix/beta-diagnostics-delivery`, `fix/onboarding-window-ownership`, `fix/mandatory-updater-signing`, `chore/restore-linux-ci-runner` | Já no master antigo |
| `feat/beta-package-candidate-80` (`-v2`, `-v3`) | Vazias |
| `chore/closed-beta-readiness` | Só docs da beta fechada |
| `fix/web-ui-parity-gaps` | Só faz sentido com o painel Swift, que não vem |
| `devin/*` | Provisionamento de ASR contrário ao rumo atual; skill de teste do Windows antigo |
| `spike/cross-platform-shell-bakeoff` | Spike Electron × Tauri, decidido (Tauri) |
