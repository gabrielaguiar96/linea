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
sobre o clipe; a página do vídeo, em todo o resto, e sempre num anúncio. Não há segunda tentativa. No macOS e no Windows está decidido pelas medidas; no Linux falta uma, num
computador com placa de vídeo ("O que falta medir no Linux").

- `b` para quando a página do YouTube para: com ela ocupada por 1 s, os controles ficaram parados 1,0 s nos três sistemas; em `a`,
  de 15 a 51 ms (em 4K sem placa, 163 ms). Também poria em `page.js` uma segunda versão de `Playing`, `LyricLines`, `Transport`,
  `ProgressBar` e `Volume` (cerca de 2,6 mil linhas hoje), com o estado do app dentro de uma página que não é nossa.
- `a` gasta o mesmo processador que `cheio` no tamanho normal da janela, nos três sistemas.
- No Linux com aceleração e escala 2, sem placa, `a` perdeu quadros do clipe na gravação (23,7 de 30; `cheio` 27,2; `b` 29,8), e perto de
  4K o quadro do app demora de 2 a 3 vezes o de `cheio`. A máquina estava saturada, com a placa imitada pelo processador e a gravação ao
  mesmo tempo: não reprova `a`, e também não o aprova ali.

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
| | quadros do clipe | não lido | 7,6 | 4,4 | 6,0 |
| 1900 × 1060, escala 2, com aceleração | ms do app por quadro | 29,4 e 28,4 | 34,0 e 36,6 | **70,2 e 73,7** | 8,0 e 8,6 |
| | quadros do clipe | 6,5 | 4,6 | 3,2 | 5,2 |

Juntar ao vídeo só as duas faixas do Linea que têm controles, e não o meio vazio, **não ajudou**: perto de 4K, com aceleração, 50,2 e 52,1 ms
por quadro contra 49,4 e 60,3 sem isso; em escala 2, sem aceleração, 2,6 e 2,9 contra 2,8 e 2,7. E atrapalhou a troca para o anúncio (13 de
420 quadros com buraco). Ficou por medir outra ideia (`OV_PART`, no ramo `spike/controles-faixas`): `draw_apart` cria, a cada quadro, uma
superfície do tamanho da página inteira, mesmo quando só a barra de progresso mudou; ela poderia ter só o tamanho do que mudou.


- Os controles com a página do vídeo parada 1 s: 19 a 51 ms em `a` (163 em 4K com aceleração), 1005 a 1093 ms em `b`.
- Ao mudar de tamanho, em escala 2, há buracos nas quatro: de 420 quadros, 33 e 62 em `hoje`, 53 e 51 em `cheio`, 62 e 58 em `a`,
  59 e 57 em `b`. Não vem de `a`. Em escala 1, de 0 a 8.
- Nenhum quadro de cabeça para baixo em nenhuma gravação.
- **Visto só no spike, sem saber se o app tem:** em 2 de 24 partidas, uma em `hoje` e uma em `a`, só sem aceleração, a página do Linea não respondeu no
  começo e cada quadro do app levou 500 ms, até a janela mudar de tamanho. Essas duas partidas estão fora da tabela. A causa não foi
  procurada.

### Ordem, cliques, foco e anúncio, em `a`

Igual nos três sistemas, menos o teclado no Windows (abaixo), perguntado ao próprio sistema (quem está sob o ponto) e à página (que peça está ali), sem nenhum clique:

| | Música com o clipe | Anúncio | Depois do anúncio |
|---|---|---|---|
| Tira do alto | Linea, área de arrastar | Linea | Linea |
| Busca, transporte, volume | Linea | Linea | Linea |
| Meio do vídeo | Linea | página, `VIDEO` | Linea |
| "Pular anúncio" | | página, o botão | |
| Quem tem o teclado | Linea | Linea | Linea |

No Windows a busca seguiu sendo o campo ativo da página do Linea, antes, durante e depois, mas o sistema não disse que o foco era de uma
das duas webviews: **não medido** ali. Nenhuma tecla nem clique foi dado em sistema nenhum.

No Windows, a borda que o Tauri põe para redimensionar tem de voltar para cima a cada troca. A transição da capa para o clipe não teve
buraco em nenhum sistema. A troca para o anúncio teve 1 quadro com buraco (14%), só no Linux em escala 2 com aceleração:
ali o vídeo encolhia para o lugar do anúncio e o fundo do Linea ainda não estava pintado.

O anúncio medido encolhe o vídeo dentro da janela. O que está sendo construído em `feat/video-imersivo` faz a janela crescer em volta
do vídeo parado: a troca de ordem junto com essa mudança de tamanho **não foi medida**. A troca em si levou de 11 a 34 ms; a isso se soma
o tempo até o app saber do anúncio (ele lê a página a cada 250 ms, e a cada 40 perto do fim da música).

## O que cada sistema pede

- **macOS:** `addSubview:positioned:relativeTo:`; a ordem das vistas é a do desenho e a dos cliques.
- **Windows:** `SetWindowPos(HWND_TOP)` na janela da webview e, depois, na `TAURI_DRAG_RESIZE_BORDERS`.
- **Linux:** `gdk_window_raise` só muda os cliques: o GTK 3 desenha os filhos na ordem em que foram postos. O contêiner tem de desenhar na
  ordem das janelas (`draws_in_order` em `spikes/over-video/src/os.rs`). `draw_apart`, que já existe, serve sem mudança.
- Nos três: a página do Linea só fica transparente depois de estar por cima, e volta a ter fundo antes de sair de lá.
- `backdrop-filter` não alcança outra webview: sobre o clipe, vidro vira uma cor escura translúcida.

## O que falta medir no Linux

Num computador com placa, com a sessão aberta. **Abre uma janela à vista**, muda, por cerca de 2 minutos; só quem usa o computador decide
rodar. Precisa de `ffmpeg` e do que o app já pede para compilar.

```sh
cargo build --manifest-path spikes/over-video/Cargo.toml && sh spikes/over-video/make-clip.sh /tmp/clip.mp4
for size in 800x450 1900x1000; do for mode in cheio a b; do
  CI=true GDK_BACKEND=x11 OV_CLIP=/tmp/clip.mp4 OV_PARTS=cost OV_SECONDS=15 OV_SIZE=$size OV_MODE=$mode \
    OV_OUT=/tmp/over-video/$size-$mode spikes/over-video/target/debug/over-video | grep '"cost"'
done; done
```

Com a tela em escala 2, `GDK_SCALE=2` se a janela sair pequena. `run.sh` não serve para isto: ele usa um Xvfb e a placa imitada.

Limite, fixado antes: `a` fica se `gtkMsEach` couber em 16 ms em 800 × 450 e em 33 ms na maior, com `controlsFps` de 30 ou mais. Se não
couber, a página do Linea nasce sem aceleração no Linux, por regra, como a do vídeo já nasce: em escala 2 isso deu 86 a 90% de um núcleo
sem placa nenhuma, e 30,1 quadros do clipe numa gravação e 26,9 noutra (com a página do spike, mais leve que a do app).

## Suposto, não medido

- Quanto custa no Linux trazer a página do Linea da placa de vídeo a cada quadro num computador com placa. Hoje isso já acontece
  sempre que o vídeo está sobre ela.
- Que um anúncio de verdade aceite o clique como o falso.
- Um `iframe` do YouTube Music na página do Linea, uma janela só para os controles e copiar o vídeo para um `canvas` foram
  descartados sem experimento: a página não se deixa pôr em outra; duas janelas não andam juntas no Wayland; e a cópia custaria mais
  do que juntar as duas páginas.
