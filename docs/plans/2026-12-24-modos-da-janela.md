# Modos da janela e a transição entre eles

Aprovado pelo dono na prévia [`modos-da-janela.html`](../specs/assets/modos-da-janela.html): ela vale para os modos e o movimento, não para os pixels.

## Estado: um dono para cada coisa

| O quê | Dono |
| --- | --- |
| A forma (uma coluna, duas, barra) | O tamanho da janela, com a trava da barra (`formOf`). Os botões só dão tamanho à janela. |
| Capa ou clipe em duas colunas | A escolha da pessoa (`playerView`), quando a música do Linea tem clipe (`twoColumnsOf`) |
| O player do Linea está no comando | O núcleo (`shown`), que não sabe da forma nem do que está à vista |
| Onde a página aparece | O lugar que a tela do clipe guarda para ela (`player_place`); sem lugar, ela toca fora da vista |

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

- Anúncio em uma coluna, em Música e na barra ainda toca fora da vista (fatia 3).
- `tests/e2e/player.e2e.test.ts` usa o player em quadro, que só existe à vista: portar para a página, ou sair com ele.
- O sinal de que há clipe vem da imagem do item (arte quadrada ou quadro do vídeo). O certo é o da página (`song.clip`), que a tela ainda não recebe. O par áudio/clipe (Task 7 do plano do YouTube Music) entra em `twoColumnsOf`.
- `player_mode(false)` e `leave` só servem ao controle: tirar, ou dizer isso no código.
- Wayland, que não diz quando a borda foi solta: rever o tamanho mínimo com o clipe.
- As três plataformas, a bateria inteira e a revisão externa, uma vez.
