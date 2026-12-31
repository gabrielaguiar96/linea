# Spike: os controles do Linea sobre o clipe

Pergunta: com o clipe de borda a borda, como ter legenda, título, progresso, transporte, fila, busca e volume sobre ele,
clicáveis e sempre visíveis, nos três sistemas, e nada sobre o vídeo durante um anúncio?

Código: `spikes/over-video/`, no ramo `spike/controles-sobre-o-video` (programa à parte, com o `native.rs` do app). Vídeo local de 1080p a 30 quadros/s, mudo, em que
cada quadro diz o seu número. Nada do YouTube foi aberto. Cada disposição roda duas vezes na mesma máquina.

| Nome | O que é |
|---|---|
| `hoje` | o vídeo por cima, no lugar dele, 16:9; nada sobre ele |
| `cheio` | o vídeo por cima, na janela inteira; os controles ficam escondidos. É o custo de só crescer o vídeo |
| `a` | a página do Linea, transparente, por cima do vídeo; num anúncio, o vídeo vai para cima |
| `b` | o vídeo por cima, com os controles desenhados na página dele |

## Decisão

**`a`, nos três sistemas, com uma regra só: fica por cima quem recebe os cliques naquele lugar.** O Linea, quando há controles
sobre o clipe; a página do vídeo, em todo o resto, e sempre num anúncio. Não há segunda tentativa. Está decidido pelas medidas nos três, no Linux também num computador com placa de vídeo
("Linux com placa de vídeo"): a página do Linea segue com aceleração.

- `b` para quando a página do YouTube para: com ela ocupada por 1 s, os controles ficaram parados 1,0 s nos três sistemas; em `a`,
  de 15 a 51 ms (em 4K sem placa, 163 ms). Também poria em `page.js` uma segunda versão de `Playing`, `LyricLines`, `Transport`,
  `ProgressBar` e `Volume` (cerca de 2,6 mil linhas hoje), com o estado do app dentro de uma página que não é nossa.
- `a` gasta o mesmo processador que `cheio` no tamanho normal da janela, nos três sistemas.
- No Linux com aceleração e escala 2, sem placa, `a` perdeu quadros do clipe na gravação (23,7 de 30; `cheio` 27,2; `b` 29,8), e perto de
  4K o quadro do app demora de 2 a 3 vezes o de `cheio`. A máquina estava saturada, com a placa imitada pelo processador e a gravação ao
  mesmo tempo: não reprova `a`, e também não o aprova ali. Com placa de verdade, `a` foi aprovado, com folga.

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
- Nos três: a página do Linea só fica transparente onde o clipe está, e volta a ter fundo antes de sair de cima dele. No fim de um anúncio
  ela fica transparente primeiro, ainda por baixo do vídeo, e só depois vai para cima. Na ordem contrária o fundo dela cobria o vídeo por
  um quadro ou mais: em 31 de 140 saídas no Windows e 60 de 120 no Linux; assim, em nenhuma de 180 e de 160 (30/12/2026).
- **Linux:** o lugar e o tamanho da janela vão num pedido só (`gdk_window_move_resize`), com o que já está desenhado preso à tela
  (`StaticGravity`). O GTK faz deles dois pedidos, e o vídeo aparecia 48 px fora do lugar por um quadro, no começo e no fim do anúncio.
  Medido no Xvfb, em X11 (30/12/2026), quantas vezes:

  | | Fim, dois pedidos | Fim, um só | Começo, dois pedidos | Começo, um só |
  |---|---|---|---|---|
  | Sem gerenciador (`picom`) | 86 de 120 | 0 de 160 | 44 de 60 | 0 de 60 |
  | mutter 46 (GNOME) | 3 de 10 (1) | 0 de 20 | 4 de 10 (1) | 0 de 20 |
  | KWin 5.27 | 7 de 10 (1) | 12 de 20 | 4 de 10 (1) | 15 de 20 |
  | xfwm4 4.18 | 9 de 20 | 14 de 20 | 7 de 20 | 8 de 20 |
  | openbox | 48 de 60 | 25 de 60 | 36 de 40 | 22 de 40 |

  (1) Só com a letra sobre o clipe. Com a letra embaixo, os dois pedidos deixavam a janela 24 px fora do lugar em todas as 20 idas de
  cada um; com um só, em nenhuma.

  Nos três últimos o que sobra é do gerenciador: ele põe a janela dentro de outra, dele, e atende o pedido único em dois passos, move
  a dele e depois muda o tamanho da nossa (`frame.c` do openbox, `X11Window::updateServerGeometry` do KWin, `client.c` do xfwm4). Um passo que só move leva o
  desenho junto, e nenhum atributo da janela muda isso. O mutter não faz isso com janela sem moldura, mas em 5 das 20 saídas mostrou por
  um quadro a janela esticada na altura antiga.
- **O que está embaixo do clipe, no começo e no fim do anúncio:** a janela sobe até 48 px de uma vez, e desce no fim, mas ela e o desenho
  da página do Linea chegam à tela em quadros diferentes. Com a letra embaixo, o texto aparecia fora do lugar por esse tanto, e no começo
  a área de trabalho aparecia no pé (30 e 31/12/2026). Cada sistema tem a sua causa e a sua saída (`foot.rs`):
  - Linux: o desenho antigo, preso ao canto de cima da janela, aparece na janela nova, de 1 a 6 quadros. O app desenha a página, e
    desenha o antigo onde ele estava até o pé dela vir pintado (`native::lowers`).
  - Windows: o mesmo, mas quem desenha é o navegador. A parte da tela sob o clipe fica parada numa janela própria, que não recebe clique.
  - macOS: o avesso. O desenho novo aparece na janela antiga, por 1 a 3 quadros. Uma imagem dessa parte, que o próprio WebKit dá em 50 a
    90 ms, fica por cima numa camada da página, e só se vê o que a janela ocupa antes e depois: sem esse recorte, no fim, uma faixa do
    fundo aparecia acima do clipe, e os cantos do pé ficavam retos. Congelar a tela (`CGSDisableUpdate`) também resolvia, mas é privado.

  A página avisa que pintou antes de o desenho estar na tela. No Windows, sem esperar mais 2 quadros, o vídeo sumia por um no fim do
  anúncio (3 de 120), ou a área de trabalho aparecia no lugar do clipe ao trocar de música (19 de 240). No macOS isso foi visto uma vez em
  400 começos, e o app espera 50 ms: raro assim, não há medida de que a espera o resolve, só de que não voltou.

  Idas com defeito, letra embaixo, antes e depois. "Espaço" é o que há acima da janela; com menos de 48 px, o resto desce:

  | Sistema | Espaço | Começo | Fim |
  | --- | --- | --- | --- |
  | Linux (Xvfb, sem gerenciador) | 60 px | 0/40 → 0/40 | 39/40 → 0/40 |
  | | 20 px | 40/40 → 0/40 | 40/40 → 0/40 |
  | Windows | 60 px | 0/40 → 0/60 | 34/40 → 0/60 |
  | | 20 px | 0/40 → 0/60 | 37/40 → 0/60 |
  | macOS 26 | 60 px | 79/80 → 0/40 | 69/80 → 0/40 |
  | | 20 px | 76/80 → 0/40 | 55/80 → 0/40 |
  | macOS 15 | 60 px | 4/40 → 0/40 | 2/40 → 0/40 |
  | | 20 px | 5/40 → 0/40 | 5/40 → 0/40 |

  "Antes" já tem a correção do começo no Linux e no Windows com 60 px, que era 40 de 40 em cada um. Sem espaço nenhum a janela só cresce
  para baixo, e nada disso acontece; com a letra sobre o clipe, também não. O que resta, com menos de 48 px: o
  vídeo e o texto descem juntos, mas um pode se atrasar alguns quadros em relação ao outro, com o fundo do Linea entre os dois, nunca a
  área de trabalho. No macOS, com 20 px, passou de 10 px em 6 de 360 idas (até 25 px), e em nenhuma de 120 antes (até 8 px); com a janela
  no topo, onde nada do que está aqui roda, em 5 de 200 (até 30 px), e em 4 de 40 antes (até 21 px). Isso aponta para a máquina ocupada, mas
  não está provado.

  O preço no macOS: o vídeo do anúncio espera cerca de 0,1 s a mais até a janela abrir espaço, sem nada por cima dele.
- `backdrop-filter` não alcança outra webview: sobre o clipe, vidro vira uma cor escura translúcida.

## Linux com placa de vídeo

Medido em 29/12/2026, com aceleração, numa sessão de verdade em escala 2; uma rodada de 12 s de cada. Limite, fixado antes: `a` fica se
o app couber em 16 ms por quadro em 800 × 450 e em 33 ms na maior, com os controles a 30 quadros/s ou mais.

| | `cheio`, 800 × 450 | `a`, 800 × 450 | `cheio`, 1900 × 1000 | `a`, 1900 × 1000 |
|---|---|---|---|---|
| ms do app por quadro | 3,3 | **3,0** | 7,8 | **6,7** |
| controles, quadros por segundo (maior intervalo) | | 60 (18 ms) | | 60 (22 ms) |
| quadros do clipe | | 30, nenhum perdido | | 30, nenhum perdido |
| processador, % de um núcleo | 90 | 86 | 164 | 149 |

**Aprovado.** A página do Linea não precisa nascer sem aceleração.

## Suposto, não medido

- Que um anúncio de verdade aceite o clique como o falso.
- Um `iframe` do YouTube Music na página do Linea, uma janela só para os controles e copiar o vídeo para um `canvas` foram
  descartados sem experimento: a página não se deixa pôr em outra; duas janelas não andam juntas no Wayland; e a cópia custaria mais
  do que juntar as duas páginas.
