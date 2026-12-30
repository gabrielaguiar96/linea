# YouTube Music dentro do Linea: resultado do portão

Medido em 2026-12-23 com a sonda `src-tauri/examples/ytm_probe` (só nesta branch). Só vale como medido o que
tem número aqui; o resto está escrito "falta medir".

- **Linux:** WebKitGTK 2.52.6 sob Xvfb, com gerenciador de janelas (openbox) e compositor (picom), sem placa
  de vídeo nem de som. Sem conta. Cantos, troca, redimensionamento, tempos e as 5 trocas rodaram no modo
  acelerado do WebKitGTK, o padrão de quem usa o app; as outras linhas, sem ele (como o e2e roda hoje).
- **Windows:** Windows 11 numa máquina virtual com IP residencial, WebView2 159, sem placa de vídeo nem de
  som (não impediu o vídeo de tocar). Sem conta.
- **macOS:** macOS 27, num Mac com placa de vídeo e tela 2×, **com a conta** já conectada na sonda, sem
  aparecer na tela, sem foco e com o volume em 1 de 100 (ver "Repetir"). As linhas marcadas "CI" são de uma
  máquina de CI, sem conta.

A janela da sonda copia a principal: transparente, sem bordas, sempre no topo, **sem sombra**
(`tauri.conf.json` diz `shadow: false`; o texto da tarefa falava em sombra), 712 × 396.

## Tabela

| Item | Linux | Windows | macOS |
|---|---|---|---|
| Três webviews na mesma janela | sim | sim | sim (CI) |
| Cantos de 10 px do vídeo | sim, 9,8 a 10,7, lisos (recorte nativo) ¹ | sim, 10,5 a 11, lisos (CSS) ¹ | sim, 9,3 a 10,5, lisos, com CSS e com recorte nativo |
| Cantos de 20 px da folha | sim, 20,0 nos quatro, com um rodapé nosso (receita) | sim, 20,0 com o rodapé nosso | sim, 19 a 20 nos quatro, lisos, com o rodapé nosso |
| Nada branco ou preto ao aparecer | sim, com a receita abaixo | sim | sim no vídeo. A folha fica branca por 2,4 s, até o Google desenhar |
| A barra do topo recebe o arraste | sim: 3 pontos do topo são da tela do Linea, 1 no vídeo é da página | sim, igual | sim, igual |
| Arrastar com a mão | falta medir | falta medir | falta medir: o dono arrasta ao testar o app |
| O vídeo acompanha a borda | sim, com atraso: a capa aparece na borda, 14 px em média e 56 no máximo; 0 no último meio segundo | sim, com atraso: 15 px em média, 55 no máximo; 0 no último meio segundo. Enquanto encolhe, os cantos da direita do vídeo ficam retos | encolhendo, quase: vídeo e capa passam do lugar novo por instantes, 2,5 px em média e 17 no máximo, e os cantos da direita do vídeo ficam retos. **Crescendo, atrasa mais que nos outros**: 35 px em média, 91 no máximo, durante os 2,3 s do movimento; 0 em 0,14 s depois de parar. Medido com a janela atrás do papel de parede: falta conferir com ela à vista |
| Troca capa → vídeo | 4 de 4: 0 px de capa sobrando, 0 de mudança em volta, nenhum quadro vazio, 60 quadros/s. Numa delas entrou um anúncio no lugar da música. Sem aceleração, outras 4 de 4 | 4 de 4: igual, gravado a 30–37 quadros/s | 4 de 4: 0 px de capa sobrando, 0 de mudança em volta, nenhum quadro vazio, gravado a 60 quadros/s |
| Faixa só de áudio | sim: `musicVideoType` | sim: igual | sim: igual |
| Linhas da seção 3 da spec | sim; "minimizado" foi refeito (ver abaixo) | sim, todas menos o login | sim, com o vídeo na camada do topo, tocando e pausado |
| Início sem conta | sim: 2 prateleiras, 30 cartões, todos com título, capa e id | sim, igual | sim (CI) |
| Pedir o Início de novo e continuar, sem parar a música | sim, 0,5 s | sim, 1,1 a 2,3 s | sim, 0,3 a 0,9 s, com a conta (ver a linha seguinte) |
| O mesmo com a conta | não se aplica | não se aplica | sim: 2 prateleiras ao abrir (29 cartões), mais 3 por vez, tudo com título, capa e id, `logged_in` 1. **Nos primeiros segundos da página o pedido de novo fica sem resposta**; repetir a cada 3 s resolveu na terceira vez |
| Álbum, playlist e mix pela página | sim | sim | sim, 0,35 e 0,65 s |
| Vídeo bloqueado, privado e removido | sim: 524, 417 e 430 ms | sim: 485, 378 e 329 ms | sim: 289, 266 e 215 ms |
| 5 trocas com a janela minimizada | sim, 5 de 5 em 599 s | sim, 5 de 5 em 763 s (duas músicas passaram do trecho previsto, provável anúncio no fim) | sim, 5 de 5 em 597 s, som em 0,6 a 1,2 s ² |
| 5 trocas com a janela tapada por outra | sim, 5 de 5 em 1.045 s (passou dos 10 minutos por causa dos anúncios) | sim, 5 de 5 em 740 s | sim, 5 de 5 em 598 s, som em 0,7 a 1,4 s |
| A folha do Google abre | sim, em 2,2 s, sem recusa | sim, em 6,2 s (14,6 s na primeira vez), sem recusa | sim, em 2,4 s (7,1 s na primeira vez), sem recusa |
| Aceita o login | falta medir (é do dono) | falta medir (é do dono) | já medido antes, com a conta do dono |
| Cookie e dados da página ficam depois de fechar | sim (cookie de teste) | sim (cookie de teste) | o login ficou, medido antes |

¹ Medido pela área que falta no canto. Quando a imagem é escura ali, a conta erra para mais (17 a 21 em alguns
cantos de baixo); esses foram conferidos a olho, na captura ampliada.

² Janela escondida (`orderOut`), não minimizada, para não aparecer nada no Dock. É equivalente para a página:
numa medida anterior, no mesmo Mac, a janela minimizada de verdade e a escondida deram o mesmo, `document.hidden`
verdadeiro e a música andando no tempo do relógio. As 5 trocas com a minimização real não foram feitas. A corrida de
10 minutos foi antes de segurar a fila da página: entre uma música e outra ela tocou a dela por 1 s. Com a
receita atual, outras 5 de 5 escondida, com trechos curtos (63 s ao todo), e as duas da janela tapada.

## Tempos e memória

| | Linux | Windows | macOS |
|---|---|---|---|
| Criar a página → Início com prateleiras, 5 vezes | 2,1 · 2,0 · 2,0 · 1,9 · 1,9 s | 1,9 · 7,3 · 2,3 · 3,4 · 1,6 s; em outra corrida, 25,8 · 2,9 · 3,0 · 7,3 · 9,3 s | 1,9 · 1,8 · 1,2 · 2,5 · 3,4 s |
| Clique → som, página recém-aberta, 5 vezes | 1,06 · 1,14 · 1,18 · 1,11 s; a quinta teve 155 s de anúncio | 0,63 · 1,31 · 1,67 · 0,69 s; a primeira teve 47 s de anúncio. Na corrida anterior: 1,89 · 1,20 · 0,42 s, uma com 185 s de anúncio e a primeira muda por 420 s (causa não registrada) | 3,0 · 2,2 · 2,2 · 2,4 s clicando assim que o Início aparece (a página repõe a última música da conta por cima e a sonda pede de novo); 0,86 s com a página assentada há 20 s |
| Clique → som, música seguinte, 5 vezes | 0,65 · 0,78 · 0,72 · 0,66 · 0,71 s | 0,50 · 0,37 · 0,35 · 0,36 · 0,42 s; na corrida anterior, 0,52 a 1,31 s | 0,65 · 0,65 · 0,66 · 0,66 · 2,62 s |
| Memória sem a página | 195 MB | 55 MB | 20 MB |
| Início aberto, parado | 612 MB (página: 332) | 255 a 299 MB (página: 172 a 196) | 483 MB (página: 436) |
| Tocando | 779 MB (página: 498) | 243 a 349 MB (página: 166 a 203) | 473 MB (página: 423) |
| Tapado, do começo ao fim das 5 trocas | 700 → 899 MB em 17 minutos, com pico de 937: cresceu, com anúncios entre as músicas; causa não investigada | 212 a 297 MB, sem crescer | em 10 minutos, 350 MB à vista → 374 (60 s) → 513 MB no fim: cresceu. Numa corrida interrompida, 524 → 673 MB em 5 minutos, o pico. Causa não investigada |
| Minimizado por 10 minutos | 648 a 673 MB, sem crescer | 211 a 308 MB, sem crescer | 514 MB à vista → 454 (60 s) → 555 MB no fim: cresceu, causa não investigada |

Linux: PSS de todos os processos da sonda. Windows: memória privada em uso de todos. macOS: memória do
app, da página e do processo de vídeo do WebKit; não se compara com as somas dos outros dois. A sonda é um build de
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
9. **macOS: o primeiro `play` numa página recém-aberta tem de vir do Rust.** O `eval` conta como gesto da pessoa;
   o mesmo código chamado por um timer da página termina em `NotAllowedError`, parado no estado -1 (3 de 3). Depois
   que algo já tocou, a página consegue tocar sozinha. Mandar toda troca pelo Rust evita a diferença.
10. **Com a conta, a página repõe a última música da pessoa**, parada, 1,6 a 3,7 s depois de abrir, por cima de uma
    música pedida antes disso. O Linea tem de conferir e pedir de novo (`keep`, em `page.js`): aconteceu em 4 de
    4 aberturas com clique imediato, e as 4 tocaram depois do segundo pedido.
11. **Com a conta, pedir o Início de novo nos primeiros segundos pode não ter resposta** (3 pedidos perdidos em 2
    corridas, sem erro nenhum): um limite de 3 s e outro pedido. Depois de uns 14 s da página aberta, 4 de 4 responderam.
12. **A folha do Google segue o modo escuro do sistema**: a página vem escura, e o cabeçalho e o rodapé da folha
    têm de usar a mesma cor.
13. **O Linea vira o "tocando agora" do macOS**, no lugar de outro app que esteja pausado, e o lugar volta a ele quando o
    Linea fecha. Quem lê o player do sistema tem de ignorar o próprio Linea. O efeito nas teclas de mídia não foi medido.
14. **Com a conta, a página avança sozinha na fila dela ao fim da música** (ver a receita). É o risco maior
    para "a fila é do Linea": precisa de teste próprio, com conta. Trocar com a música ainda tocando não passa por isso (0,65 s).
15. **No macOS, tapada de todo por outra janela, a página fica `document.hidden`** e para de desenhar; a música
    segue. Nada do Linea pode depender de `requestAnimationFrame` da página.
16. **A memória da página cresce com a janela fora de vista** no macOS, sem relação clara com o tempo: mais 137 MB em 81 s
    numa corrida de trechos curtos, mais 163 MB em 10 minutos noutra. À vista, 5 trocas seguidas não cresceram. Falta uma medida de
    horas; recriar a página de tempos em tempos é só uma hipótese.
17. **As mensagens de erro vêm na língua da conta**: decidir pelo `status`, nunca pelo texto.

## Decisões do dono (2026-12-23)

1. A tela assume o anúncio, com o botão de pular da própria página clicável.
2. Durante o redimensionamento fica a capa na borda, como está. A decisão veio antes da medida do macOS, onde
   o atraso ao crescer é maior (91 px, contra 56).
3. A folha do Google fica mais alta, com sinal de espera enquanto carrega. "Avançar" termina a 404 px do topo da
   página, e a página inteira tem 518 px: a área da página na folha precisa de pelo menos 420 px.
4. `shadow: false`, como o app é.

## Receita que funciona

Pedir de novo a música trocada e o segundo `stopVideo()` só foram medidos no macOS, com a conta. O Linux e o Windows
rodaram sem eles, e sem conta.

- **Isolar o vídeo:** o `#movie_player` vira `popover` e é aberto na camada do topo. A página às vezes o muda
  de lugar no documento, e aí o popover fecha: um `MutationObserver` o abre de novo na mesma volta.
- **Tocar:** esperar `#movie_player` ter `loadVideoById` e um estado (cerca de 0,5 s depois das prateleiras);
  então `loadVideoById(id)`, `unMute()` e `playVideo()`, sempre pelo `eval` do Rust. Até a música andar,
  conferir: outro id, ou o mesmo parado em -1 por mais de 0,6 s, é pedir de novo.
- **Primeiro quadro:** estado 1, id certo, sem `ad-showing`, e `totalVideoFrames` cresceu.
  `requestVideoFrameCallback` nunca dispara no WebKitGTK.
- **Trocar sem piscar:** a página transparente fica sobre a capa, com o player em `opacity: 0.001` até esse
  quadro. Com `0`, o WebKit para de desenhar. Trazer a página de fora da janela nesse quadro também funciona.
- **Fim da música:** no estado 0, `stopVideo()` na hora. Sem conta, basta: nada tocou sozinho nos 2 s seguintes.
  **Com a conta, não basta:** a página carrega a próxima da fila dela 0,6 s depois e a toca 0,6 s depois disso (4
  de 5 fins). Até o Linea pedir uma música, todo estado 3 ou 1 leva outro `stopVideo()`: com isso, nenhum
  som em 15 de 15 fins, em 3 corridas (parada com 0 s tocados). Pedir a próxima logo no estado 0 também esbarra nisso: a
  página a troca pela dela, a sonda pede de novo, e o som vem em 1,8 s (medido uma vez).
- **Cantos do vídeo:** CSS `clip-path` no Windows e no macOS. No Linux, recorte nativo.
- **Cantos da folha:** a página do Google para 20 px antes do fim, sobre um rodapé branco da tela do Linea, que é
  quem arredonda. Vale nos três sistemas, sem código nativo. O recorte nativo é pior: no Linux deixou preto
  fora dos cantos de baixo, e no Windows a borda sai serrilhada.
- **Linux, só ele:** a webview transparente fura a janela, e a tela do Linea, acelerada, se redesenha 50 px
  fora do lugar atrás do vídeo (faixa preta). As duas webviews precisam desenhar numa superfície própria
  (sinal `draw`, `native.rs`), e só a página do YouTube fica com `HardwareAccelerationPolicy::Never`. Com ela
  acelerada, um quadro da música anterior pisca numa das trocas e a imagem desce 27 px durante o
  redimensionamento.
- **Linux, numa máquina com placa de vídeo (2026-12-27):**
  - A página do YouTube Music tem de **nascer** sem aceleração (`native::add_soft`). Trocada depois de criada, ela sai do modo
    acelerado no meio do desenho do primeiro tamanho novo, e o processo dela morre (falha de segmentação em
    `ThreadedCompositor::setSize`): 20 de 20 primeiras aberturas do app, 0 de 20 depois da correção. Nas outras
    aberturas a janela não muda de tamanho tão cedo, e não acontecia.
  - A superfície própria é do processador: a tela do Linea, acelerada, volta inteira da placa a cada quadro. Por isso ela
    só passa por lá enquanto outra webview está por cima (`native::draw_apart`), e enquanto a janela muda de tamanho.
  - Quando a janela encolhe, o WebKitGTK 2.52.6 ainda desenha a última imagem do tamanho anterior, e a corta com o recorte virado
    de cabeça para baixo (`AcceleratedBackingStore::Buffer::paint`): some do alto exatamente o que ela tem a mais de altura
    (300 px de 800 para 500), e a área de trabalho aparece ali por um ou dois quadros. A superfície própria tem então a altura da
    imagem mais alta que ainda pode vir, e nada é cortado.
  - `getClientRects()` a cada mudança do documento, enquanto a página se monta, refaz o layout dela inteira todas as vezes:
    com 500 cartões numa página de mentira, 2,2 a 3,4 s da linha principal; sem ele, menos de 0,1 s.
  - Sem aceleração, um vídeo que ninguém vê custa o mesmo que um visto. Depois do primeiro quadro, e enquanto a tela do
    Linea não o mostra, ele não é desenhado (`linea-rest`, `page.js`).

## Vídeos que não tocam

O player avisa por `onError`; o detalhe está em `getPlayerResponse().playabilityStatus`. O `errorCode` é o
mesmo nos três casos. Sem conta, quem distingue é o `status`; com a conta, privado e removido vêm os dois como
`ERROR`, e só o texto os separa.

| | `onError` | `errorCode` | Estado | `status` | Mensagem |
|---|---|---|---|---|---|
| Bloqueado no país | 150 | `auth` | -1 | `UNPLAYABLE` | "Video unavailable" / "The uploader has not made this video available in your country" |
| Privado | 150 | `auth` | -1 | `LOGIN_REQUIRED` sem conta; `ERROR` com a conta | "This video is private" / "Este vídeo é privado" |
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
| Mais do Início | `networkManager.fetch("/browse?ctoken=…&continuation=…&type=next", {})`: em 0,4 a 0,6 s, sem rolar a página (medido sem conta). Com a conta, no Linux, a resposta chega ao `networkManager` e nenhum pedido passa pelo `fetch` da janela: a resposta se lê da promessa dele | `browse`: 3 prateleiras por vez, com `nextContinuationData` de novo |
| Álbum | `browseEndpoint: MPREb_…` | `browse`: 11 faixas em `musicResponsiveListItemRenderer`, com id, título e duração |
| Playlist | `browseEndpoint: VL…` | `browse`: 90 faixas, iguais às do álbum, e `nextContinuationData` |
| Mix | `watchPlaylistEndpoint: RDAMVM…` | `next`: 50 faixas em `playlistPanelVideoRenderer` e `nextRadioContinuationData`. **A página já começa a primeira música.** |
| Rádio de uma música | `watchEndpoint` com `playlistId: RDAMVM<id>` | igual ao mix, e também começa a música |

Um mix não abre como lista: `browse` de `VLRDAMVM…` volta vazio. No Início da conta visto antes não havia
cartão de mix puro (22 álbuns, 7 playlists, 4 vídeos, 20 músicas).

## Gostei e não gostei

Visto em respostas públicas e em código público, **sem conta** (2026-12-29); com conta ainda falta provar.

| Pedido | Como | O que vem |
|---|---|---|
| Ler | `networkManager.fetch("/next", { videoId })` | `playerOverlays.playerOverlayRenderer.actions[].likeButtonRenderer`: `target.videoId`, `likeStatus` (`INDIFFERENT`, `LIKE`, `DISLIKE`) e `likesAllowed` |
| Mudar | `/like/like`, `/like/dislike`, `/like/removelike`, com `{ target: { videoId } }` | `responseContext`; recusado, um corpo com `error` |

- As três respostas públicas de `next` achadas eram sem conta: todas `INDIFFERENT`, com o `target.videoId` do vídeo pedido.
- A fila (`next` de uma lista e `get_queue`) não serve: nela `INDIFFERENT` pode ser "não gostei" (documentação do ytmusicapi).
- A música e o clipe têm cada um o seu: no exemplo dessa documentação a música está `INDIFFERENT` e o clipe dela, `LIKE`.
- **Falta provar com conta:** a mesma forma na resposta de `next`; o que `removelike` responde; a leitura logo depois da
  mudança; como o `networkManager` entrega um erro; e o efeito nas recomendações.

## O que a página gasta sem ninguém ver

No Linux (WebKitGTK 2.52.6, sem aceleração), num app com conta, a página ocupou um núcleo inteiro por 15 s ao abrir, e
a primeira música, pedida nesse meio-tempo, levou 9,5 s. Metade das amostras (437 de 786) era o WebKit refazendo o estilo
de tudo a cada peça montada: o custo cresce com o tamanho do documento. Na página real, sem conta:

| | Telas da página invisíveis (`visibility`) | Sem lugar (`display: none`) |
|---|---|---|
| Elementos com o Início inteiro | 9.158 | 2.162 |
| Travas de 200 ms ou mais depois de aberta, até o fim do Início | 4, a maior de 1,6 s | nenhuma |
| Elementos com um mix aberto por cima | 12.713 | 5.269 a 5.557 |
| Trava no fim de uma música, com a fila da página cheia | 0,65 s | 0,27 s |

Uma rodada de cada, com o computador ocupado por outros trabalhos. Tirar o `:has(.linea-player)` do estilo do Linea não
mudou nada. Esvaziar a fila da página (`CLEAR` na `store` dela) para a música que toca, e trocar a classe das prateleiras
quebra a página: nenhum dos dois serve.

**Com a conta, no Linux com placa de vídeo, `display: none` não bastou:** a página montou os cartões mesmo sem lugar, 9 mil elementos do
Início dela em 4 s e, ao pôr a última fila da conta, 11 mil de uma vez (trava de 1,25 s). A primeira música esperava por isso. Com
os cartões dela feitos vazios (`CARDS` em `page.js`), app de teste, sem outra carga, do clique ao som:

| Play depois de a página ficar pronta | Antes | Cartões vazios |
|---|---|---|
| logo ao abrir, antes de estar pronta | 5,2 s | 1,7 s |
| 0,3 a 0,5 s | 3,8 s | 0,8 a 1,0 s |
| 1 s | 2,9 e 4,1 s | 0,8 e 1,0 s |
| 2 s | 3,0 s | 0,8 s |
| Elementos na página, tocando | 11.181 | 2.164 |
| Maior trava depois de pronta | 1,3 s | 0,25 s |

Uma ou duas rodadas de cada. Seguiram iguais a próxima, o fim natural, o clipe, o Início de novo e um mix. Esvaziar só a lista do Início levou a 1,7 a 3,3 s: a fila continuava a ser montada.

## Repetir

- **macOS, com alguém usando o Mac:** `LINEA_PROBE_ACCOUNT=1 MEDIAREMOTE=<pasta> bash scripts/ytm-probe/mac.sh
  <nome> clear|under <partes>`. A sonda nunca é o app da frente nem está no Dock, não recebe clique e toca no
  volume 1 de 100. `clear` é uma janela com alpha 0; `under`, uma opaca abaixo do papel de parede
  (`LINEA_PROBE_DRAW=1` faz o WebKit desenhar nela mesmo assim, para gravar). Um vigia (`watch-app.m`) olha a cada
  poucos centésimos de segundo e encerra a sonda se ela for vista ou ficar na frente; outro (`now-playing.py`)
  a encerra se qualquer outro app começar a tocar. `LINEA_PROBE_ACCOUNT=0 LINEA_PROBE_FRESH=1` ensaia sem conta.
- **Uma parte:** `LINEA_PROBE_RUN=corners,swap bash scripts/ytm-probe/run.sh <pasta>`. As partes estão em
  `src-tauri/examples/ytm_probe/gate.rs`. As de 5 trocas precisam de um gerenciador de janelas no Linux.
