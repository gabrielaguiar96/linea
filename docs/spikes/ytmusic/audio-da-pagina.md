# O áudio que a página do YouTube Music já recebeu serve para a sincronia?

**Sim, com limites, e foi adotado.** Decisão do dono (2026-12-24): em toda música que toca no Linea, a página e o yt-dlp
começam juntos, e cada parte vale de quem chegar primeiro. Os outros players seguem só com o yt-dlp.

No Linux e no macOS, medido com o YouTube Music real: a página entrega ao próprio `<video>` o mesmo
áudio que o yt-dlp baixa, o `linea-sync` o decodifica, e o deslocamento entre os dois é de 0 ms do começo ao fim (comparado no Linux). Copiar não custa nada que se meça e a música não engasga. Os limites:

1. **O áudio chega aos poucos**, a uns 2× a velocidade da música. O ganho é não depender de um segundo download que o
   YouTube recusa, **não a velocidade**: a primeira correção de uma letra com tempo sai entre 1 e 15 s de música, conforme
   ela precise de 1 a 3 pedaços (pelo yt-dlp, 4 a 5 s), e uma letra **sem** tempo, que exige metade das linhas, só em 30 a 45 s.
2. **O decodificador de hoje não serve como está**: lê o arquivo na ordem e ignora o tempo dos pacotes. Com um pulo no meio,
   ele põe o áudio no lugar errado sem dar erro.
3. **O Windows com o YouTube real não foi medido.** O mecanismo passou nele, no CI e sem YouTube, mas ali a página *pode*
   usar `MediaSource` num Worker, e então não haveria o que copiar. No Mac também poderia, e não usa. Ver "Nos três sistemas".

Medido em 2026-12-24. Linux: WebKitGTK 2.52 sob Xvfb, som em `fakesink`, perfil novo, sem conta: 6 carregamentos (5 músicas)
em 3 sessões, com 10 anúncios, todos tocados até o fim, e 2 downloads do yt-dlp para comparar. Um 7º carregamento foi interrompido aos 10 s: esconder a janela para o player do Linea, de
propósito, e não servia para medir a janela minimizada. O código é de sonda, não de produto:
`scripts/spikes/page-audio/`, `crates/linea-sync/examples/page_audio.rs` e um gancho no `ytmusic/mod.rs` (só no build de
controle, `LINEA_SPIKE_PAGE_SCRIPT`). Todo o áudio, o da página e o do yt-dlp, ficou só na memória.

## Medidas

| Pergunta | Resultado |
|---|---|
| Dá para ler? | Sim. `MediaSource` na própria página, `addSourceBuffer('audio/webm; codecs="opus"')`, itag 251. O segmento de início (EBML e `Tracks`) vem no primeiro `appendBuffer` de cada fonte, 19 de 19 |
| `MediaSource` em Worker | Não: o WebKitGTK diz `canConstructInDedicatedWorker` falso |
| Cifrado (EME) | Não: nenhum evento `encrypted`, nenhum `mediaKeys`, nenhum `ContentEncryption` no início |
| Decodifica? | Sim, com o `audio::decode` do `linea-sync`, sem mudança, para a música tocada do começo ao fim |
| Mesmo sinal do yt-dlp | Música inteira de 217,55 s: mesma duração, 9 pontos de 4 a 211 s, **0 ms** e semelhança 1,0000 em todos. Clipe de 314 s, onde os dois têm áudio: 0 ms desde o início e 1 ms nas fontes que começam no meio |
| Tamanho | 3.508.823 bytes pela página, 3.509.194 pelo yt-dlp (a mesma música, inteira) |
| Tempo do segmento × `currentTime` | Igual. O tempo do Cluster é o da música, inclusive depois de pular; `timestampOffset` sempre 0 |
| Cópia | 171 cópias numa sessão, 5 ms ao todo, 1 ms a pior (o relógio da página só conta de 1 em 1 ms) |
| Erros provocados | Nenhum: 0 `appendBuffer` recusados, 0 falhas da sonda |

### Quando chega

Quanto a página já tem à frente do ponto que toca:

| Segundos de música | 1 | 5 | 10 | 30 | 60 | Faixa inteira |
|---|---|---|---|---|---|---|
| Só áudio, 218 s | 19 | 15 | 30 | 40 | 70 | aos 101 s |
| Só áudio, 152 s | 19 | 15 | 20 | 40 | 70 | aos 70 s |
| Só áudio, 188 s | 19 | 15 | 20 | – | – | – |
| Só áudio, 466 s | 19 | 15 | 30 | – | – | – |
| Clipe, 314 s | 19 | 25 | 30 | – | – | – |

- O primeiro pedaço tem 20 s de áudio e chega **0,06 s** (mediana; de 0,04 a 0,8 s) depois de a fonte da música nascer, antes de o som
  começar (0,2 a 0,9 s). Depois vêm 10 s de áudio a cada 5 s. Nos pontos medidos a folga não ficou abaixo de 15 s.
- Metade da música na mão: aos 44 s (218 s de duração) e aos 30 s (152 s).
- O áudio da música só começa a chegar **quando o anúncio acaba**. O yt-dlp, durante o anúncio, já trabalha.

### Primeira correção

Os tempos da correção são **estimativa**, montada destas medidas: a sessão não foi ligada ao áudio da página. A regra de
confiança corrige com 1 a 3 pedaços de 15 s (`docs/spikes/sync-gate/RESULTS.md`), e uma introdução sem voz pede mais. A transcrição vem de `docs/spikes/sync-gate/results/embed.md` (Linux, Vulkan, release: 0,57 a
0,91 s o primeiro pedaço, já com o servidor pronto); o sinal é idêntico, então ela não muda.

| | Pela página | Pelo yt-dlp |
|---|---|---|
| Áudio do primeiro pedaço (15 s) | 0,05 a 0,1 s, mais até 0,25 s da leitura seguinte | 2,7 e 3,8 s medidos hoje (a faixa inteira) |
| Decodificar | cerca de 0,03 s (15 s de áudio) | 0,44 s (a faixa inteira) |
| Correção com 1 pedaço (áudio até 15 s) | **cerca de 1 s** depois de a fonte nascer | cerca de 4 s |
| Com 2 pedaços (até 28 s) | cerca de 5 s (3 s no clipe) | cerca de 4,2 s |
| Com 3 pedaços (até 41 s) | 10 a 15 s | cerca de 4,4 s; medidos antes, com a faixa daquele teste, 4,0 a 4,9 s |
| Com anúncio antes | igual, contado do começo da música | **em geral pronta antes de a música começar** |
| Letra sem tempo (metade das linhas) | **30 a 45 s** de música | 5 a 8 s |

A linha do anúncio vem do código, não de medida: a sessão começa com a faixa e a duração conhecidas
(`start_pending_sync`, em `playback/hub.rs`), sem esperar o anúncio acabar.

Nada disso existe sem a sessão trabalhar por partes. Hoje ela baixa e decodifica a faixa inteira antes do primeiro pedaço
(`Session::audio`).

### Casos que quebram

| Caso | O que acontece | O que fazer |
|---|---|---|
| Pular para o meio | Na mesma fonte, entra um trecho novo (`110–150 s`), com buraco antes. Medido em duas músicas | Pôr cada pacote pelo tempo dele. O decodificador de hoje junta os trechos: 90 s de áudio sem o buraco de 60 s, sem erro |
| Voltar | Se o trecho ainda está carregado, nada chega de novo. Se não, a página pode criar **outra fonte** e repetir trechos | Pelo tempo, a repetição cai no mesmo lugar |
| Trocar a qualidade do vídeo | A página joga fora a fonte e cria **outra**, a partir de 5 a 9 s antes do ponto atual (2 de 2). O áudio continuou no itag 251 | Uma música tem várias fontes: juntar pela música, não pela fonte |
| Trocar a qualidade do **áudio** | Não aconteceu no real. No ensaio local (outro início, outra taxa, na mesma fonte), pelo tempo funciona; o decodificador de hoje para no segundo início | O mesmo |
| Trocar de música | Sempre fonte nova (3 de 3: no meio, no fim e pela fila do Linea). Nunca duas músicas numa fonte | A fonte separa as músicas |
| Anúncio antes e depois | Sempre em fonte própria (10 de 10), com o próprio áudio | A fonte separa o anúncio |
| Anúncio no meio | Não apareceu. A mesma regra deve valer, sem prova | Medir quando aparecer |
| Próxima faixa carregada antes | Não apareceu: a fila é do Linea, e a página não sabe qual é a próxima. Com conta, a página tem fila própria: falta medir | Uma fonte que nunca foi da música pedida é descartada |

**De quem é a fonte decide-se uma vez, quando o `SourceBuffer` nasce**, pelo `video_id` e pela classe `ad-showing`: certo
em 19 de 19. A prova não é só o player: a duração de cada fonte bate (anúncios de 6 a 30 s, músicas com a duração delas), e o
som de duas músicas bate com o do yt-dlp. Perguntar depois "o que está ligado agora" **erra**: por um instante o player já diz a música seguinte, ou
o anúncio, com a fonte antiga ainda ligada (visto em 5 trocas de 3 sessões).

### Passagem para o Rust

O caminho que já existe basta: o Rust **pede** (`Engine::ask`, `eval_with_callback`) e a página devolve um texto em base64 e
solta o que entregou. Nenhum comando do app responde à página.

| Bloco | Cada pedido | 4 MB ao todo | Página sem responder, no pior |
|---|---|---|---|
| 64 KB | 6 ms | 0,58 s | 14 ms |
| 256 KB | 25 a 29 ms | 0,53 a 0,59 s | 15 ms |
| 1 MB | 106 ms | 0,41 s | 18 ms |
| 4 MB | 533 ms | 0,53 s | 29 ms |

Num app de desenvolvimento e passando ainda pelo servidor de controle, então são tetos. **256 KB por leitura** cabe na leitura de
250 ms que já existe e dá 1 MB/s; a música chega a uns 35 KB/s.

- **Por música** (218 s): 3,5 MB copiados, cerca de 0,35 s de CPU do app para puxar tudo, 0,35 s para decodificar pelo tempo.
- **Memória:** a página segurou no máximo 0,57 MB; o app guarda o PCM, 14 MB, como hoje. A página ficou em 440 a 490 MB
  do começo ao fim, sem crescer (sem a sonda, o portão mediu 498 MB tocando).
- **Engasgo:** nenhum. O evento `waiting` só apareceu ao abrir uma fonte e ao pular. Não houve corrida igual sem a sonda para comparar.

## Desenho mínimo recomendado

Substituído pela decisão do dono no alto desta página: os dois fornecedores em paralelo, e não um por player. O que segue é a
recomendação original.

**A regra, pela fonte que toca:** se quem toca é a página do YouTube Music do Linea, o áudio da sincronia é o da página. Se é
outro player do sistema, é o yt-dlp, como hoje. Se o áudio da página não vier, a sessão termina em `unavailable` com um motivo
próprio: **nunca** passa para o yt-dlp.

| Quem | Dono de quê |
|---|---|
| Script da página (`ytmusic/audio.js`, ao lado do `page.js`) | Copiar os `appendBuffer` de áudio; carimbar cada fonte com `video_id` e "é anúncio" ao nascer; jogar fora anúncio e fonte de outra música; guardar até um teto e soltar o que foi entregue |
| `ytmusic/driver.rs` | Quando puxar: só com uma sessão de sincronia querendo, um bloco por leitura. É o único que fala com a página |
| `linea-sync/audio` | Um decodificador que recebe aos poucos: pacotes pelo tempo do Cluster, com início repetido, buraco e repetição. WebM/Opus está provado na sonda; MP4/AAC por tempo (`tfdt`) falta fazer. Nunca entra em pânico com bytes ruins, porque vêm de uma página |
| `linea-sync/session` | O pedaço seguinte só sai do que já chegou; sem nada novo, espera. Termina quando a música acaba, mesmo sem a faixa inteira, e guarda as palavras do que ouviu |
| `app_state.rs` | A regra acima, num lugar só |

O yt-dlp continua sendo o único caminho para Spotify, Apple Music, navegador e os demais.

**Custo de só usar a página** (não vale mais, com os dois em paralelo): a letra sem tempo passa a sincronizar em 30 a 45 s de música, em vez de 5 a 8 s, e uma letra com tempo
que precise de 3 pedaços, em 10 a 15 s. Não há como encurtar
isso sem um segundo download.

## Riscos

- **O YouTube muda quando quiser.** Se o player criar o `MediaSource` num Worker (possível no macOS e no Windows), não há o
  que copiar: a página diz (`srcObject`), e a sessão termina em `unavailable`.
- **Formato:** no Safari a página pode escolher AAC em MP4 no lugar de Opus.
- **EME:** hoje não há. Se aparecer, é o fim deste caminho para aquela música, e a sessão termina.
- **Envolver funções da página** (`appendBuffer`) é visível para ela. Nada foi recusado em 6 músicas, o que não prova o futuro.
- **Termos do YouTube:** o áudio é o que o player já recebeu, fica na memória e não toca de novo, mas o uso é do Linea, não do
  player. É uma decisão do dono, não uma medida.

## Nos três sistemas

**Medido no CI, sem YouTube** (macOS 15, com o Safari 27.2 instalado, versão do WebKit não lida; Windows com WebView2 158): o mesmo ensaio do Linux,
`MediaSource` de verdade com áudio inventado. Prova o mecanismo (copiar, puxar, decodificar), não o que o YouTube faz lá.

| | Linux | macOS | Windows |
|---|---|---|---|
| YouTube Music real | **sim, medido** | **sim, medido** | falta |
| Gancho no lugar antes do primeiro `addSourceBuffer` | sim | sim | sim |
| WebM/Opus: 0 ms e semelhança 1,0000 | sim | sim | sim |
| MP4/AAC, só contíguo desde o início, pelo decodificador de hoje | sim, 21 ms atrasado (o começo que o AAC acrescenta) | igual | igual |
| Pulo, repetição, início repetido, fonte adiantada, erro da página que volta igual | sim | sim | sim |
| `ManagedMediaSource` | existe; copiado igual | existe; copiado igual | não existe |
| `MediaSource` em Worker | não existe | **existe**: nada é copiado, e a sonda percebe (`srcObject` é `MediaSourceHandle`) | **existe**: igual ao macOS |
| Puxar 4 MB em blocos de 256 KB | 0,53 a 0,59 s, 25 a 29 ms cada | 0,46 s, 27 ms cada | 0,69 s, 44 ms cada |
| Página sem responder, no pior | 15 ms | 14 ms | 12 ms |

**Certo pela documentação:**

- **WebView2:** o script de início roda antes dos da página, em todo documento de topo e quadro filho
  ([ICoreWebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2)); de Worker, nada é dito. O
  Chromium permite `MediaSource` em Worker desde a versão 108 ([chromestatus](https://chromestatus.com/feature/5177263249162240)).
- **Safari:** no `ManagedMediaSource` o sistema pode descartar o que já carregou, a qualquer momento
  ([especificação](https://w3c.github.io/media-source/)). Isso não apaga a nossa cópia, mas pode trazer trechos repetidos.
  O WebKit pede mais dados com menos de 10 s à frente e manda parar com 30 s
  ([preferências do WebKit](https://github.com/WebKit/WebKit/blob/main/Source/WTF/Scripts/Preferences/UnifiedWebPreferences.yaml)).
  A página usa essa fonte, mas a folga medida passou disso: 80 s à frente com 60 s de música.

### O Mac, com o YouTube real

Medido no Mac do dono em 2026-12-24, pela receita abaixo: `ManagedMediaSource` na própria página, **sem Worker**, WebM/Opus (itag
251), sem EME, sem anúncio nas duas músicas.

| | Medido |
|---|---|
| Primeiro áudio, depois de a fonte nascer | 189 a 666 ms |
| 15 s de áudio na mão | menos de 0,75 s |
| À frente do ponto que toca, com 1 / 5 / 10 / 30 / 60 s de música | 19 a 27 / 15 a 25 / 20 a 38 / 50 / 80 s |
| Janela minimizada (`document.hidden` verdadeiro) | continuou carregando até o fim da medida |
| Puxar 256 KB | 21 ms (mediana), 59 ms o pior |
| Guardado na página, no máximo | 0,58 MB |
| Cópias | 147, nenhuma levou 1 ms; nenhum `appendBuffer` recusado |

Não foi comparado com o yt-dlp ali, que a rede do Mac estava recusada; o tempo dos pacotes é o da música, como no Linux.

**A falha que a sonda contou** (`InvalidStateError`, uma vez) era da sonda, e a página não a viu. A página fechou uma fonte com um
`appendBuffer` em curso (40 ms depois dele). O navegador tira o `SourceBuffer` da fonte e ainda dispara o `updateend`, e nele a sonda lia
`buffered`, que num buffer retirado lança esse erro. O ensaio 8 repete o caso: 1 falha antes do conserto, 0 depois. **No produto, o
gancho copia os bytes e lê `timestampOffset`, e nada mais: nunca lê `buffered`.**

**Falta medir no Windows**, com o YouTube real: se a página usa Worker; o formato; a folga à frente; e o ritmo com a janela
minimizada, que também não foi medido no Linux (o Xvfb da sonda não tem gerenciador de janelas). A receita cobre isso tudo. **Não cobre** a fila da própria página, que só existe com a conta: se ela cria a fonte da
próxima música antes da hora só se vê usando o app com a conta.

**A receita** (abre a janela do Linea e **toca som**; no Mac do dono, só quando ele quiser; 2 carregamentos, 3 a 6 minutos):

```sh
gh run download 51514909425 -n page-audio-macOS -D <pasta>      # ou page-audio-Windows
LINEA_ALLOW_WINDOWS=1 bun scripts/spikes/page-audio/real-here.ts <pasta> <saida.json>
```

O pacote fica 30 dias no GitHub; depois, qualquer push em `scripts/spikes/page-audio/` neste branch o refaz. Ler na saída: `"type"` em `source` (`MediaSource` ou `ManagedMediaSource`), `mime` em `buffer`, `ahead` por segundo, `encrypted`, e, se não
houver nenhum `buffer`, `"on":"object:MediaSourceHandle"` (Worker): aí a ideia morre naquele sistema.

## Repetir no Linux

```sh
bun run build && cargo build -p linea --features control,tauri/custom-protocol
cargo build --release -p linea-sync --example page_audio
sh scripts/spikes/page-audio/rehearse.sh <pasta>                       # sem YouTube, 8 casos
sh scripts/spikes/page-audio/real.sh 19320 <pasta> a 900 choose:<id>:<segundos> until:60 ref:<id>   # YouTube real
bun scripts/spikes/page-audio/report.ts <pasta>/a.json
```

O passo `ref` precisa de `LINEA_SPIKE_YTDLP`. O perfil do navegador fica em `<pasta>/profile-<porta>`: apagar no fim.
