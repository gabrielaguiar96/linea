# Linea — retomada como beta aberto (design)

> Registro histórico deste spec (texto da época). O código e os docs antigos que ele cita ficam no repo privado arquivado `lyric-overlay-plus`.

- **Data:** 2026-12-05
- **Status:** rascunho para aprovação do dono
- **Origem:** revisão das decisões antigas do projeto (conversa de 2026-12-05) seguida de sessão de escopo com o dono.

Convenção: **[dono]** = decidido pelo dono nesta sessão. **[proposta]** = chamada do autor do design, que o dono pode corrigir. O que não tem marca é fato medido no repo.

---

## 1. Intenção e porquê

O dono quer retomar o Linea (parado desde 2026-10-09) como **beta aberto, com código aberto no GitHub e distribuição pelo GitHub Releases**. O objetivo agora é portfólio e perfil no GitHub; estrelas e usuários são bônus. **Monetização está fora da pauta.** [dono]

**O produto é letra sincronizada para qualquer música que a pessoa estiver tocando, em qualquer lugar, sempre sincronizada.** O dono não abre mão disso: um app que só mostra o tempo cru do LRCLIB é "fraco demais e não vale a pena". [dono]

A retomada acontece porque a revisão encontrou decisões antigas tomadas por restrição e não por mérito. Exemplos: o ShazamKit foi descartado por falta de conta Apple, e o Parakeet foi descartado porque rodava sobre a música inteira. Também havia acúmulo sem corte: três motores de player e três fontes de "o que está tocando". O código não é velho (é de mai–out/2026). O problema era escopo e direção.

## 2. Objetivos, não-objetivos, anti-objetivos

**Objetivos do beta aberto**

1. Letra aparece em **< 3 s** depois da troca de faixa (princípio já existente do projeto).
2. Quando o tempo do LRCLIB estiver errado (clipe com introdução, versão ao vivo, letra sem tempo), a sincronia fica exata em **~10 s** [dono], medidos de ponta a ponta (troca de faixa → correção confiável na tela).
3. Funciona com **qualquer player** em macOS, Windows e Linux [dono + proposta das 3 plataformas, aceita]:
   - apps (Spotify, Apple Music/Music, YouTube Music desktop);
   - navegador (YouTube, YouTube Music).
4. Línguas obrigatórias: **português (BR), inglês, espanhol, coreano/japonês/chinês**. [dono]
5. Primeira impressão de repo popular: README com GIF, instalação sem atrito, app notarizado no Mac. [dono: conta Apple paga]
6. **Player de YouTube dentro do Linea** com o player oficial embutido: busca, fila e letra ao lado. [dono]
7. **Tradução e romanização da letra.** A romanização é local; a tradução vem de um servidor do Linea, que só recebe qual é a letra (4.6). [dono, 2026-12-26; antes, as duas locais]

O dono rejeitou explicitamente um beta "minúsculo e desinteressante". Como o objetivo é ganhar estrelas, o beta precisa ter efeito "uau", e não só o núcleo mínimo.

**Não-objetivos do beta**

- **Player multisserviço antigo**: login em YTM/Spotify/Apple Music, os três motores por plataforma e o PlayerEngine Swift. [dono] O código fica arquivado no repo antigo.
- Spotify tocando dentro do Linea por engenharia reversa (pathfinder, connect-state, monkey-patch). [dono] Spotify continua suportado como fonte, pela API de mídia do sistema.
- Tocar YouTube escondido ou sem anúncio.
- Monetização, licença, checkout, expiração de beta, worker de controle de beta. [dono: open source + portfólio]
- ShazamKit e captura do áudio do sistema. Ficam para depois do beta, como possíveis acréscimos. [dono]
- Gerar letra por ASR quando não existe letra. Princípio antigo do dono: "letra sempre existe; ASR é só para sincronia". [proposta: manter]

**Anti-objetivos (fracasso mesmo que funcione)**

- Sair com sincronia só "do LRCLIB" sem correção por áudio. [dono]
- Instalação que exige GPU dedicada, ou que precisa baixar o modelo antes de mostrar qualquer letra. Isso fere o "sempre". [proposta derivada; limite de tamanho na seção 4.7]
- Repo público que expõe infraestrutura pessoal, memórias de agentes ou docs contraditórios. [proposta derivada do objetivo de portfólio]
- Voltar a ter vários caminhos paralelos para a mesma coisa sem regra clara de escolha.

## 3. Restrições

- **Conta Apple Developer:** paga [dono]. Destrava notarização e Team ID (keychain sem prompt).
- **Chrome Web Store:** a conta de US$ 5 é necessária para a extensão instalável. [proposta: pagar]
- **Riscos jurídicos aceitos:**
  - yt-dlp como ferramenta externa: risco baixo. O youtube-dl foi derrubado em 2020 e restaurado; o yt-dlp segue no GitHub.
  - Letras de LRCLIB/NetEase: risco baixo.
  - MediaRemote no Mac via `mediaremote-adapter` (BSD-3): framework privado, risco técnico de quebrar, não jurídico.
- **Licenças:**
  - Cohere Transcribe 2 Nano: Apache-2.0, o modelo adotado em 2026-12-07.
  - CrispASR: MIT.
  - MOSS e Phonon-2.5 ficaram só no spike. O MOSS é Apache-2.0; o Phonon tem pesos CC-BY-4.0, que exigem atribuição.
- **Mac de desenvolvimento com 16 GB.** Teste, typecheck e benchmark pesados rodam numa máquina Linux separada, exceto o que exige Apple Silicon (MLX).

## 4. O produto no beta

### 4.1 Primeira impressão [dono]

- **Cena principal (topo do README e da landing):** janela flutuante com a letra sincronizada por cima do editor/desktop enquanto qualquer player toca (modos existentes Column, Wide e Bar).
- **Segundo ato:** "e no YouTube a letra vai para o vídeo", que é a letra colada no clipe, via extensão opcional. A gravação existente na landing (*Saboteurs*, CC BY) serve.

Ajustes na landing (`landing/index.html`) [proposta]:
- inverter a ordem (cena flutuante primeiro);
- reescrever "Or let Linea play" só para o YouTube (player oficial, busca, fila) e remover a promessa de login/busca/fila em YouTube Music, Spotify e Apple Music;
- acrescentar tradução e romanização;
- trocar "Closed beta, by invitation" por beta aberto com link para o GitHub;
- suavizar "No wrong lyrics".

### 4.2 De onde vem "o que está tocando" [dono]

| Plataforma | Fonte principal | Complemento |
|---|---|---|
| Windows | GSMTC (API oficial, `windows-rs`) | extensão (letra no vídeo, legendas) |
| Linux | MPRIS (D-Bus) | extensão |
| macOS | MediaRemote via `mediaremote-adapter` (qualquer app e navegador, inclusive Safari) | extensão |

Se o MediaRemote quebrar numa versão do macOS, o Mac fica temporariamente com AppleScript (apps Spotify/Music) mais a extensão até o conserto. [dono aceitou o risco]

**Regra de escolha** (evita o padrão de "vários caminhos"):
- **Quando o player do próprio Linea está tocando, ele é o dono do relógio** (seção 4.5).
- Fora isso, uma fonte por plataforma é a dona do relógio.
- A extensão não disputa o relógio. Ela só acrescenta a geometria do vídeo e as legendas.
- Exceção: quando a extensão reporta a mesma faixa com posição melhor, [proposta] quem decide é o construtor, com teste.

### 4.3 Letra

A resolução atual em camadas é mantida: CC do YouTube → LRCLIB → NetEase → letra do YTM, com upgrade progressivo sem piscar. Letras sem tempo **entram** no fluxo de sincronia, porque "qualquer música" exige isso. O `docs/beta.md` do repo antigo deixava esse caso para depois do beta.

**Letra sem tempo é outro algoritmo** [proposta]. A calibração global ajusta offset e escala sobre tempos que já existem. Na letra sem tempo, cada linha recebe o seu tempo a partir das âncoras do ASR, por alinhamento texto↔transcrição. A regra antiga contra "assar linha a linha" valia para letra que já tinha tempo e continua valendo lá. A meta de ~10 s vale para a linha atual e as seguintes; as linhas que já passaram não importam. O spike testa esse algoritmo com critério próprio (seção 5).

### 4.4 Sincronia (núcleo) [dono, com a forma final dependendo do spike]

1. A letra aparece em < 3 s com o tempo que vier.
2. Se houver legenda automática do vídeo (com extensão), ela calibra primeiro, sem baixar nada.
3. Senão, **ASR local**:
   - **Fonte do áudio: yt-dlp.**
     - Vídeo do YouTube: baixa o próprio vídeo.
     - Spotify, apps e outros: **busca a mesma faixa no YouTube Music**. [proposta: casar por duração ±2 s e preferir uploads "Topic", de estúdio]
     - O app atualiza o yt-dlp sozinho quando o YouTube quebra.
   - **Processamento em pedaços**, começando no ponto atual da música e seguindo à frente. Hoje o MOSS processa a música inteira (~50 s numa faixa de 4 min).
   - **Calibração:** mantém a arquitetura global (Theil-Sen + trust gate + seções). Os limites precisam ser revalidados com âncoras do modelo escolhido; foram ajustados com o Whisper.
4. **Um modelo só: Cohere Transcribe 2 Nano** (Apache-2.0, 450M) [dono, 2026-12-07, depois da comparação em `docs/spikes/sync-gate/results/asr-compare.md`].
   - **Um runtime nas três plataformas:** o mesmo GGUF Q8 (504 MB) pelo CrispASR (MIT), em modo servidor residente, sem Python.
     - Mac: Metal. Não há binário oficial para arm64, então o projeto compila o CrispASR.
     - Windows/Linux: Vulkan quando houver GPU, CPU quando não houver.
     - Medido em 2026-12-07: no Mac, o Metal tem a qualidade do MLX e corrige telephone partindo do meio, onde o MLX falha.
   - **Desempenho:**
     - Empata com o MOSS na qualidade em todas as línguas e dá o tempo de cada palavra.
     - Até a 1ª correção: 0,17–2,2 s no Mac com Metal, mediana 0,56 s no Vulkan, 0,9–9,9 s só na CPU.
   - **Dica de língua:** o app passa a língua da letra. Ela já se sabe antes de ouvir, porque a letra chega primeiro.
   - **Supervisão:** o app supervisiona o processo do modelo e o reinicia se cair. O servidor caiu 1 vez no Vulkan com a máquina muito carregada.
   - **O que isso substitui:** a divisão de 2026-12-06 (MOSS no Mac e com GPU; só CPU: Phonon para EN/ES/PT e MOSS para KO/JA/ZH).
5. **Máquina sem GPU capaz:** o "sempre" vale [dono]. A letra do LRCLIB aparece na hora e a sincronia se ajusta quando a correção chega, sem bloquear nada.
   - Números em `docs/spikes/sync-gate/RESULTS.md`.
   - **Pedaço sem voz:** no MOSS GGUF custava ~7 s e falhava. No nano, volta vazio e barato: 0 falhas no desktop Linux e 2 pedaços vazios no Mac. Detectar voz antes de mandar o pedaço ao modelo continua valendo, para poupar processamento.
   - **Relógio no Mac:** o app lê a data de reprodução que o player publica (`kMRMediaRemoteNowPlayingInfoCurrentPlaybackDate`), não o `timestamp` de chegada. Erro de 101 ms contra o Chrome; depois de um seek, 29 ms. Corrigido no PR #6 do repo novo. A sincronia por áudio não precisa corrigir o relógio.

Faixa que não existe no YouTube fica com o tempo do LRCLIB no beta. A captura do áudio do sistema é a evolução prevista. [dono]

### 4.5 Player de YouTube (player oficial) [dono]

- **O que é:** buscar clipes e músicas do YouTube, montar uma fila e tocar dentro do Linea no **player oficial embutido** (IFrame Player API), com a letra sincronizada ao lado ou embaixo do vídeo.
- **Um motor só:** o iframe dentro da UI Svelte, igual nas três plataformas. Não reaproveita os motores antigos (WKWebView/Swift, WebView2 oculto, Chromium por CDP).
- **Regras dos termos do YouTube:**
  - player **visível**, anúncios rodando normalmente, sem esconder nem bloquear;
  - nada cobrindo o player ou os controles dele; a letra fica fora da área do vídeo;
  - respeitar o tamanho mínimo e as regras de autoplay.
- **Relógio:** `getCurrentTime()` do próprio player é a melhor fonte de tempo possível, e esse player é o dono do relógio enquanto toca.
- **Sincronia:** o áudio para o ASR continua vindo do yt-dlp pelo ID do vídeo.
- **Busca** [proposta]: pela InnerTube (busca interna do YouTube, a mesma classe de risco do yt-dlp, já aceita). A API oficial custa 100 de 10.000 unidades por dia por busca (~100 buscas por dia para todos os usuários somados). O Google proíbe dividir a cota em vários projetos, e um app aberto não esconde chave. Fica como ajuste opcional "use a sua chave da API".
- **Fila:** local, no próprio Linea. Sem login no YouTube no beta [proposta].
- **Risco a confirmar no spike:** o player embutido rodando nos webviews do Tauri. Há relatos de erro de embed em apps sem "referrer"/origem válida, e no Linux o WebKitGTK depende dos codecs do sistema.

### 4.6 Tradução e romanização [dono]

- **Romanização:** 100% local, determinística e igual nas três plataformas. Japonês→romaji (tokenizador tipo Lindera), chinês→pinyin, coreano→romanização revisada (regras fixas). Aparece como linha secundária sob a original.
- **Tradução:** **pela internet, por um servidor do Linea que chama o Claude Haiku 5.5** [dono, 2026-12-26, no lugar dos modelos locais]. Condições do dono:
  - o app nunca manda texto: só a fonte da letra (LRCLIB ou NetEase), o número dela lá e o idioma de destino;
  - o servidor busca a letra ele mesmo, traduz e devolve só as traduções;
  - a chave da IA fica só no servidor;
  - limite por conexão e teto de US$ 10 por mês; estourado, nenhuma música nova é traduzida até virar o mês, e o resto segue;
  - cada letra é traduzida uma vez e guardada para todos;
  - nada do usuário é guardado nem registrado.
  - Uma tabela só diz as línguas ligadas: as sete medidas (coreano, japonês, chinês, inglês, espanhol, francês e vietnamita), para o português.
  - Sem internet ou com o teto estourado, a letra segue sem tradução, sem erro nem botão. Não vem de traduções prontas das fontes, para não abrir um segundo caminho.
  - Por que mudou: em 324 versos de KO, JA e ZH, com dois avaliadores, o Haiku acerta 97 e 98 %; os modelos que cabem na máquina da pessoa, de 66 a 92 %, com gigabytes de download e de memória (`docs/spikes/sync-gate/results/translation.md`).
  - Desenho, garantias e testes: `docs/plans/2026-12-14-fase1-traducao-romanizacao.md`.

### 4.7 Distribuição [proposta]

- **GitHub Releases** com o updater do Tauri assinado.
- **Mac:** notarizado; Homebrew cask como bônus.
- **Windows:** sem Authenticode no início; o README explica o SmartScreen.
- **Linux:** AppImage e .deb.
- **CI:** GitHub Actions hospedado, gratuito para repo público. Dispensa runners self-hosted para este projeto.
- **Diagnóstico:** só local, sem upload, coerente com "No account" da landing. O único servidor do Linea é o da tradução (4.6), que não registra nada de quem pede; a landing não pode mais dizer "no server" quando a tradução sair.
- **Modelos de ASR:** **até ~1 GB por modelo, baixado por língua** [dono], na primeira música daquela língua que precisar de sincronia. Exemplo: quem só ouve PT/EN/ES baixa só o modelo europeu. O progresso é visível, e o app funciona com o tempo do LRCLIB enquanto baixa. Modelo acima de ~1 GB não é aprovado pelo spike (os 3,6 GB do F32 atual no Windows/Linux estão fora).

## 5. Fase 0: spike de sincronia (aprovado ou reprovado da retomada)

**Antes de qualquer reescrita**, no repo antigo, `lyric-overlay-plus` (que já tem `scripts/asr-benchmark.mjs` e os dados `data/asr-benchmark-*.json`). Se reprovar, nada da Fase 1 acontece. O resultado volta ao dono.

### 5.1 Perguntas que o spike responde

1. **Tempo de ponta a ponta** (troca de faixa → correção confiável na tela) com:
   - yt-dlp frio, incluindo runtime JS e tokens;
   - busca da faixa equivalente no YTM (fontes Spotify);
   - transcrição do primeiro pedaço;
   - calibração.
2. **15 s de áudio passam no trust gate** sem casar um refrão repetido no lugar errado? Qual o menor pedaço que dá correção confiável?
3. **Qualidade por modelo**, ambos em pedaços:
   - **MOSS** 4bit (MLX no Mac, Vulkan no PC);
   - **Phonon-2.5** (Parakeet TDT 0.6B v3 com ajuste fino; 156 MB; MLX no Mac, CPU no Win/Linux; tempo por palavra). O Parakeet base achou 49 âncoras contra 37 do MOSS na faixa olivia em junho. Foi descartado só por rodar sem pedaços (`docs/asr-benchmark-ledger.md:221`, no repo arquivado `lyric-overlay-plus`).
   - Asiáticas: o MOSS nunca foi testado em coreano, japonês ou chinês; o Phonon não cobre essas línguas. Se nenhum servir, o spike registra os candidatos já medidos e rejeitados (Qwen3-ASR, alinhamento MMS) e o que mudou desde então.
   - **Risco conhecido dos pedaços:** o ledger já testou o MOSS em pedaços de 60 s. Perdeu qualidade nas emendas (103 → 87 segmentos) e não economizou RAM (`docs/asr-benchmark-ledger.md:206-209`, no repo arquivado `lyric-overlay-plus`). O spike mede de propósito pedaços menores com sobreposição; não presume que funciona.
   - **Letra sem tempo:** tempo por linha a partir das âncoras, medido contra o mesmo gabarito.
4. **Hardware:** Mac Apple Silicon (16 GB), PC com GPU (RX 6750 XT, Vulkan), **só CPU** (o mesmo PC, no Linux, com a GPU desligada para o processo) e, se possível, uma GPU integrada.
5. **Precisão do relógio** de cada fonte: MediaRemote, GSMTC e MPRIS, com app do Spotify, YouTube no Chrome e no Safari. Mede o erro de posição e a frequência de atualização. Ninguém mediu isso ainda (`research/mediaremote-nowplaying.md`, no repo arquivado `lyric-overlay-plus`, marca a posição em ms do MediaRemote como não comprovada), e a cena principal depende disso.
6. **Player oficial do YouTube nos três webviews do Tauri** (WKWebView, WebView2, WebKitGTK):
   - toca com anúncios, sem erro de embed;
   - o `getCurrentTime()` é preciso.
   Se não rodar em algum webview, o player volta ao dono antes da Fase 1.
7. **Tradução local:** um par de exemplo (por exemplo coreano→português) com tamanho, tempo para traduzir uma letra inteira e qualidade avaliada pelo dono numa amostra pequena. Não é critério de aprovação da retomada; só calibra a expectativa.

### 5.2 Conjunto de faixas [proposta]

- As 5 do benchmark atual: olivia, dai-dai, fufn, la-fama, oceano.
- Mais umas 8:
  - 2 em PT-BR;
  - 2 K-pop;
  - 1 J-pop;
  - 1 em mandarim (C-pop);
  - 1 versão ao vivo;
  - 1 clipe com introdução longa;
  - 1 tocada pelo Spotify (para exercitar a busca da faixa equivalente).
- **Gabarito sem anotação manual** [dono]. Hoje a métrica mede concordância com o próprio LRCLIB depois de tirar o offset, e não existe gabarito. As fontes do gabarito passam a ser:
  - **Faixas de estúdio:** letra sincronizada de alta qualidade (sincronia por palavra/linha do YouTube Music ou da Apple Music).
  - **Clipes, introdução longa e ao vivo:** a **legenda curada do próprio vídeo**, enviada pelo canal e não a automática, a exemplo dos clipes oficiais da Olivia Rodrigo. A escolha das faixas desses casos prioriza vídeos que têm legenda curada.
  - **Cuidados** [proposta]:
    - A legenda automática do YouTube não pode servir de gabarito, porque é entrada da calibração (seria circular).
    - Ao medir o ASR, a calibração por legenda fica desligada.
    - O spike registra a precisão típica da legenda curada (diferença entre duas fontes independentes na mesma faixa, quando houver) antes de julgar o critério de 300 ms.

### 5.3 Critério de aprovação [proposta, valores corrigíveis pelo dono]

| Critério | Mac Apple Silicon e PC com GPU | Só CPU |
|---|---|---|
| Tempo de ponta a ponta (mediana, onde o LRCLIB está errado) | ≤ 10 s | correção chega dentro do primeiro minuto |
| Erro de início de linha contra o gabarito (mediana) | ≤ 300 ms | ≤ 300 ms |
| Correções confiantes erradas (offset errado aplicado) | zero | zero |
| Cobertura de línguas | ao menos 1 modelo aprovado em PT-BR, inglês, espanhol, coreano, japonês e chinês | idem |
| Relógio da fonte | erro ≤ 150 ms depois de interpolação | idem |

**Reprovação parcial** (por exemplo, asiáticas sem modelo, ou CPU lenta demais): o spike devolve os números e as opções ao dono antes da Fase 1. Ninguém decide sozinho.

### 5.4 Forma do spike [proposta]

- **Código descartável.** Nada do spike vai para o repo novo sem passar pela Fase 1.
- **Prazo de referência: ~1 semana.** Se apertar, corta nesta ordem, do fim para o começo:
  1. qualidade por modelo em pedaços (Mac e PC com GPU);
  2. tempo de ponta a ponta com yt-dlp frio e busca da faixa equivalente;
  3. letra sem tempo;
  4. player oficial nos três webviews;
  5. só CPU;
  6. precisão do relógio das 3 fontes;
  7. tradução local;
  8. GPU integrada.

## 6. Abordagens consideradas para chegar ao beta

| | Como | A favor | Contra |
|---|---|---|---|
| **A. Repo novo + transplante** ✅ | Repo público com histórico limpo. Os módulos do escopo entram um por um, com os seus testes, e os arquivos gigantes são quebrados no caminho. | Portfólio limpo; conhecimento medido preservado nos testes. | Trabalho de transplante; risco de esquecer uma correção escondida (mitigado pelos testes portados). |
| B. Podar no lugar e publicar | Apagar o que saiu do escopo, enxugar docs e publicar o repo antigo. | Mais rápido até o primeiro build. | Herda os god-files, os docs contraditórios e a cultura de recibos. Exige varrer segredos e purgar memórias de agente e docs de infraestrutura pessoal. |
| C. Do zero | `research/` como especificação. | O mais limpo. | Redescobre na marra o que os testes guardam (limites de calibração, anúncio do YouTube, metadado atrasado). É o mais longo. |

**Escolhida: A.** [dono] Bônus que a decisão revela: sem o player embutido, o principal motivo para trocar Tauri por Electron desaparece. Os três webviews diferentes obrigavam três motores de player. **Tauri fica.** [proposta]

## 7. Fase 1: transplante (depois do spike aprovado)

### 7.1 Inventário obrigatório antes do primeiro módulo

- Umas 12 branches de beta3/beta4 nunca mergeadas, uma com +7,4 mil linhas de correções reais de UI e de letras. A correção de assinatura do Mac (`48e7fbb4`) só existe nelas. Classificar cada uma como "trazer" ou "descartar".
- Para cada módulo transplantado, a lista dos testes que vêm junto.

### 7.2 O que vem e o que fica (estimativa, não medição)

**Vem** (com os seus testes):
- letras e calibração (`src-tauri/src/lyrics/`, ~9,5 mil linhas, mais `lyrics/tests.rs` com 5,6 mil);
- `sync_pipeline/`;
- as partes de companion de `media/` (GSMTC, MPRIS; o `macos_mediaremote.rs` atual só tem o nome e precisa ser reescrito sobre o `mediaremote-adapter`);
- `video_bounds/` e `overlay/` (letra no vídeo);
- a aquisição de áudio e o ASR, reestruturados em pedaços;
- a extensão (~5 mil linhas, mais `content-script.test.js` com 6 mil);
- a UI Svelte (`src/`, modos Column, Wide e Bar).

Total estimado: ~30 mil das 68 mil linhas de Rust, mais o Svelte e a extensão.

**Fica no repo antigo (arquivado, privado):**
- o Swift de UI e de player (`floating-native/`, 47 mil linhas), exceto os helpers pequenos permitidos na seção 7.3;
- os motores de player (`windows_host/` engine, Chromium por CDP do Linux, `player_engine.rs`);
- `beta/`;
- as costuras de dogfood antigas (`LINEA_DOGFOOD`, `LINEA_DEBUG_EVAL`). O repo novo tem a CLI de controle da seção 7.4, escrita do zero;
- os runners self-hosted;
- os 168 mil de linhas de markdown. O `research/` entra resumido no repo novo.

**Ordem sugerida [proposta]:**
0. CLI de controle e fonte de mídia falsa (seção 7.4), para que todo o resto já nasça testável em background;
1. letras e calibração, com testes;
2. fontes de now-playing por plataforma;
3. UI flutuante;
4. sincronia em pedaços, conforme o spike;
5. player oficial do YouTube (busca, fila, letra ao lado);
6. romanização e tradução;
7. extensão e letra no vídeo;
8. empacotamento e updater;
9. README, GIF e landing.

### 7.3 Regras do repo novo [proposta]

- `AGENTS.md` curto: uma página.
- **Swift só como helper nativo pequeno** [dono]. Por exemplo, o executor MLX do modelo no Mac (hoje `moss-native`, ~300 linhas) e a cola da janela flutuante (área sem arrastar, redimensionamento ao vivo). **Nenhuma UI em Swift**: a UI é toda Svelte.
- Dívida técnica registrada de verdade.
- Testes em vez de recibos de evidência em markdown.
- Sem docs de infraestrutura pessoal.
- Licença **MIT**.
- Toolchain bun, mantida.
- A regra "sem fallbacks" é reescrita como "**uma fonte dona por decisão, com regra de escolha explícita e testada**". Escolha determinística por língua ou por plataforma é permitida. Cadeia de tentativa e erro não é.

### 7.4 Controle por CLI e teste em background [dono]

O dono quer que o app seja testado sem tocar no áudio dele e sem mostrar nada na tela dele. Por isso o app nasce controlável por fora.

**CLI de controle** (escrita do zero; nada das costuras antigas):
- **Ler o estado:** fonte, música, posição, letra, linha ativa, offset aplicado e de onde ele veio.
- **Disparar ações:** tocar, pausar, pular, buscar, trocar de fonte, abrir e fechar janelas.
- **Retrato da interface:** captura da janela renderizada e a árvore de elementos.
- Ligada só em build de desenvolvimento ou por variável de ambiente; ausente do release.

**Fonte de mídia falsa:**
- A CLI injeta "está tocando a música X na posição Y" no mesmo ponto em que entram as fontes reais (MediaRemote, GSMTC, MPRIS, extensão).
- O áudio para a sincronia vem de um arquivo local.
- Com isso, letra, sincronia, troca de faixa, pulo para o meio e interface são testados sem nenhum player real.

**Onde roda cada teste:**

| Camada | O que cobre | Onde roda |
|---|---|---|
| Fonte falsa | quase tudo: letra, sincronia, UI, fluxo | qualquer máquina; no Linux, a UI fica numa tela virtual (Xvfb) |
| Player real, Linux | MPRIS, player oficial, extensão | máquina Linux com Xvfb e saída de áudio nula: invisível e mudo |
| Player real, Windows e Mac | GSMTC, MediaRemote, WebView2, WKWebView | máquinas do GitHub Actions (grátis em repo público), se o spike da seção 10 confirmar; senão, macOS virtual e uma máquina Windows de testes numa sessão separada |

**O que continua sendo do dono:** julgar se a interface ficou bonita e se a sensação está certa. Para isso ele recebe capturas e vídeos gravados da tela virtual, sem abrir nada.

**Regra:** nenhum teste usa clique simulado nem toca áudio ou abre janela na máquina de quem desenvolve sem pedido explícito.

## 8. Chamadas do autor para o dono checar

1. Três plataformas no beta (aceita implicitamente, nunca perguntada).
2. Critérios numéricos do spike: ≤ 300 ms, ≤ 150 ms e "primeiro minuto" na CPU.
3. Conjunto de faixas do spike e os cuidados com o gabarito (legenda automática fora, calibração por legenda desligada na medição).
4. Licença MIT.
5. Diagnóstico só local, sem upload.
6. Tradução e romanização fora do beta. **Superado** [dono]: a romanização está na 0.1.0; a tradução vem na versão seguinte.
7. Windows sem assinatura Authenticode no início.
8. Pagar a conta da Chrome Web Store (US$ 5).
9. Casar a faixa equivalente por duração ±2 s e preferir uploads "Topic".
10. Tauri mantido.
11. Chinês (mandarim) obrigatório no critério do spike, porque estava no grupo "asiáticas" escolhido pelo dono.
12. Letra sem tempo como algoritmo próprio de tempo por linha (seção 4.3).
13. Forma e prazo do spike (seção 5.4).
14. Identidade do repo novo: nome e marca Linea, conta `gabrielaguiar96`, mesmo bundle id, `landing/` vai junto.
15. Busca do player pela InnerTube, com chave própria da API oficial como opção.
16. Player sem login no YouTube no beta; fila local.
17. Tradução: sem traduções prontas das fontes. O destino é o português, até os outros serem medidos (4.6).
18. Teste com player real de Mac e Windows nas máquinas do GitHub Actions (seção 7.4), dependente de spike.

## 9. Deixado para quem construir

- Estrutura interna dos módulos no repo novo e como quebrar os god-files.
- Tamanho exato dos pedaços e a sobreposição entre eles, guiados pelo spike.
- Formato e cadência da atualização automática do yt-dlp.
- Como interpolar o relógio de cada fonte de now-playing.
- Detalhes de empacotamento por plataforma.

## 10. Em aberto até o spike

- Modelo, ou modelos, por língua.
- Comportamento final em máquina sem GPU.
- Se o MediaRemote dá posição boa o bastante para ser a fonte do relógio no Mac.
- Se as máquinas Mac e Windows do GitHub Actions leem a mídia do sistema (MediaRemote, GSMTC) com uma placa de som virtual, para o teste em background da seção 7.4.
