# Extensão do navegador: resultado do portão

Plano 7, Task 1 (`docs/plans/2026-12-14-fase1-extensao.md`). Medido em 2026-12-24 com a sonda `tests/extension/probe-ext`
e a janela `src-tauri/examples/attach_gate`. Só vale como medido o que tem número aqui; o resto diz "falta medir".

- **CI:** `extension-gate.yml`, em ubuntu-24.04, windows-2025 e macos-15, com o Chrome for Testing 159.0.8154.112, contra um
  YouTube local (`tests/extension/watch-fake.ts`). O mesmo no Chrome comum, o das pessoas, no Linux (158) e no macOS (159), e no
  Edge 159 no Windows. Os números da tabela valem para os dois navegadores de cada sistema, salvo onde ela diz outra coisa. A
  prova é a tela: o vídeo é um retângulo magenta e a faixa é verde.
- **PC Linux com IP residencial:** o mesmo, sob Xvfb com openbox, e mais o YouTube e o yt-dlp de verdade, sem conta.

## Tabela

| Passo | Linux | Windows | macOS |
|---|---|---|---|
| 1 e 2. O `fetch` do service worker chega à porta local sem pedir permissão | sim | sim | sim |
| 2. O `fetch` de uma página é recusado (só o preflight sai) | sim | sim | sim |
| 2. A página sabe se a janela dela está na frente | sim | sim ⁶ | sim |
| 3. Erro da posição do vídeo a 1× | 0 px | 0 px | 0 px ⁴ |
| 3. A 1,5× e a 2× | 1,5 px e 0 px | 1,8 px a 1,5× (Edge: 0,5 px) ⁵ | falta medir (Retina) |
| 3. Com a barra de favoritos | igual | igual | igual |
| 4. Erro da faixa posta no lugar calculado | 0 px; 1 px a 1,5× | 0 px; 2 px a 1,5× | 0 px ⁴ |
| 4. O clique atravessa a faixa | sim ¹ | sim | sim |
| 4. Em 3 s movendo a faixa, o navegador perde o foco | nunca | nunca | nunca |
| 4. Em 6 s entre a faixa e a janela comum, ida e volta, o navegador perde o foco | nunca | nunca | nunca |
| 4. Em tela cheia | a faixa fica atrás do navegador ² | a faixa fica por cima | a faixa não aparece ³ |

¹ No X11 o tao deixa a região de toque da janela com 1 × 1 px, não vazia. O teste aceita as duas.

² Sob o openbox, uma janela em tela cheia fica acima das "sempre no topo". Só no Windows a faixa apareceria: decidido em
2026-12-25 que em tela cheia não há faixa em nenhum dos três.

³ Mesmo com `CanJoinAllSpaces` e `FullScreenAuxiliary` ligados na janela. A causa provável, não isolada aqui: o Linea é um app
comum, com ícone no Dock, e a janela dele não entra no espaço de tela cheia de outro app.

⁴ Num lugar só da tela: a do CI tem 1024 × 768 e os outros cinco não cabem.

⁵ Com a escala pedida ao navegador por uma opção, não pelo sistema. Com os 150 % do Windows, ver "O app de verdade a 150 %".

⁶ O Edge toma o foco da página sozinho, 3 s depois de abrir, com a faixa parada: é o balão dele "Turn off extensions in developer
mode", que só existe com a extensão carregada de uma pasta. Visto pelo nome da janela nas quatro
rodadas do CI que o leram. Com o foco nele a faixa não entra, como com o foco em qualquer outra janela: a suíte do app espera
que ele venha e devolve a página à frente antes de pedir a faixa.

## O app de verdade a 150 % (Windows 11, 2026-12-25)

A suíte da Task 7 (`tests/e2e/extension.e2e.test.ts`, 23 testes) numa máquina virtual com Windows 11 (26100), tela de
1920 × 1080 e escala do sistema em 150 %, com o app do CI:

| | Chrome for Testing 159 | Edge |
|---|---|---|
| Testes que passam | 23 de 23 | 23 de 23 |
| Distância da faixa ao vídeo: página ampliada, reduzida, janela maximizada | 1, 0 e 0 px | 0, 1 e 0 px |
| Posição do vídeo, o maior erro (mediana) | 69 ms (0) | 64 ms (0) |
| Sai do vídeo: outra janela na frente | 441 ms | 580 ms |
| outra aba | 346 ms | 370 ms |
| a aba fechada | 382 ms | 476 ms |
| o navegador morto | 1979 ms | 1727 ms |

A 100 % (1280 × 800), com o Chrome: 0 px nos três casos.

## O app de verdade no macOS (CI, 2026-12-25)

A mesma suíte no `macos-15` (1024 × 768, a 100 %), com o Chrome for Testing 159:

| | |
|---|---|
| Distância da faixa ao vídeo: página ampliada, reduzida, janela maximizada | 0, 0 e 0 px |
| Posição do vídeo, o maior erro em duas rodadas (mediana) | 0 e 31 ms (0) |
| Sai do vídeo: outra janela na frente | 534 e 536 ms |
| outra aba | 532 e 557 ms |
| a aba fechada | 448 e 561 ms |
| o navegador morto | 1195 e 1254 ms |

A captura da faixa sem navegador (`capture-modes.sh`): 320 × 72, no lugar pedido, com a linha.

## Ao sair da tela cheia (macOS, 2026-12-25)

No `macos-15` do CI, com o Chrome for Testing 159 e uma janela de 900 × 640, contado do pedido de sair:

| | quando |
|---|---|
| a página diz que saiu | 11 a 26 ms |
| o navegador já dá à janela o lugar final | até 55 ms |
| o primeiro relatório sem a tela cheia, ainda com a moldura dela (topo 0, altura 768) | 116 a 155 ms |
| o relatório com a moldura certa | 137 a 303 ms |
| o vídeo desenhado no lugar final | entre 0,6 e 1,0 s |

O app punha a faixa no lugar final aos 190 a 250 ms, uma vez depois de a pôr 47 px acima e 22 px à esquerda, e o vídeo ainda vinha
a caminho. Por isso, ao sair da tela cheia, a faixa espera 1 s, contado do primeiro relatório sem ela (`SETTLES_MS`, em
`src-tauri/src/attached/policy.rs`), nos três sistemas. Com isso ela entra entre 1,2 e 1,5 s depois do pedido, já no lugar
certo: 0 px do vídeo.

## Onde a página começa na janela

O navegador diz o tamanho de fora e o de dentro da janela, não onde o de dentro começa. A fórmula exata é a que conta com a
borda de baixo, tão larga quanto a de um lado:

```
borda = (outerWidth − innerWidth) / 2
x = screenX + borda
y = screenY + outerHeight − innerHeight − borda
```

A da extensão antiga (sem a borda de baixo) erra 4 px a 1×, 5,5 a 1,5× e 8 a 2× no Linux, e 8 px no Windows.

## Passo 5: os nomes, no YouTube de verdade (Linux)

- **32 de 32 clipes tocaram e casaram:** o título e o artista do `mediaSession` são os que o sistema mostra. O relógio dos dois
  difere em 90 ms no máximo.
- O `videoDetails` do player tem os mesmos nomes em 31 dos 32; no outro, o título está em outra língua. Por isso quem casa é o
  `mediaSession`, cru.
- **No anúncio**, o `mediaSession` e o sistema mostram o título, o artista e a duração **do anúncio**, tocando, e o sistema se
  atrasa até 2 s. O `videoDetails` já é o do vídeo desde cerca de 130 ms depois da troca. É de onde vêm os nomes durante o
  anúncio, e a regra está no plano (Global Constraints).
- Falta medir: com a conta do dono, no Mac.

## Passo 6: a legenda curada pelo yt-dlp (Linux)

- 32 clipes; o LRCLIB ou o NetEase tinha a letra de 24. **18 têm legenda curada na língua da letra, e as 18 baixaram.** Nenhum erro
  de PO token, nenhuma tela de robô.
- Um (em coreano) só tem legendas curadas em outras línguas.
- Três dão dois arquivos (por exemplo `en` e `en-<id>`): a regra de escolha da Task 6 é necessária.
- **Mediana de 3,33 s por download** (18 clipes, 3,05 a 4,18 s), com o PC com carga de 14 a 19 em 12 núcleos. Dela, 0,87 s é o
  yt-dlp a abrir, já em memória; a primeira abertura do dia levou 4,2 s sozinha. A primeira leitura deu 4,25 s, ao mesmo tempo
  que uma compilação e outra medição na mesma máquina.

### Como são as 18 legendas (2026-12-25)

São 21 arquivos, contando os clipes com dois na mesma língua. Medido antes de escrever a segunda metade da Task 6:

- **Não são letra limpa.** 17 dos 21 têm `♪`, quase sempre em cada fala; há descrições de som entre colchetes (até 57 em 214 falas)
  e nomes de quem canta.
- **Uma fala tem muitas vezes duas linhas** (em 8 dos 21, mais da metade das falas), e a segunda não tem tempo próprio.
- **O texto casa.** Com as palavras da legenda no lugar das ouvidas, o alinhador da sincronia (`word_anchors` e `line_times`)
  casa direto de 79 % a 100 % das linhas cantadas da letra achada, nos 21 arquivos; as outras vão pelas vizinhas. Isso inclui os
  clipes com cenas a mais, onde a letra do LRCLIB está 34 e 75 s fora do vídeo.
- **O tempo não é o do canto.** Contra os tempos que a sincronia pelo áudio deu às mesmas linhas (4 clipes, 6 arquivos; o quinto
  clipe não coube no tempo da medição), o começo das linhas que abrem uma fala fica, na mediana de cada arquivo, a −530, −440,
  −204, −105, −84 e +150 ms (negativo: a legenda vem antes). Dentro de um arquivo o desvio varia menos (de 230 a 550 ms
  entre o 10º e o 90º percentil, com pelo menos 25 linhas), então boa parte dele é do arquivo: dois do mesmo clipe diferem em
  0,54 s. Um sétimo arquivo ficou de fora: o leitor da medição só achou nele uma linha abrindo uma fala. A sincronia pelo áudio terminou esses quatro em 7 a 13 s.

**A regra da Task 6 sobre os 21 arquivos.** "Abre": a linha da letra começa numa fala, a menos de 0,3 s do início dela.

| | linhas que abrem uma fala |
|---|---|
| a legenda da própria música, 20 arquivos | 44 % a 100 % (19 deles, 72 % ou mais) |
| a legenda da própria música com as linhas coladas, 1 arquivo | 31 % |
| a legenda contra a letra das outras músicas | no máximo 10 % |

Distância de cada linha até onde a voz a diz (mediana / 90º percentil do valor absoluto), nos quatro clipes ouvidos inteiros e num quinto:

| clipe | os tempos da letra | com a legenda movendo tudo | com a regra de 1 s |
|---|---|---|---|
| com 34 s de cena antes (dois arquivos) | 34,3 s / 34,8 s | 0,16 / 0,39 s e 0,40 / 0,76 s | iguais |
| com 75 s de cena antes | 75,0 s / 75,3 s | 0,16 / 0,44 s | igual |
| sem cena (dois arquivos) | 0,13 / 0,41 s | 0,13 / 0,42 s e 0,25 / 0,49 s | fica a letra |
| sem cena | 0,31 / 0,69 s | 0,56 / 0,91 s | fica a letra |
| sem cena | 0,29 / 0,51 s | 0,09 / 0,30 s | fica a letra |

Onde a letra já está perto, a legenda tanto melhora como piora: por isso ela só move o que está a mais de 1 s.

## Como repetir

```sh
CHROME="$(sh scripts/extension/chrome-for-testing.sh target/tools/chrome | tail -1)"
cargo build -p linea --example attach_gate --features attach-gate,tauri/custom-protocol
LINEA_HEADLESS_WM=1 LINEA_XVFB_SCREEN=3840x2160 sh scripts/headless/run-media-linux.sh \
  "LINEA_EXTENSION_GATE=1 LINEA_GATE_OUT=gate.jsonl CHROME=$CHROME bun test tests/extension"
```

Passo 5: `scripts/extension/measure-youtube.ts`. Passo 6: `crates/linea-sync/examples/captions_gate.rs`.
