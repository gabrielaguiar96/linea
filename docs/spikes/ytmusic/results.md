# YouTube Music dentro do Linea: resultado do portão

Medido em 2026-12-23 com a sonda `src-tauri/examples/ytm_probe` (só nesta branch). Só vale como medido o que
tem número aqui; o resto está escrito "falta medir".

- **Linux:** WebKitGTK 2.52.6 sob Xvfb, com gerenciador de janelas (openbox) e compositor (picom), sem placa
  de vídeo nem de som. Sem conta. Cantos, troca, redimensionamento, tempos e as 5 trocas rodaram no modo
  acelerado do WebKitGTK, o padrão de quem usa o app; as outras linhas, sem ele (como o e2e roda hoje).
- **Windows:** Windows 11 numa máquina virtual com IP residencial, WebView2 159, sem placa de vídeo nem de
  som (não impediu o vídeo de tocar). Sem conta.
- **macOS:** só o que não precisa tocar, numa máquina de CI (ela recebe a tela anti-robô). O resto depende de
  uma sessão no Mac do dono: `bash scripts/ytm-probe/mac.sh`.

A janela da sonda copia a principal: transparente, sem bordas, sempre no topo, **sem sombra**
(`tauri.conf.json` diz `shadow: false`; o texto da tarefa falava em sombra), 712 × 396.

## Tabela

| Item | Linux | Windows | macOS |
|---|---|---|---|
| Três webviews na mesma janela | sim | sim | sim (CI) |
| Cantos de 10 px do vídeo | sim, 9,8 a 10,7, lisos (recorte nativo) ¹ | sim, 10,5 a 11, lisos (CSS) ¹ | falta medir |
| Cantos de 20 px da folha | sim, 20,0 nos quatro, com um rodapé nosso (receita) | sim, 20,0 com o rodapé nosso | visto na captura do CI, sem medida |
| Nada branco ou preto ao aparecer | sim, com a receita abaixo | sim | falta medir |
| A barra do topo recebe o arraste | sim: 3 pontos do topo são da tela do Linea, 1 no vídeo é da página | sim, igual | sim (CI), igual |
| Arrastar com a mão | falta medir | falta medir | falta medir (faz parte do comando) |
| O vídeo acompanha a borda | sim, com atraso: a capa aparece na borda, 14 px em média e 56 no máximo; 0 no último meio segundo | sim, com atraso: 15 px em média, 55 no máximo; 0 no último meio segundo. Enquanto encolhe, os cantos da direita do vídeo ficam retos | falta medir |
| Troca capa → vídeo | 4 de 4: 0 px de capa sobrando, 0 de mudança em volta, nenhum quadro vazio, 60 quadros/s. Numa delas entrou um anúncio no lugar da música. Sem aceleração, outras 4 de 4 | 4 de 4: igual, gravado a 30–37 quadros/s | falta medir |
| Faixa só de áudio | sim: `musicVideoType` | sim: igual | falta medir |
| Linhas da seção 3 da spec | sim; "minimizado" foi refeito (ver abaixo) | sim, todas menos o login | falta repetir com o vídeo na camada do topo |
| Início sem conta | sim: 2 prateleiras, 30 cartões, todos com título, capa e id | sim, igual | sim (CI) |
| Pedir o Início de novo e continuar, sem parar a música | sim, 0,5 s | sim, 1,1 a 2,3 s | as respostas vêm (CI); com música, falta medir |
| O mesmo com a conta | não se aplica | não se aplica | falta medir (faz parte do comando) |
| Álbum, playlist e mix pela página | sim | sim | falta medir |
| Vídeo bloqueado, privado e removido | sim: 524, 417 e 430 ms | sim: 485, 378 e 329 ms | falta medir |
| 5 trocas com a janela minimizada | sim, 5 de 5 em 599 s | sim, 5 de 5 em 763 s (duas músicas passaram do trecho previsto, provável anúncio no fim) | falta medir |
| 5 trocas com a janela tapada por outra | sim, 5 de 5 em 1.045 s (passou dos 10 minutos por causa dos anúncios) | sim, 5 de 5 em 740 s | falta medir |
| A folha do Google abre | sim, em 2,2 s, sem recusa | sim, em 6,2 s (14,6 s na primeira vez), sem recusa | sim (CI), em 2,1 s |
| Aceita o login | falta medir (é do dono) | falta medir (é do dono) | já medido antes, com a conta do dono |
| Cookie e dados da página ficam depois de fechar | sim (cookie de teste) | sim (cookie de teste) | o login ficou, medido antes |

¹ Medido pela área que falta no canto. Quando a imagem é escura ali, a conta erra para mais (17 a 21 em alguns
cantos de baixo); esses foram conferidos a olho, na captura ampliada.

## Tempos e memória

| | Linux | Windows | macOS |
|---|---|---|---|
| Criar a página → Início com prateleiras, 5 vezes | 2,1 · 2,0 · 2,0 · 1,9 · 1,9 s | 1,9 · 7,3 · 2,3 · 3,4 · 1,6 s; em outra corrida, 25,8 · 2,9 · 3,0 · 7,3 · 9,3 s | falta medir |
| Clique → som, página recém-aberta, 5 vezes | 1,06 · 1,14 · 1,18 · 1,11 s; a quinta teve 155 s de anúncio | 0,63 · 1,31 · 1,67 · 0,69 s; a primeira teve 47 s de anúncio. Na corrida anterior: 1,89 · 1,20 · 0,42 s, uma com 185 s de anúncio e a primeira muda por 420 s (causa não registrada) | falta medir |
| Clique → som, música seguinte, 5 vezes | 0,65 · 0,78 · 0,72 · 0,66 · 0,71 s | 0,50 · 0,37 · 0,35 · 0,36 · 0,42 s; na corrida anterior, 0,52 a 1,31 s | falta medir |
| Memória sem a página | 195 MB | 55 MB | falta medir |
| Início aberto, parado | 612 MB (página: 332) | 255 a 299 MB (página: 172 a 196) | falta medir |
| Tocando | 779 MB (página: 498) | 243 a 349 MB (página: 166 a 203) | falta medir |
| Tapado, do começo ao fim das 5 trocas | 700 → 899 MB em 17 minutos, com pico de 937: cresceu, com 3 blocos de anúncio no meio; causa não investigada | 212 a 297 MB, sem crescer | falta medir |
| Minimizado por 10 minutos | 648 a 673 MB, sem crescer | 211 a 308 MB, sem crescer | falta medir |

Linux: PSS de todos os processos da sonda. Windows: memória privada em uso de todos. A sonda é um build de
desenvolvimento, com uma tela do Linea quase vazia. O perfil já tinha cache nas 5 aberturas.

## O que muda no plano

1. **Sem conta, os anúncios são longos.** A primeira música de uma sessão quase sempre vem depois de um ou
   dois anúncios, medidos de 15 s a mais de 6 minutos quando ninguém pula, com o botão de pular à vista. A
   sonda não pula nem bloqueia. Também há anúncio **depois** da música (30 s + 15 s) e, às
   vezes, antes da seguinte (36 e 102 s medidos). A tela precisa mostrar
   que é anúncio e deixar o botão da página clicável.
2. **No anúncio do fim, o estado continua 1.** O `ended` (0) só chega depois dele. Quem lê o relógio tem de
   olhar a classe `ad-showing` do player: durante o anúncio, `video.currentTime` é o tempo do anúncio.
   `getCurrentTime()` do player continua sendo o da música.
3. **`errorCode: "ump.spsrejectfailure"`** apareceu em sessões novas no Linux: depois dos anúncios, a
   música foi recusada, e tocou ao carregar de novo (uma vez, só na quinta tentativa). Não apareceu no
   Windows. A causa **não está provada**. O Linea precisa carregar de novo nesse caso, sem marcar o vídeo como ruim.
4. **Ao minimizar no Windows, a janela recebe `Resized` de 160 × 28.** O Linea deve ignorar esse tamanho.
5. **A linha "minimizado" do Linux na spec não estava provada:** a sonda antiga rodava sem gerenciador de
   janelas, e `minimize()` não fazia nada. Refeita agora com `is_minimized()` e `document.hidden` verdadeiros.
6. **Na folha de 360 px, o botão "Avançar" do Google fica abaixo da dobra** (visto no Windows): a pessoa
   rola a página. Uma folha mais alta resolve.
7. **A folha fica branca e vazia enquanto o Google carrega** (3,5 a 6 s nas gravações): precisa de um sinal de espera.

8. **Uma linha de menos de 1 px da cor da capa aparece no contorno dos cantos do vídeo**, porque a capa continua
   atrás dele (visto no Windows, ampliado). O Linea deve esconder a capa depois do primeiro quadro.

## Receita que funciona

- **Isolar o vídeo:** o `#movie_player` vira `popover` e é aberto na camada do topo. A página às vezes o muda
  de lugar no documento, e aí o popover fecha: um `MutationObserver` o abre de novo na mesma volta.
- **Tocar:** esperar `#movie_player` ter `loadVideoById` e um estado (cerca de 0,5 s depois das prateleiras);
  então `loadVideoById(id)`, `unMute()` e `playVideo()`.
- **Primeiro quadro:** estado 1, id certo, sem `ad-showing`, e `totalVideoFrames` cresceu.
  `requestVideoFrameCallback` nunca dispara no WebKitGTK.
- **Trocar sem piscar:** a página transparente fica sobre a capa, com o player em `opacity: 0.001` até esse
  quadro. Com `0`, o WebKit para de desenhar. Trazer a página de fora da janela nesse quadro também funciona.
- **Fim da música:** no estado 0, `stopVideo()` na hora; a página não começa outra. Nada tocou sozinho nos 2 s seguintes.
- **Cantos do vídeo:** CSS `clip-path` no Windows (e no macOS, a confirmar). No Linux, recorte nativo.
- **Cantos da folha:** a página do Google para 20 px antes do fim, sobre um rodapé branco da tela do Linea, que é
  quem arredonda. Vale nos três sistemas, sem código nativo. O recorte nativo é pior: no Linux deixou preto
  fora dos cantos de baixo, e no Windows a borda sai serrilhada.
- **Linux, só ele:** a webview transparente fura a janela, e a tela do Linea, acelerada, se redesenha 50 px
  fora do lugar atrás do vídeo (faixa preta). As duas webviews precisam desenhar numa superfície própria
  (sinal `draw`, `native.rs`), e só a página do YouTube fica com `HardwareAccelerationPolicy::Never`. Com ela
  acelerada, um quadro da música anterior pisca numa das trocas e a imagem desce 27 px durante o
  redimensionamento. Falta medir numa máquina com placa de vídeo.

## Vídeos que não tocam

O player avisa por `onError`; o detalhe está em `getPlayerResponse().playabilityStatus`. O `errorCode` é o
mesmo nos três casos: quem distingue é o `status`.

| | `onError` | `errorCode` | Estado | `status` | Mensagem |
|---|---|---|---|---|---|
| Bloqueado no país | 150 | `auth` | -1 | `UNPLAYABLE` | "Video unavailable" / "The uploader has not made this video available in your country" |
| Privado | 150 | `auth` | -1 | `LOGIN_REQUIRED` | "This video is private" |
| Removido | 150 | `auth` | -1 | `ERROR` | "Video unavailable" |

`auth` também é o código da tela anti-robô no CI: ele sozinho não diz que o vídeo é ruim. A música boa
seguinte tocou nos três casos no Windows; no Linux, depois do removido, uma vez passou de 400 s sem tocar
(provável anúncio, não provado).

## Faixa só de áudio

`getPlayerResponse().videoDetails.musicVideoType` é `MUSIC_VIDEO_TYPE_ATV` (clipe: `MUSIC_VIDEO_TYPE_OMV`). O
`<video>` fica 0 × 0, `ytmusic-player` não tem `video-mode`, e a capa vem quadrada, 544 × 544, de
`yt3.googleusercontent.com`. O `musicVideoType` já vem nas listas, antes de tocar.

## O que a página responde

O Linea lê as respostas do `fetch` da própria página e a leva aos lugares com o evento `yt-navigate` em
`ytmusic-app` (`detail.endpoint`), sem recarregar. A música seguiu no tempo do relógio em todos os pedidos.

| Pedido | Como | O que vem |
|---|---|---|
| Início, ao abrir | nada a pedir | embutido na página, não no `fetch`: ler `data` das prateleiras (`ytmusic-carousel-shelf-renderer`) |
| Início, de novo | `browseEndpoint: FEmusic_home` | `browse`: prateleiras e `nextContinuationData` |
| Mais do Início | rolar `yt-next-continuation` até aparecer | `browse`: 3 prateleiras por vez, com `nextContinuationData` de novo |
| Álbum | `browseEndpoint: MPREb_…` | `browse`: 11 faixas em `musicResponsiveListItemRenderer`, com id, título e duração |
| Playlist | `browseEndpoint: VL…` | `browse`: 90 faixas, iguais às do álbum, e `nextContinuationData` |
| Mix | `watchPlaylistEndpoint: RDAMVM…` | `next`: 50 faixas em `playlistPanelVideoRenderer` e `nextRadioContinuationData`. **A página já começa a primeira música.** |
| Rádio de uma música | `watchEndpoint` com `playlistId: RDAMVM<id>` | igual ao mix, e também começa a música |

Um mix não abre como lista: `browse` de `VLRDAMVM…` volta vazio. No Início da conta visto antes não havia
cartão de mix puro (22 álbuns, 7 playlists, 4 vídeos, 20 músicas).

## Repetir

- **macOS, tudo de uma vez:** `bash scripts/ytm-probe/mac.sh`. Cerca de 30 minutos, com uma janela e música.
- **Uma parte:** `LINEA_PROBE_RUN=corners,swap bash scripts/ytm-probe/run.sh <pasta>`. As partes estão em
  `src-tauri/examples/ytm_probe/gate.rs`. As de 5 trocas precisam de um gerenciador de janelas no Linux.
