# Spike: os controles do Linea sobre o clipe

Pergunta: com o clipe de borda a borda, como ter legenda, título, progresso, transporte, fila, busca e volume sobre ele,
clicáveis e sempre visíveis, nos três sistemas, e nada sobre o vídeo durante um anúncio?

Código: `spikes/over-video/` (programa à parte, com o `native.rs` do app). Vídeo local de 1080p a 30 quadros/s, mudo, em que
cada quadro diz o seu número. Nada do YouTube foi aberto. Cada disposição roda duas vezes na mesma máquina.

| Nome | O que é |
|---|---|
| `hoje` | o vídeo por cima, no lugar dele, 16:9; nada sobre ele |
| `cheio` | o vídeo por cima, na janela inteira; os controles ficam escondidos. É o custo de só crescer o vídeo |
| `a` | a página do Linea, transparente, por cima do vídeo; num anúncio, o vídeo vai para cima |
| `b` | o vídeo por cima, com os controles desenhados na página dele |

## Decisão

**`a`, nos três sistemas, com uma regra só: fica por cima quem recebe os cliques naquele lugar.** O Linea, quando há controles
sobre o clipe; a página do vídeo, em todo o resto, e sempre num anúncio. Não há segunda tentativa nem regra por sistema.

- `b` para quando a página do YouTube para: com ela ocupada por 1 s, os controles ficaram parados 1,0 s nos três sistemas; em `a`,
  de 15 a 51 ms (em 4K sem placa, 163 ms). Também poria em `page.js` uma segunda versão de `Playing`, `LyricLines`, `Transport`,
  `ProgressBar` e `Volume` (cerca de 2,6 mil linhas hoje), com o estado do app dentro de uma página que não é nossa.
- `a` custa o mesmo que `cheio` no tamanho normal da janela. A exceção é o Linux com a janela perto de 4K (abaixo).

## Medido

Processador em % de um núcleo, somando o app e as páginas; as duas rodadas. "Quadros do clipe" são os diferentes que
chegaram à tela por segundo, contados na gravação, de 30. "Buracos" são quadros gravados em que a área de trabalho aparece
dentro da janela.

### macOS (Apple M5, janela de 600 × 741 em escala 2)

| | `hoje` | `cheio` | `a` | `b` |
|---|---|---|---|---|
| Processador | 14 a 21 | 12 a 21 | 18 e 21 | 25 a 30 |
| Quadros do clipe | 30,4 | 30,3 | 30,3 | 30,1 |
| Buracos ao mudar de tamanho | 0 a 1 (0,9% da janela) | 2 (1,8%) | 0 a 6 (1,5%) de ~400 | 0 |
| Controles com a página do vídeo parada 1 s | | | 19 ms | 1017 ms |

A diferença entre rodadas iguais chega a 4 pontos. A janela ficou sob o papel de parede: o que o compositor do sistema gasta com
ela à vista não foi medido.

### Windows (servidor sem placa de vídeo, 600 × 741 em escala 1)

| | `hoje` | `cheio` | `a` | `b` |
|---|---|---|---|---|
| Processador | 36 e 34 | 36 e 38 | 35 e 39 | 41 e 46 |
| Quadros apresentados, segundo o WebView2 | 30, nenhum perdido | 30, nenhum perdido | 30, nenhum perdido | 30, nenhum perdido |
| Quadros do clipe (a gravação perdeu alguns em todas) | 25,5 | 25,7 | 24,7 | 23,8 |
| Buracos ao mudar de tamanho | 0 de 420 | 0 de 421 | 2 de 419 (1,0%) | 0 de 420 |
| Controles com a página do vídeo parada 1 s | | | 16 ms | 985 ms |

### Linux (WebKitGTK 2.52.6, Xvfb e picom, 4 processadores, sem placa de vídeo)

"Sem aceleração" é como os testes do app rodam. "Com aceleração" é o que o WebKitGTK faz por si, aqui com a placa imitada pelo
processador: serve para comparar as disposições entre si, e não para dizer quanto gasta um computador com placa.

| Janela | | `hoje` | `cheio` | `a` | `b` |
|---|---|---|---|---|---|
| 600 × 741, escala 1, sem aceleração | processador | 41 e 41 | 49 e 48 | 51 | 72 e 71 |
| 600 × 741, escala 2, sem aceleração | processador | 62 e 61 | 85 e 83 | 89 e 86 | 122 e 121 |
| | ms do app por quadro | 0,9 | 1,3 | 1,3 | 1,0 |
| | quadros do clipe | 30,1 | 30,1 | 30,1 | 30,1 |
| 600 × 741, escala 1, com aceleração | processador | 123 e 122 | 128 e 128 | 132 e 132 | 65 e 67 |
| | quadros do clipe | 30,1 | não lido | 30,3 | 30,1 |
| 600 × 741, escala 2, com aceleração | processador | 201 e 208 | 257 e 239 | 239 e 239 | 106 e 110 |
| | ms do app por quadro | 3,0 e 3,3 | 4,1 e 4,5 | 4,9 e 5,1 | 1,2 e 1,4 |
| | quadros do clipe | 29,6 | 27,2 | 23,7 | 29,8 |
| 1900 × 1060, escala 2, sem aceleração | ms do app por quadro | 11,3 | 12,7 e 12,3 | **34,9 e 34,1** | 14,2 e 13,2 |
| | quadros do app por segundo | 53 | 53 | **22 e 23** | 11 |
| 1900 × 1060, escala 2, com aceleração | ms do app por quadro | 29,4 e 28,4 | 34,0 e 36,6 | **70,2 e 73,7** | 8,0 e 8,6 |

FAIXAS

- Os controles com a página do vídeo parada 1 s: 19 a 51 ms em `a` (163 em 4K com aceleração), 1005 a 1093 ms em `b`.
- Ao mudar de tamanho, em escala 2, há buracos nas quatro: de 420 quadros, 33 e 62 em `hoje`, 53 e 51 em `cheio`, 62 e 58 em `a`,
  59 e 57 em `b`. Não vem de `a`. Em escala 1, de 0 a 8.
- Nenhum quadro de cabeça para baixo em nenhuma gravação.
- **Defeito que já existe:** em 2 de 24 partidas, uma em `hoje` e uma em `a`, só sem aceleração, a página do Linea não respondeu no
  começo e cada quadro do app levou 500 ms, até a janela mudar de tamanho. Essas duas partidas estão fora da tabela. A causa não foi
  procurada.

### Ordem, cliques, foco e anúncio, em `a`

Igual nos três sistemas, perguntado ao próprio sistema (quem está sob o ponto) e à página (que peça está ali), sem nenhum clique:

| | Música com o clipe | Anúncio | Depois do anúncio |
|---|---|---|---|
| Tira do alto | Linea, área de arrastar | Linea | Linea |
| Busca, transporte, volume | Linea | Linea | Linea |
| Meio do vídeo | Linea | página, `VIDEO` | Linea |
| "Pular anúncio" | | página, o botão | |
| Quem tem o teclado | Linea | Linea | Linea |

No Windows, a borda que o Tauri põe para redimensionar tem de voltar para cima a cada troca. A transição da capa para o clipe não teve
buraco em nenhum sistema. A troca para o anúncio teve 1 quadro com buraco (14%), só no Linux em escala 2 com aceleração:
ali o vídeo encolhia para o lugar do anúncio e o fundo do Linea ainda não estava pintado.

## O que cada sistema pede

- **macOS:** `addSubview:positioned:relativeTo:`; a ordem das vistas é a do desenho e a dos cliques.
- **Windows:** `SetWindowPos(HWND_TOP)` na janela da webview e, depois, na `TAURI_DRAG_RESIZE_BORDERS`.
- **Linux:** `gdk_window_raise` só muda os cliques: o GTK 3 desenha os filhos na ordem em que foram postos. O contêiner tem de desenhar na
  ordem das janelas (`draws_in_order` em `spikes/over-video/src/os.rs`). `draw_apart`, que já existe, serve sem mudança.
- Nos três: a página do Linea só fica transparente depois de estar por cima, e volta a ter fundo antes de sair de lá.
- `backdrop-filter` não alcança outra webview: sobre o clipe, vidro vira uma cor escura translúcida.

## Suposto, não medido

- Quanto custa no Linux trazer a página do Linea da placa de vídeo a cada quadro num computador com placa. Hoje isso já acontece
  sempre que o vídeo está sobre ela.
- Que um anúncio de verdade aceite o clique como o falso.
- Um `iframe` do YouTube Music na página do Linea, uma janela só para os controles e copiar o vídeo para um `canvas` foram
  descartados sem experimento: a página não se deixa pôr em outra; duas janelas não andam juntas no Wayland; e a cópia custaria mais
  do que juntar as duas páginas.
