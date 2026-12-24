# Modos da janela e a transição entre eles

Aprovado pelo dono na prévia [`modos-da-janela.html`](../specs/assets/modos-da-janela.html): ela vale para os modos e o movimento, não para os pixels.

## Estado: um dono para cada coisa

| O quê | Dono |
| --- | --- |
| A forma (uma coluna, duas, barra) | O tamanho da janela, com a trava da barra (`formOf`). Os botões só dão tamanho à janela. |
| Capa ou clipe em duas colunas | A escolha da pessoa (`playerView`), quando a música do Linea tem clipe (`twoColumnsOf`) |
| O player do Linea está no comando | O núcleo (`shown`), que não sabe da forma nem do que está à vista |
| Onde a página aparece | O lugar que a tela guarda para ela (`PagePlace`, `player_place`), do clipe ou só de anúncio; sem lugar, ela toca fora da vista |

## Botões (`press`, em `src/lib/forms.ts`)

| Botão | De uma coluna | De duas | Da barra |
| --- | --- | --- | --- |
| Uma coluna / Duas colunas / Barra | vai para ela | vai para ela | (a barra só tem expandir) |
| Expandir | | | a última forma alta |
| Música | fica | duas, com a capa | |
| Vídeo | duas, com o clipe | duas, com o clipe | |

Play, próxima, busca e fila não mudam a forma. Nenhum botão da tabela fala com o player. Sem clipe, duas colunas mostram a capa e a escolha fica guardada. Sem letra, a janela é o mini-player, menos com o clipe em duas colunas.

## Fatias

1. **Formas e escolha, com troca direta.** Teste: `the_music_plays_on_through_every_form_of_the_window` (um som só do começo ao fim, a posição sempre andando, o tamanho de cada forma).
2. **A transição**: uma árvore só, uma mola (0,8 e 0,92), com a barra junto. Antes, medir os dois caminhos da janela: o quadro nativo a cada passo, ou a união dos dois retângulos com a sobra transparente.
3. **Anúncio** em cada forma, tamanhos lembrados depois de arrastar, arraste sem mola, movimento reduzido.

## Antes do merge

- O anúncio de verdade no Mac: só foi visto com o YouTube Music falso.
- `tests/e2e/player.e2e.test.ts` usa o player em quadro, que só existe à vista: portar para a página, ou sair com ele.
- O sinal de que há clipe vem da imagem do item (arte quadrada ou quadro do vídeo). O certo é o da página (`song.clip`), que a tela ainda não recebe. O par áudio/clipe (Task 7 do plano do YouTube Music) entra em `twoColumnsOf`.
- `player_mode(false)` e `leave` só servem ao controle: tirar, ou dizer isso no código.
- Wayland, que não diz quando a borda foi solta: rever o tamanho mínimo com o clipe.
- As três plataformas, a bateria inteira e a revisão externa, uma vez.

## Fatia 2: como a transição anda

- **Uma árvore só** (`src/lib/Playing.svelte`), no lugar de `PlayingTwoCol`, `YouTubeSurface` e `DockBar`. Capa, título, artista, progresso, transporte e letra são montados uma vez e valem para as quatro telas (coluna, Música, Vídeo, barra). "Sem letra" e "Nada tocando" continuam telas à parte.
- **Uma tabela de lugares** (`src/lib/places.ts`, pura): forma × tamanho → um número por medida de cada peça (x, y, largura, corpo, opacidade). As contas são as de hoje (`columnLayout`, `wideLayout`, `playerLayout`, `dock.ts`): parada, cada forma fica onde está.
- **Uma mola só** (`src/lib/morph.ts`, pura; 0,8 e 0,92), com solução fechada para todos os números. Interrompida, parte de onde cada número está, com a velocidade que tem.
- **Letra:** montada já no corpo e na largura da forma de chegada, e levada por `transform` da posição antiga à nova. A largura em `em` é a mesma nas duas formas (a da coluna, até 13,2 em), então não requebra. O que anda é a linha cantada: o lugar dela na tela é que é interpolado. Na barra, a lista some sobre a linha da barra, que está no mesmo lugar e no mesmo corpo.
- **Capa:** na coluna ela é o fundo, quase nítido, na janela toda; a mesma imagem encolhe até o quadrado e o desfoque e o véu somem no caminho. Para o clipe, o quadrado abre até 16:9 e a imagem passa à do vídeo. A página só entra com o lugar parado.
- **Janela: a união dos dois tamanhos, uma vez, com a sobra transparente, e o quadro certo no fim.** Medido no app (Linux, 600×600 a 960×480, duas voltas de cada):
  - quadro nativo a cada passo: em 25 de 45 passos a janela estava em outro tamanho que o conteúdo, por até 86 px (borda cortada ou vazia), e cada passo refaz o layout da página (55 ms por quadro no pior trecho);
  - união: a janela muda uma vez, em 44 ms, e uma vez no fim; no meio só o conteúdo anda, sempre do tamanho dele.

  Falta medir no Mac, com o Linea do dono fechado. Perto da borda da tela, a janela anda (só a posição) junto com a mesma mola.

## Fatia 3: anúncio, tamanhos, arraste

- **Anúncio.** Cada tela guarda um lugar para a página e diz se é o do clipe (`clip`). Onde não é, a página só desenha anúncio (`only(…, clip)`, classe `linea-cover`), para o clipe não piscar sobre a capa no instante em que o anúncio acaba. A tela troca a letra ou a capa pelo lugar do anúncio quando a página entra e sai, não quando o estado chega (até 250 ms depois).
- **Tamanhos.** O tamanho de uma forma é guardado quando a pessoa solta a borda: assim o Linea abre no tamanho em que ficou. Só o arraste conta (`looked`), nunca maximizar nem encaixar a janela. O tamanho a que se volta do mini-player e do Início fica só na memória.
- **Arraste e movimento reduzido.** Passar do limite de largura arrastando troca a forma sem mola; com movimento reduzido, os botões também.
