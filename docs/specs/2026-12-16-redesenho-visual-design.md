# Linea: redesenho visual de todas as telas (design)

Data: 2026-12-16. Marcação das decisões: **[dono]** foi decidido pelo dono; **[autor]** é uma escolha minha, que o dono pode corrigir.

## 1. Intenção e porquê

O dono olhou o app ao vivo, na tela "Nada tocando", e disse: "tá visualmente ruim isso aqui, quero que revise todas as telas possíveis do app". A revisão comparou as capturas atuais de cada modo com as telas do `lyric-overlay-plus`, que eram a referência visual até agora. O resultado foi este:

- **O app atual se afastou do visual antigo:**
  - a letra está pequena, com 11 linhas na coluna, quase todas com o mesmo peso;
  - a tela "Nada tocando" é um bloco escuro de ~600×600;
  - a tela sem letra é preta;
  - no modo YouTube aparecem faixas tingidas vazias;
  - a fila mostra cartões dentro de cartões;
  - os botões do topo têm estilos misturados.
- **O visual antigo também não serve de régua:**
  - na fila e na busca há cartões dentro de um painel, a "janela dentro de janela" que o dono já vetou;
  - há 9 botões numa janela de 380 px;
  - no modo lado a lado, a letra fica num painel separado, com um corte seco;
  - os controles ficam lavados sobre capas claras.

**A régua passa a ser o Apple Music** [dono]. O objetivo é que cada tela do Linea pareça algo que a Apple faria, sem copiar a marca nem os ícones dela.

Os desenhos aprovados pelo dono estão em `assets/2026-12-16-redesenho/lote1.png` e `lote2.png`. Em 2026-12-17 o dono trocou a tela da coluna pela de `assets/2026-12-16-redesenho/coluna-capa-nitida.png` (a capa quase nítida atrás da letra, sobre uma capa escura, Dirty Wings, e uma clara, The Beautiful Machine, cada uma em 380×600). O mini-player tem o formato do rótulo do lote 1, 320×528, o `COMPACT_SIZE` do código (antes 320×590, que deixava ~110 px vazios no "sem letra"; corrigido em 2026-12-17). A arte das três imagens é de Josh Woodward, CC BY 4.0, recortada e reduzida (as mesmas capas de `tests/fixtures/covers/`). São a referência visual deste documento: as medidas da seção 5 saem delas.

## 2. Objetivos, não-objetivos, anti-objetivos

**Objetivos**
- Redesenhar todas as telas da janela flutuante e do modo YouTube na mesma linguagem: nada tocando, coluna, lado a lado, barra, sem letra, os estados da letra, a busca, a fila, o modo YouTube nas duas disposições e os estados do player.
- Garantir a legibilidade da letra e dos controles sobre qualquer capa, clara ou escura, verificada por medida e não por olho.
- Criar uma galeria de capturas de todas as telas em pt-BR, com capas reais, que o dono aprova antes do merge.

**Não-objetivos**
- Mudar o comportamento: a sincronia, a fila, a busca e o player continuam iguais. Este trabalho é a camada visual. As exceções são estas, todas descritas na seção 5:
  - "Nada tocando" compacta a janela, e a barra travada continua barra (`surface.ts`);
  - a barra mostra o transporte o tempo todo;
  - a fila separa as já tocadas;
  - o botão "Tentar de novo", que hoje existe sem ação, passa a pedir a letra de novo ao núcleo (comando `retry_lyrics`);
  - na janela normal, o "+" da busca põe o resultado na fila do Linea (5.2(10)), e o ≡ abre essa fila como painel no lugar da letra (5.1, "Barra do topo");
  - todo play do player do Linea pausa antes o player do sistema que estiver tocando, como já fazia escolher um resultado da busca na janela normal: o ▶ de um item da fila (pelo ≡ da janela normal e no modo YouTube), o ▶ de um resultado da busca do modo YouTube e o `player play` e o `player choose` do CLI de controle. Uma regra só (`take_over`) para todo caminho que põe o player do Linea para tocar; um índice que a fila não tem não toca nada, então não pausa nada (5.1, "Barra do topo");
  - a linha "Tocando agora" da fila não tem ↑ ↓ ✕ (5.2(9)): para tirar ou mover a música atual, pula-se para a próxima, e ela passa a "Já tocadas", onde tem as ações;
  - o selo de uma sincronia que trabalha não mostra o passo: o passo fica no `aria-label` e no `title` do selo (5.1, "Selos").
- Mudar o que a extensão desenha no vídeo do YouTube.
- Criar tela de configurações ou de boas-vindas.

**Anti-objetivos**: o trabalho falha, mesmo funcionando, se:
- os controles ou o título da música só aparecerem com o mouse em cima [dono, 2026-12-16];
- houver cartão com moldura dentro da janela, a "janela dentro de janela";
- aparecer um segundo painel de fundo, como a letra num painel separado da capa;
- a letra perder contraste sobre uma capa clara;
- qualquer texto da interface aparecer em inglês com o sistema em português.

## 3. Restrições

- Regras do `AGENTS.md`:
  - sem cliques sintéticos;
  - testes sob Xvfb, sem abrir janela no Mac do dono;
  - CLI de controle só com a feature `control`;
  - `// Origem:` nos arquivos transplantados;
  - nada de infraestrutura pessoal no repo.
- O app é multiplataforma, com a mesma UI Svelte no macOS, no Windows e no Linux. A fonte continua a Inter (`Linea Sans`, `src/tokens.css`). Não usar SF Pro nem efeito exclusivo do macOS.
- O vídeo do YouTube ocupa no mínimo 480×270, e nada fica por cima dele (regra do plano 5 e do `src/player/layout.ts`).
- A animação das bolinhas do instrumental não muda: ela já foi aprovada ao vivo (`InstrumentalDots.svelte`).
- **Sequência** [autor]: o trabalho começa depois do merge do PR #10 (plano 5), porque redesenha telas que só existem nele, e vem antes do plano 6 (tradução e romanização).
  - O plano 6 põe a linha auxiliar dentro do `PlayingTwoCol.svelte` e cita números de linha que este trabalho vai mudar. O plano 6 é revisto para apontar o código novo antes de ser executado.
  - Se o dono preferir executar o plano 6 antes, este documento continua valendo, e quem escrever o plano deste trabalho ajusta as referências.

## 4. Abordagens consideradas

1. **Desenhar primeiro e implementar depois** (escolhida) [dono]. As telas foram desenhadas como imagens estáticas no estilo do Apple Music e aprovadas pelo dono antes de qualquer código. Custou minutos. Nas duas reprovações de visual anteriores, cada rodada exigiu reconstruir o app e rodar o CI de novo.
2. **Mexer direto no app, tela por tela.** O dono veria o resultado de verdade mais cedo, mas cada "não gostei" custaria uma reconstrução.
3. **Refazer a camada visual do zero.** Foi descartada, porque a estrutura atual não atrapalha: a tinta da capa (`coverTint.ts`), o desenho da letra, o painel e a medida da janela continuam úteis e só mudam de direção.

A implementação parte dos componentes atuais e muda o visual deles, não a lógica.

## 5. O design

### 5.1 Linguagem comum a todas as telas

- **Um fundo só por janela.** O fundo é a capa da música, borrada (~60 px), com saturação ~1,6 e brilho ~0,58, ampliada para não mostrar borda. Por cima vai um véu escuro em gradiente, de 10% no topo a 30% embaixo [revisto em 2026-12-23: seção 10.2 (brilho 0,40 e a cor da capa)].
  - No modo lado a lado e no modo YouTube, o fundo também é um só. A letra não tem painel próprio.
  - No YouTube, a imagem do fundo é a miniatura do vídeo.
  - **A coluna é a exceção** [dono, 2026-12-17; `coluna-capa-nitida.png`]: o fundo é a própria capa, quase nítida (blur de 2,5 px), com brilho 0,58 e sem saturação, cobrindo a janela e ampliada um pouco além das bordas (640 px para a janela de 600), para o blur nunca mostrar borda mole. Por cima vai um degradê preto que escurece até o bloco de baixo: 25% no topo, 20% a 20% da altura, 35% a 55%, 75% a 76% e 88% embaixo. O bloco de baixo fica na ponta escura, sem gradiente próprio. O lado a lado (que já mostra a capa nítida de 300×300), o modo YouTube, a barra, "nada tocando" e "sem letra" continuam com o fundo borrado. A troca é pela disposição desenhada: o lado a lado que fica baixo demais para a capa vira coluna e usa o fundo da coluna.
  - Para capas claras, o véu escurece mais, pela luminância da parte mais clara da capa, medida como o fundo a desenha, já borrada. O `coverTint.ts` só lê a borda, então a medida é nova. A regra exata fica com quem constrói, mas os contrastes da seção 6 precisam passar. A capa é lida uma vez numa grade de 16 células de lado (16 × 9 no YouTube), e o blur que a grade recebe é o da tela, contado em células da grade como a imagem lida aparece na janela: a imagem cobre a janela na forma dela (uma miniatura 16:9 numa janela mais alta que larga é ampliada pela altura, e as células crescem junto), o filtro cresce com a ampliação (o `transform` amplia o filtro junto), e sai o que a média de cada célula já borrou. O véu de cada grade e blur é calculado uma vez só.
  - **Na coluna, o véu não lê a capa** [autor] (o fundo ainda lê a grade de 16 da capa quando ela carrega, a do fundo borrado, para trocar de aparência sem ler de novo, e só mostra a capa depois dessa leitura): os pisos são os do desenho aprovado (seção 6), e o modelo do véu prova que nenhuma cor de capa, nem o branco, pede véu a mais sob o preto mais leve do degradê (20%) com esses pisos (`veil.test.ts`). O pior fundo do desenho é a lua branca de Dirty Wings, e nenhuma capa é mais clara que o branco. Das seis capas das fixtures e da quase branca gerada, nenhuma pede véu a mais na coluna (antes: Dirty Wings 9%, Ashes 8% e Standard Deviations 7%).
- **Letra:**
  - em uma coluna, centralizada: cada linha no meio da janela [dono, 2026-12-24]; ao lado da capa ou do vídeo, alinhada à esquerda;
  - Inter com peso ~750, espaçamento −0,01 em, altura de linha 1,18 e intervalo de ~0,55 em entre linhas;
  - a linha atual em branco 100%;
  - no lado a lado e no YouTube (lote 1, quadro 2; lote 2, quadros 5 e 8): a anterior em ~30%; a próxima em ~40%; as que estão a duas ou mais de distância em ~28%; as que estão duas ou mais **abaixo** da atual levam um desfoque de ~1,2 px [revisto em 2026-12-23: as de cima também, desde que derretem no alto (10.4)];
  - na coluna (`coluna-capa-nitida.png`): as duas linhas antes da atual e a seguinte em branco 45%, todas nítidas; as mais distantes caem a partir daí nas mesmas razões de antes: 42% acima (45% × 28/30) e 31,5% abaixo (45% × 28/40);
  - tamanhos **na tela, com a escala padrão**: 29 px na coluna (380 de largura) [2026-12-24: o tamanho que dá 12 em à linha, para ela quebrar igual em todas as formas], 32 no lado a lado, 28 no YouTube ao lado (com a janela de ~900 px do desenho, um painel de 324 px; antes a referência era o painel de 396 px da janela de 1100, e o desenho ficava com 24) e 24 nas janelas pequenas;
  - a escala de texto (`LYRIC_TEXT_SCALE`) passa a valer em relação à escala padrão, que vale 1;
  - o tamanho cresce com a largura da janela, proporcional a esses pontos de referência, até 40 px [autor];
  - o começo da letra [dono, 2026-12-17]: enquanto a primeira linha é a atual (e antes dela, com as bolinhas da introdução na vez dela ou com a primeira linha esperando como a próxima), a primeira fileira da lista fica no lugar onde fica a linha de cima da atual, fora do esmaecimento de cima, e a seguinte já na âncora; quando a seguinte vira a atual, nada rola. Daí em diante a atual repousa na âncora e a lista rola, como antes. O vão antes da primeira linha é o que esse lugar pede, nunca menos que o esmaecimento de cima: uma primeira linha alta demais para o lugar começa no fim do esmaecimento, e a seguinte vem até a âncora rolando, como qualquer linha. Antes, a primeira linha descia até a âncora com um vão vazio da altura da sala acima dela, e a letra parecia caída. Vale em toda tela com letra sincronizada (coluna, lado a lado e YouTube, ao lado e embaixo); a barra tem disposição própria, e a letra sem tempo não muda;
  - a linha de cima da atual nunca some [dono, 2026-12-17], em toda tela com letra sincronizada, enquanto a letra segue a música: o que dela cabe entre o topo da área da letra (sob a faixa do selo) e a linha atual aparece, na opacidade que a escada acima dá à linha de cima. Quando ela quebra, aparecem as últimas fileiras; as que começam acima do topo da área somem inteiras, nunca cortadas [revisto em 2026-12-24: pela máscara, que derrete a fileira seguinte; seção 10.4]; no lado a lado e no modo YouTube, a área vai até o topo do painel quando a faixa do selo está vazia, e as linhas de antes dela derretem ali [revisto em 2026-12-23: seção 10.4]. O esmaecimento de cima encurta, se preciso, para terminar onde começa a primeira fileira que aparece: ele só suaviza o que fica acima dela. As linhas auxiliares dela são as últimas fileiras dela: quando o texto dela começa acima da área, aparecem sozinhas as auxiliares que cabem (na coluna de 600, com linha auxiliar na atual e na de cima, é o caso), e ela só some inteira quando nenhuma fileira dela cabe acima da atual. Numa rolagem à mão valem as regras de sempre. Antes, uma linha de cima em duas fileiras, com a primeira cruzando o topo, sumia inteira, e ao lado do vídeo a letra parecia caída (o teste do dono a 960 × 600; a captura do Mac do CI de `dd7a7ca`);
  - na coluna aparecem quatro linhas, como no desenho: as duas antes da atual, a atual e a seguinte. Enquanto a letra sincronizada segue a música, a seguinte nunca entra no esmaecimento de baixo: aparece inteira ou some inteira, e as que vêm depois dela também, nunca cortadas nem meio apagadas; o bloco de baixo fica com o ar do desenho (~100 px entre a tinta da última linha e a do título; no desenho, 103) (5.2(1));
  - na coluna, sobre a capa quase nítida, toda linha (a atual e as apagadas) leva uma sombra suave, `0 1px 10px` em preto 45% [dono, 2026-12-17]. A sombra fica inteira em toda linha, como no desenho: as linhas apagadas se apagam pela cor do texto (o branco 45%, 42% ou 31,5% da coluna), não pela opacidade, que esmaeceria a sombra junto.
- **Linha auxiliar** (tradução e romanização, plano 6): fica sob a linha original, em 0,72× da fonte, com a opacidade da linha dona × 0,75, sem piso próprio (sob a anterior de 30%, ela fica em 22,5%), como o dono decidiu no plano 6 (decisão 8). O contraste dela tem um piso derivado do da linha dona: o branco a 0,75× o alfa do piso da linha, sobre o fundo mais claro em que o piso da linha vale exato (na galeria, os papéis `aux-current`, `aux-meta` e `aux-inactive`). Ela vale onde a linha dona vale e nunca pede véu a mais. Peso ~500 [autor]. Não aparece na barra. Não foi desenhada nos lotes; quem constrói faz uma captura com ela e mostra ao dono junto com a galeria.
- **Barra do topo** (48 px):
  - à esquerda, ✕ e –; à direita, as ações que a janela tem hoje (`PlayerChrome.svelte`);
  - ícones de traço com 16 px e traço de 1,6, em branco 75%, sem círculo nem borda em volta;
  - a ação ativa, como o painel aberto no YouTube, ganha um fundo branco de 16% com cantos de 7 px.
  - Os ícones seguem os desenhos:
    - na janela normal [dono, 2026-12-17], "fila" (≡: três linhas a partir da esquerda, cada uma mais curta), "encolher para barra" (um quadrado de cantos redondos dividido ao meio, o desenho de duas metades) e "busca", nessa ordem, como o lote 1 desenha na coluna e no lado a lado. "Encolher para barra" só aparece onde a janela pode encolher (coluna e lado a lado);
    - no modo YouTube, "sair do YouTube" (uma diagonal com setas para fora nas duas pontas, ↗↙), "letra" (♫, duas colcheias unidas), "fila" (≡) e "busca", como o lote 2 desenha.
  - Os botões ficam a 30 px de centro a centro, como em todos os desenhos (lote 1: ✕ – 28,8, ≡ ▭ ⌕ 29,7 a 30,8; lote 2: 30); "sair do YouTube" fica a 52 px da primeira aba.
  - A fila da janela normal é a mesma do modo YouTube (`QueuePanel`), aberta pelo ≡ como painel no lugar da letra, como a busca: sobre a coluna, o lado a lado, a tela sem letra e "nada tocando". Tocar um item segue a regra da fila: o Linea mostra a janela, abre o modo YouTube e toca o item; como ao escolher um resultado da busca, antes pausa o player do sistema, se ele estiver tocando (uma regra só, para todo caminho que põe o player do Linea para tocar). Subir, descer e tirar um item funcionam como no modo YouTube. A lista termina 14 px acima do fim do painel, como a da busca. Em "nada tocando" o desenho só tem a busca; o ≡ entra ali também porque o "+" da busca põe itens na fila nessa tela, e é a fila que os mostra.
  - Todo ícone mantém o seu `aria-label` e a sua dica.
- **Bloco de baixo** (coluna, sem letra e avisos):
  - sempre visível [dono];
  - margens de 20 px dos lados e 18 px embaixo;
  - uma linha com o título e o artista, começando na margem de 20 px: na coluna, como o desenho aprovado (`coluna-capa-nitida.png`), o título em 15 px negrito e o artista em 15 px branco 65%, em linhas de 1,35; sem letra e no YouTube, o título em 14 px peso 650 e o artista em 13 px branco 62%. Na coluna não há miniatura da capa: a capa já é o fundo e não se repete sobre os controles [dono, 2026-12-17];
  - a barra de progresso: 4 px de altura; abaixo dela, o tempo tocado e o que falta ("−2:23"), em números tabulares. Na coluna, como o desenho aprovado, trilho em branco 25%, parte tocada em branco e tempos em 11 px branco 65%; nas outras telas, trilho em branco 22%, parte tocada em branco 85% e tempos em 10,5 px branco 62%;
  - o transporte: anterior, pausa/tocar e próxima, em glifos cheios brancos, sem círculo, com ~32 px entre eles;
  - na coluna, a ponta escura do degradê do fundo (75% a 88% de preto) separa o bloco da letra; o bloco não tem gradiente próprio [dono, 2026-12-17; antes, um gradiente de ~190 px].
- **Listas** (busca e fila):
  - as linhas ficam soltas sobre o fundo, sem borda nem cartão;
  - as miniaturas mantêm os tamanhos de hoje (`src/player/thumb.ts`: 128×72, pela regra do YouTube de no mínimo 120×70 para uma miniatura que começa a tocar). As miniaturas menores dos desenhos são só ilustração;
  - o resto da linha segue o desenho (lote 2, quadros 6 e 7): cantos de 4 px na miniatura; 8 px acima e abaixo dela, com as linhas encostadas, o que dá os 16 px desenhados entre uma miniatura e a próxima; o título em 14 px numa linha só, cortado com reticências (o nome inteiro fica no nome acessível e na dica); a linha de detalhe com a linha de base 16 px abaixo da do título, em 13 px na fila e 12 px na busca;
  - a linha destacada tem fundo branco de 10% e cantos de 10 px;
  - os títulos de seção vêm em maiúsculas, 11 px, peso 700, espaçamento 0,06 em e branco 60%.
- **Selos** (sincronia, letra sem tempo):
  - pílula de 26 px de altura, fundo branco 14%, texto 12 px com peso 550;
  - um indicador girando enquanto trabalha e ✓ ao terminar; quando a sincronia sabe a porcentagem (preparando o modelo), o anel se enche até ela em vez de girar;
  - o texto da sincronia é curto: "Sincronizando" enquanto ela trabalha e "Sincronizada" ao terminar, sem "pelo áudio" nem o passo à vista; a frase inteira ("Sincronizando pelo áudio · preparando o modelo 42%", "Sincronizada pelo áudio") fica no `aria-label` e no `title` do selo [decisão do dono, 2026-12-17];
  - o selo ocupa uma faixa **reservada** acima da letra, então a letra não se move quando ele aparece ou some (antes pulava 44 px) [dono, 2026-12-17; o desenho da sincronia concluída punha a letra logo abaixo do selo].
- **Janela:** cantos de 18 px (`--panel-radius`, que já existe) e a sombra atual.

### 5.2 Tela por tela (referência: os desenhos)

1. **Tocando, coluna** (380×600; `coluna-capa-nitida.png`, que substitui o quadro da direita do lote 1 [dono, 2026-12-17]): a capa quase nítida e escurecida de fundo, com o degradê até o bloco de baixo (5.1), a letra com sombra suave a partir de ~150 px do topo e o bloco de baixo sem a miniatura da capa, com o título e o artista na margem. A linha atual repousa com o meio a ~253 px do topo (45,95% da área da letra entre a faixa do selo e o fim dela), onde o desenho a põe (o meio da tinta a ~255 px); o meio da área da letra a deixava ~24 px mais baixa. A área da letra termina 20 px acima do bloco de baixo (menos numa janela baixa, que precisa da altura). Enquanto a letra sincronizada segue a música, a linha seguinte nunca entra no esmaecimento de baixo (`columnBottom`): ele tem 71 px na janela de 600 e encurta, se preciso, para começar onde a seguinte termina, com as linhas auxiliares dela que cabem antes do fim da área; as que não cabem somem inteiras (na janela de 600, com linha auxiliar na atual e na seguinte, a segunda auxiliar da seguinte). Uma linha depois da seguinte que chegue ao esmaecimento some inteira, como no desenho, que mostra quatro linhas e depois só o fundo escurecendo até o título. Quando a seguinte não termina antes do fim da área (numa janela quadrada, com versos de três fileiras), ela aparece até onde cabe e some aos poucos ali, como nas outras formas: escondida inteira, deixava um buraco [dono, 2026-12-24: "cadê a próxima linha?"]. As linhas de cima vão até a barra de cima, sobre a faixa do selo enquanto ele não aparece, e somem aos poucos nela [dono, 2026-12-24]. A âncora da linha atual não muda por nada disso, e numa rolagem à mão valem as regras de sempre. Na coluna, o esmaecimento de baixo vale também quando a última linha da letra só entra nele, sem passar da borda: no fim da música, a linha depois da seguinte some do mesmo jeito (e sobe até a âncora no tempo dela). No lado a lado e no YouTube não: a última linha fica inteira, como o quadro 2 do lote 1 a desenha.
2. **Tocando, lado a lado** (820×560; lote 1, quadro 2):
   - capa nítida de 300×300 à esquerda (48 px da borda, 64 px do topo), com cantos de 10 px e sombra;
   - sob a capa: título (17 px), artista (15 px), barra de progresso e transporte;
   - a letra começa em x≈412, com 32 px;
   - não há divisória entre os dois lados.
3. **A passagem de 1 para 2 colunas**: não pode haver largura com layout quebrado. Como as duas disposições são diferentes (a capa só aparece no lado a lado), a regra é uma troca com animação curta, não um morph contínuo [autor]. A troca acontece no mesmo ponto em que o `surfaceFor` troca hoje (750 px): a camada da nova disposição entra em fade de 180 ms (`SWITCH_MS`), e o fundo troca de aparência (a capa quase nítida da coluna, a borrada do lado a lado) em fade cruzado no mesmo tempo, com a aparência antiga inteira por baixo até o fim. Uma volta no meio da troca (a janela que cruza os 750 px de novo antes do fim) desfaz o fade a partir da mistura que está na tela, sem pular para nenhuma das duas aparências. Nada disso anima com `prefers-reduced-motion`, nem na primeira medida da janela. Quem constrói tira capturas em 650, 700 e 760 de largura [revisto em 2026-12-23: seção 10.2 (a troca é a 640 px)] [substituído em 2026-12-24 por `docs/plans/2026-12-24-modos-da-janela.md`: uma árvore só, as peças vão de um lugar ao outro pelo botão, e arrastar a borda troca na hora].
4. **Barra** (o tamanho atual de `WINDOW_PRESETS.dock`/`DOCK_DEFAULT_HEIGHT`):
   - à esquerda, a capa de 46×46 com cantos de 8 px, a 11 px da borda, e o texto começando em 69 px, como no desenho (lote 1, quadro 3);
   - a linha atual com 17 px e peso 750, numa linha só, cortada com reticências;
   - sob ela, a próxima linha com 13 px em branco 50%, como no desenho; ela é uma linha da letra fora da atual e se mede como as outras linhas apagadas (≥ 1,6:1), então o véu da barra não escurece por ela;
   - à direita, anterior, pausa/tocar e próxima, mais o ícone de expandir, todos sempre visíveis (a regra do dono vale também na barra) [dono, 2026-12-17; antes só apareciam com o mouse em cima, e o desenho mostrava só a pausa]. Na largura padrão, a letra cabe no espaço que sobra, cortada com reticências;
   - o progresso tem 2 px e fica por dentro: começa depois da capa e termina antes da pausa, sem cruzar os cantos arredondados.
5. **Nada tocando** (lote 1, quadro 4 da esquerda):
   - mesmo formato do mini-player sem letra, `COMPACT_SIZE` (320×528), pela mesma máquina do `autoCompact`, com as mesmas regras de hoje [autor: hoje a janela fica do tamanho que tinha, e por isso apareceu o bloco de 600×600] [revisto em 2026-12-23: seção 10.2 (320 × 300)]:
     - ao ficar sem música, inclusive ao abrir o app ou sair do modo YouTube sem nada tocando, a janela vai para o formato compacto;
     - quando uma música começa, a janela volta ao tamanho que tinha, se o usuário não a redimensionou nesse meio tempo (`restoreStillValid`);
     - com a barra travada (`dockLocked`), a janela continua barra, com "Nada tocando" no lugar da letra;
   - fundo em gradiente com a cor de destaque da marca;
   - uma capa vazia de 200×200 com o ícone de nota;
   - "Nada tocando" em 20 px com peso 700;
   - "Toque uma música em qualquer player e a letra aparece aqui", em 14 px e branco 60%;
   - um botão branco em pílula, de 40 px, com o logo do YouTube e "Tocar pelo YouTube";
   - no topo, ✕, –, a fila e a busca (o desenho tem só a busca; a fila entra pelo motivo da 5.1, "Barra do topo").
6. **Sem letra** (320×528; lote 1, quadro 4 da direita) [revisto em 2026-12-23: seção 10.2 (320 × 488)]:
   - a capa nítida, de borda a borda, nos 320×320 de cima;
   - os ícones do topo por cima dela, com um gradiente escuro no alto;
   - embaixo, título (16 px), artista (14 px), a linha "Sem letra para esta música" (12 px, branco 60%), a barra de progresso e o transporte. O progresso fica ~17,5 px sob a linha de estado e a sobra de altura da janela fica sob o transporte, como no desenho (o transporte a ~51 px da borda de baixo em 320×528); com o botão "Tentar de novo", a folga acima do progresso cede até 7 px para caber;
   - enquanto o "Tentar de novo" pede a letra, a linha de estado continua numa linha só, com o indicador girando: "A letra não carregou · Tentando de novo…" (a frase inteira, "As fontes de letra não respondem. Tentando de novo…", fica na dica), e o botão fica travado, com a altura dele de 32 px. Antes, a frase inteira quebrava em duas linhas e espremia o botão a ~25 px. A galeria prende as duas medidas em `nolyrics-retrying`: a linha de estado com uma fileira de 16 px e o botão com 32 px.
7. **Estados da letra dentro da coluna** (lote 2, quadro 8). Todos mantêm o bloco de baixo:
   - **procurando:** indicador de 31 px girando e "Procurando a letra…" em 23 px (223 px de largura, como no desenho), com o meio do grupo a 41% da altura da área da letra, acima do meio, como no desenho (medido na escala do quadro);
   - **não carregou / tentando de novo** (um estado só no núcleo, que hoje cai na superfície sem letra): "A letra não carregou", "Verifique sua conexão" e o botão branco em pílula "Tentar de novo", que pede a letra de novo (`retry_lyrics`); enquanto o pedido roda, "A letra não carregou · Tentando de novo…" (5.2(6)). Aparece no formato do mini-player, como a tela sem letra, e não na coluna do desenho;
   - **letra sem tempo:** o selo "Esta letra não tem tempo" e todas as linhas em branco 85%, sem linha atual; a primeira linha começa 18 px abaixo da faixa reservada do selo (as maiúsculas ~40 px abaixo da linha de base do selo, como no desenho), com ou sem selo, e a faixa fica onde está na letra com tempo;
   - **instrumental:** a linha anterior, as bolinhas com a animação atual e a próxima linha, tudo no fluxo da letra. Na letra, as bolinhas têm 13 px e 27 px de centro a centro, e a que ainda não encheu é um disco de branco 35%, como no desenho; na barra ficam com as de hoje (10 px, 15 de centro a centro, anel vazio). A varredura da esquerda para a direita é a mesma nas duas.
8. **YouTube, letra ao lado** (lote 2, quadro 5):
   - o vídeo fica sob a barra do topo (encostado nela quando a janela tem só a altura do desenho; centrado com a linha de informação quando sobra altura, abaixo) e cresce com a largura da coluna dele, sempre 16:9 e no mínimo 480×270 [revisto em 2026-12-23: seção 10.1 (a janela abraça o conteúdo)];
   - sob o vídeo, numa linha só, o título e o artista à esquerda e o transporte à direita; embaixo, a barra de progresso;
   - à direita, o selo da sincronia e a letra, sobre o mesmo fundo. O selo fica 15 px abaixo do topo do painel, que é o do vídeo (no desenho, a caixa dele de 63 a 89 px do alto da janela, com o vídeo a 48; medida de novo nos pixels do quadro 5, de 15,8 a 42,1 px sob o topo do vídeo), ainda dentro da faixa reservada de 42 px, que a letra nunca ocupa. A linha atual repousa pelo **topo**, a 2,75 em do tipo da letra abaixo da faixa, e não pelo meio: assim a linha de cima fica logo sob o selo (as maiúsculas a ~35 px da caixa dele, como no desenho) quer a atual quebre em duas linhas, quer não. Pelo meio, a linha de cima de uma atual de uma linha só ficava meia linha mais baixa (~15 px a 1100);
   - se a janela for mais alta que o desenho, ele fica centrado na altura [dono, 2026-12-17]: o vídeo e a linha de informação descem metade da sobra (arredondada para baixo; o resto fica embaixo), e o painel (a faixa do selo e a letra) ocupa a mesma faixa do vídeo e da linha de informação, do topo do vídeo ao pé da linha de informação. O selo continua 15 px abaixo do topo do vídeo, como no quadro 5, a âncora da letra não muda, e o esmaecimento de baixo termina no pé da linha de informação. O resto da janela, acima e abaixo, é o mesmo fundo dela (as faixas que arrastam a janela). Numa janela com só a altura do desenho, a disposição é a de antes. Antes, o vídeo encostava na barra do topo, toda a sobra (~140 px a 960 × 600) ficava embaixo dele e a letra descia até o fim da janela. As "faixas" de antes do redesenho eram áreas com tinta diferente do resto. O redimensionamento livre, o tamanho lembrado (`lastPlayerSize`), o modo embaixo e os mínimos do `layout.ts` continuam, e a altura não trava, o que deixaria o modo embaixo fora do alcance do arrasto [autor]. Os mínimos são recalculados com a barra de 48 px [revisto em 2026-12-23: seção 10.1 (a janela abraça o conteúdo; o que sobra fica um terço em cima)].
9. **YouTube, painel embaixo** (fila, busca ou letra; lote 2, quadro 6):
   - vídeo, linha de informação, progresso e o painel ocupando o resto;
   - **fila:**
     - as já tocadas continuam na lista, como hoje (`queue.ts`), numa seção "Já tocadas" acima, com 60% de opacidade e as mesmas ações de hoje [autor];
     - seção "Tocando agora", com a música atual destacada e só o ícone de equalizador, no lugar do ✕, como no desenho: sem ↑ ↓ ✕ [desenho, lote 2, quadro 6; antes, "ela mantém as ações que tem hoje"];
     - seção "A seguir · N", em que N é o `upNextCount` de hoje, que já conta só as próximas;
     - cada linha de "A seguir" e de "Já tocadas" tem a miniatura de hoje (128×72), o título, "Artista · 3:53" e, à direita, ↑ ↓ ✕ em branco 60%;
     - abaixo do vídeo, a fila começa ~60 px abaixo dos tempos, como no desenho, com o que a altura do painel deixa: no mínimo do modo (painel de 146 px) a folga encolhe para caber o título da seção e uma linha inteira;
     - um botão que não se aplica, como ↑ na primeira, fica em 30%.
10. **Busca** (na coluna e no YouTube; lote 2, quadro 7):
    - campo de 36 px com cantos de 10 px e fundo branco 12%;
    - sem títulos de seção: os resultados ficam **na ordem do YouTube Music**, como manda o `AGENTS.md`. O desenho separava "Músicas" de "Vídeos", e isso mudaria a ordem [autor];
    - a linha de detalhe diz "Música · Artista · 3:47" ou "Vídeo · Canal · 12:40". O formato da miniatura, quadrada ou 16:9 como hoje, também distingue os dois;
    - o botão "+" é um círculo de 28 px com fundo branco 14%, em toda linha, nas duas janelas: na janela normal ele põe o resultado no fim da fila do Linea, sem abrir o modo YouTube e sem tocar nada (a pessoa o acha em "A seguir" ao abrir o modo); nas duas, ele vira ✓ por 1,5 s quando a fila o recebeu, e um toque enquanto o pedido roda ou enquanto o ✓ aparece não faz nada, para um toque duplo não pôr o item duas vezes [desenho, lote 2, quadro 7; substitui a decisão da revisão M6, de 2026-12-15, que tirava o "+" da janela normal];
    - numa linha de 374 px ou mais (o painel embaixo do vídeo; o painel ao lado dele a partir de 398 px) o "+" fica centrado na altura da linha, à direita, como no desenho; numa mais estreita (as linhas de 356 px da coluna, o painel ao lado do vídeo, as janelas de 320 px) ele fica na altura do título, 4,5 px acima do meio dela, para o círculo terminar antes da caixa do texto do detalhe, e a linha de detalhe usa a largura toda embaixo: com a miniatura de 128 px (regra do YouTube) não cabem os dois, e o detalhe desenhado ("Música · Josh Woodward · 3:47", 178 px) fica inteiro;
    - o campo começa 4 px abaixo da barra do topo, como no desenho (52 px do alto da janela); sob a faixa do vídeo, 12 px;
    - o bloco de baixo continua visível.
    - Estados da busca, no mesmo estilo dos da letra, com o texto de hoje: "buscando", "nada encontrado", "sem rede" e "a busca mudou".
11. **Estados do player do YouTube** (lote 2, quadro 9):
    - **carregando, falhou e vídeo bloqueado** aparecem na linha de informação sob o vídeo, no lugar do artista, como hoje (o título continua), com o texto de hoje [autor: o desenho os punha dentro do retângulo do vídeo, mas o `iframe` precisa continuar montado e visível, e nada pode ficar por cima dele; o retângulo continua sendo do YouTube];
    - "Carregando o vídeo…" tem o estilo do canal, como no desenho: 13 px, peso normal, branco 62%, com o indicador girando antes;
    - "falhou" e o motivo de um vídeo bloqueado são um alerta, como no desenho: branco, no peso do título (650), em 14,6 px (a frase desenhada tem ~280 px de largura);
    - **sincronia concluída:** "✓ Sincronizada" por 4 s, na faixa reservada do selo; "Sincronizada pelo áudio" fica no `aria-label` e no `title` [decisão do dono, 2026-12-17].

### 5.3 Textos

Todos os textos visíveis vêm do `i18n.ts`, com pt-BR completo. Muda um texto [autor]:
- `openPlayer`: de "Ou deixe o Linea tocar: YouTube" para **"Tocar pelo YouTube"** em pt-BR, e "Play with YouTube" em inglês;
- `playSomething`: ganha "e a letra aparece aqui".

A fila ganha as chaves "Tocando agora" (`nowPlayingSection`) e "Já tocadas" (`playedSection`). A tela sem letra ganha "Tentando de novo…" (`tryingAgain`, "Trying again…" em inglês), depois de "A letra não carregou ·" enquanto o "Tentar de novo" roda. A busca ganha "Música" e "Vídeo" na linha de detalhe; hoje já existem as chaves `songBadge` e `videoBadge`.

## 6. Como se verifica

- **Galeria completa:** o `scripts/snapshots.ts` tem uma captura para cada tela e estado da seção 5.2, em pt-BR e no tamanho real, com as larguras 650, 700 e 760 da troca e a linha auxiliar.
  - O que nenhum pixel diz a galeria lê no DOM (`Shot.dom`): a aparência do fundo, um nome acessível, a altura de uma linha que não pode quebrar, a linha seguinte da coluna inteira fora do esmaecimento ou, sem lugar para ela toda, com as fileiras que cabem. Em toda captura, a linha de cima da atual: cada fileira do texto dela que cabe inteira entre o topo da área e a linha atual aparece, a primeira fora do esmaecimento de cima, e as capturas feitas para ela (em uma, duas e três fileiras, a 960 × 600 e a 810 × 536) conferem as fileiras. No começo da música (coluna, lado a lado e YouTube ao lado, e na coluna com a introdução instrumental e da direita para a esquerda), a primeira linha fora do esmaecimento e a segunda na âncora; com uma primeira linha alta demais para o lugar (longa, com linhas auxiliares, ou a de duas fileiras ao lado do vídeo a 960 × 600), a primeira no fim do esmaecimento e a segunda abaixo da âncora. No YouTube ao lado, o topo do vídeo e o do painel iguais, a sobra acima do vídeo e a de baixo da linha de informação iguais (±1 px), e a letra terminando no pé da linha de informação.
  - A troca de fundo não é mais lida no meio [2026-12-24]: entre as formas a capa vai por cima dele (`docs/plans/2026-12-24-modos-da-janela.md`, fatia 2), e arrastar a borda troca na hora (fatia 3).
  - As fixtures passam a usar capas reais com licença CC BY 4.0, as mesmas dos desenhos: as seis capas de Josh Woodward do `landing/assets/covers/` do repo antigo (Dirty Wings, Ashes, The Beautiful Machine, Per Aspera, Addressed to the Stars e Standard Deviations; originais em joshwoodward.com). Elas são copiadas para as fixtures, reduzidas, com o crédito num arquivo de atribuição.
  - Cada tela é capturada com uma capa escura (Dirty Wings ou Per Aspera) e com uma clara (The Beautiful Machine).
- **Contraste medido** nas capturas, contra o pior pixel de fundo atrás do texto:
  - os pisos são por fundo: cada fundo (o borrado e o da coluna) tem os seus, e a galeria mede cada texto pelos pisos do fundo atrás dele (`data-floors`);
  - no fundo borrado (lado a lado, YouTube, barra, sem letra): linha atual ≥ 4,5:1; controles e título ≥ 3:1; linhas inativas ≥ 1,6:1, para que sejam legíveis, mas recuadas [autor]. A próxima linha da barra (branco 50%, como no desenho) é uma linha da letra fora da atual e se mede como inativa, não como título;
  - na coluna, os pisos vêm do desenho aprovado (`coluna-capa-nitida.png`), e não do 1,6:1: o pior fundo dele é a lua branca de Dirty Wings sob o brilho 0,58 e o preto mais leve do degradê (20%), cinza 0,464 (117 de 255 no desenho, junto às primeiras linhas). Ali, as linhas inativas do desenho (branco 45%) ficam em 2,18:1, e cada piso é o que o alfa dele dá sobre esse fundo, arredondado para baixo: atual ≥ 4,5:1 (4,52), controles e título ≥ 2,7:1 (branco 60%: 2,71), inativas ≥ 1,65:1 (branco 28%: 1,66). As linhas da coluna ficam acima disso (45%: 2,18; 42%: 2,08; 31,5%: 1,76);
  - texto de cor própria tem o seu próprio piso: o motivo de um item da fila que não toca, em laranja, vale o piso de controles e título onde o branco 60% vale, e, numa linha acesa, o piso derivado dela (abaixo). É um laranja só, #f6c598: o mesmo tom do #f0a35b de antes, em 78% de luminosidade, o mais escuro dessa família que vale os dois (2,87:1 sobre a lua do desenho). O véu também o confere;
  - uma linha acesa das listas (o item atual da fila, a linha sob o ponteiro) guarda as tintas desenhadas (título branco, detalhe 62%, controles 60%) sobre o realce dela (branco 10%). O piso dela vem do piso do papel, como o da linha auxiliar: o branco no alfa do piso, sobre o realce posto no cinza mais claro em que o piso do papel vale exato, arredondado para baixo (na galeria, os papéis `lit-meta`, `lit-control` e `lit-inactive`: 2,58, 2,58 e 1,49:1 no fundo borrado; 2,36, 2,36 e 1,53:1 na coluna). Ela vale onde o piso do papel vale e nunca pede véu a mais: o realce é parte do desenho;
  - a linha auxiliar mede-se pelo piso derivado da linha dona (5.1);
  - cada tela com texto que recua também é capturada sobre uma capa quase branca gerada (245, 244, 240), o pior caso do véu; as do modo YouTube, também sobre uma miniatura 16:9 gerada com áreas brancas atrás do topo do painel e da faixa (`thumbnail-16x9.jpg`), que testa o véu na forma da miniatura.
- **Medição óptica:** margens iguais entre grupos iguais, nada cortado sob a barra do topo e nada cruzando os cantos.
- **Janela real:** as capturas da janela de verdade no Mac do CI (`scripts/macos/capture-modes.sh`) e no Linux, nos modos que já existem.
- **Aprovação do dono:** antes do merge, uma página com cada captura ao lado do desenho equivalente. O dono aprova vendo as imagens. Depois disso, o teste ao vivo no Mac dele.
- Os testes de comportamento atuais (`bun test`, e2e) continuam passando sem mudança de expectativa, exceto onde um texto ou uma contagem mudou de propósito (5.3).

## 7. Decidido pelo dono

- A fila mostra a miniatura de cada item em 128×72, a mesma da busca (2026-12-15, `docs/plans/2026-12-08-fase1-player-youtube.md`, na Task 9).
- A régua é o Apple Music (2026-12-16).
- Os controles e os metadados da música ficam sempre visíveis, nunca só com o mouse (2026-12-16).
- Os lotes 1 e 2 dos desenhos estão aprovados ("parece bom, segue", 2026-12-16).
- O trabalho é um PR próprio, depois do merge do PR #10 (2026-12-16).
- 2026-12-17: na coluna, a capa fica quase nítida atrás da letra (blur 2,5 px, brilho 58%, degradê escuro até o bloco de baixo), e o bloco de baixo não repete a capa.
- 2026-12-17: o selo da sincronia diz só "Sincronizando" e "Sincronizada"; a frase inteira, com o passo, fica no `aria-label` e no `title` dele.
- 2026-12-17: a barra do topo da janela normal tem o ≡ da fila, que abre a mesma lista da fila do modo YouTube, como painel no lugar da letra; tocar um item entra no modo YouTube (5.1, "Barra do topo").
- 2026-12-17: a barra mostra anterior, pausa/tocar, próxima e expandir o tempo todo; o desenho tinha só a pausa (5.2(4)).
- 2026-12-17: o selo da sincronia mantém a faixa reservada: a letra não se move quando ele aparece ou some; o desenho da sincronia concluída punha a letra logo abaixo dele (5.1, "Selos").
- 2026-12-17, no teste ao vivo do modo YouTube ("tá torto"): a letra não começa baixa demais. A linha de cima da atual nunca some (o que dela cabe sob a faixa do selo aparece, as últimas fileiras quando ela quebra), e a primeira linha da música fica no lugar da linha de cima, com a segunda já na âncora (5.1, "Letra").
- 2026-12-17, no mesmo teste: no YouTube ao lado, o vídeo, a linha de informação e a letra ficam centrados na altura da janela, com a sobra dividida acima e abaixo, e a letra ocupa a mesma faixa do vídeo e da linha de informação (5.2(8)) [revisto em 2026-12-23: seção 10.1].

- 2026-12-23, no segundo teste ao vivo do modo YouTube ("tem muito espaço vazio ainda"): a janela abraça o conteúdo, e as telas da seção 10 mudam junto. Substitui a decisão de 2026-12-17 de centrar o vídeo, a linha de informação e a letra na mesma faixa.

## 8. Escolhas do autor para o dono conferir

1. Decidido pelo dono em 2026-12-24: em uma coluna a letra é centralizada; ao lado da capa ou do vídeo, alinhada à esquerda.
2. Decidido pelo dono em 2026-12-17 (seção 7): o selo da sincronia ocupa uma faixa reservada, e a letra não se move.
3. "Nada tocando" usa o formato do mini-player (320×528) [revisto em 2026-12-23: seção 10.2 (320 × 300)].
4. Na passagem de 1 para 2 colunas há uma troca com animação, não um morph contínuo.
5. Os textos novos: "Tocar pelo YouTube" e "…e a letra aparece aqui".
6. O redesenho vem antes do plano 6, e o plano 6 é reapontado.
7. Os pisos de contraste são por fundo (seção 6). No fundo borrado, as linhas inativas valem 1,6:1, a próxima linha da barra inclusive. Na coluna, os pisos vêm do desenho aprovado: as inativas valem 1,65:1, e os controles e o título, 2,7:1, o que o branco 60% do desenho dá sobre o pior fundo dele. As linhas acesas das listas e a linha auxiliar têm pisos derivados do piso do papel delas.
8. Decidido pelo dono em 2026-12-17 (seção 7): a barra mostra anterior, pausa/tocar, próxima e expandir o tempo todo. O desenho tinha só a pausa.
9. Na busca não há seções: fica a ordem do YouTube Music, e o tipo aparece na linha de detalhe.
10. Os estados do player (carregando, falhou, bloqueado) ficam sob o vídeo, não dentro dele, no lugar do artista, como o código faz hoje (`PlayerStrip.svelte`). O texto desta spec dizia "no lugar do título"; a Decisão 1 do plano de implementação (`docs/plans/2026-12-16-redesenho-visual.md`) manteve o comportamento de hoje, e a 5.2(11) foi corrigida.
11. Decidido pelo dono em 2026-12-15 (seção 7): a fila tem miniaturas de 128×72, as mesmas da busca, maiores que nos desenhos; o YouTube pede pelo menos 120×70 para uma miniatura que começa a tocar.
12. A fila mostra as já tocadas numa seção própria, mais apagada.
13. No YouTube, a janela continua redimensionável, sem travar a altura, e a sobra é o próprio fundo: ao lado do vídeo, dividida acima e abaixo do desenho centrado (decidido pelo dono em 2026-12-17, seção 7); embaixo dele, o painel ocupa o resto [revisto em 2026-12-23: seção 10.1 (a altura acompanha a largura ao soltar a borda)].

## 9. Fica para quem construir

- Os valores finos: a curva do véu por luminância, as durações das animações e o espaçamento exato dentro das listas. A régua são os desenhos e a seção 6.
- Os glifos exatos dos ícones, no estilo de traço da 5.1.
- Como reorganizar `PlayingTwoCol.svelte`, `PlayerChrome.svelte`, `DockBar.svelte` e os do `src/player/`: dividir ou não os componentes, desde que o comportamento e os testes continuem.

## 10. Revisão de 2026-12-23: sem espaço vazio

O dono testou o modo YouTube a 960 × 600 e disse: "tem muito espaço vazio ainda". Pediu a revisão de todas as telas e escolheu, sobre os desenhos, a opção A (a janela abraça o conteúdo). Os desenhos são `assets/2026-12-16-redesenho/lote3-youtube.png` e `lote3-outras-telas.png` (arte de Josh Woodward, CC BY 4.0). **Onde esta seção contradiz as anteriores, vale esta.**

**Por que sobrava:** o vídeo é 16:9, então a largura da janela limita a altura dele. A 960 × 600 o conteúdo tem 412 px e a área livre 552. Dividir os 140 px de sobra em cima e embaixo não a elimina. O portão da galeria só exigia que as duas sobras fossem iguais e nunca limitou o tamanho delas.

**Abordagens:** A, a janela acompanha o conteúdo (sem sobra; a altura muda sozinha ao soltar a borda) [dono]; B, o conteúdo preenche a janela no tamanho que ela tiver (não mexe na janela, mas ainda sobra). A B vale onde a janela não pode mudar: tela cheia, maximizada ou sistema que recusa o pedido.

### 10.1 Modo YouTube, letra ao lado

- **Altura da janela** = barra do topo (48) + vídeo + vão (13) + linha de informação (72) + 20 embaixo. A 960 de largura: 48 + 327 + 13 + 72 + 20 = 480. O vídeo encosta na barra do topo. O tamanho inicial passa a ser 960 × 480, e um tamanho salvo é ajustado ao abrir o modo (960 × 600 vira 960 × 480).
- **Quando ajusta:** só depois que a pessoa solta a borda, nunca com o botão do mouse apertado. Mudou a largura (ou as duas medidas): a altura acompanha. Mudou só a altura: a largura acompanha, e tudo cresce ou encolhe junto. Só o arrasto da borda que a pessoa fez e terminou conta (10.4). O resultado sempre cabe na área útil da tela: quando a conta pede mais que ela, vale o maior tamanho que abraça o conteúdo ali (10.4).
- **Ao lado a partir de 760 px** de largura (antes 800), com largura/altura ≥ 1,3; o painel cede até 248 px para o vídeo manter os 480.
- **Embaixo** (as outras janelas): a altura nunca fica abaixo da que dá ao vídeo a largura inteira, para não haver faixas dos lados. Os mínimos do YouTube (480 × 270) e os do painel continuam.
- **A letra usa a altura toda** à direita, da barra do topo até o fim da janela, com duas linhas antes da atual quando couberem. A faixa reservada do selo continua, no alto do painel.
- **Janela que não pode mudar** (`lote3-youtube.png`, B e tela cheia): quando há altura, os controles descem para baixo da barra de progresso, como no lado a lado (título 17 px, artista 15 px, transporte centrado); o painel cede até 320 px para o vídeo crescer; os textos e os controles crescem até 1,25× com o vídeo. O que ainda sobrar fica um terço em cima e dois terços embaixo.

### 10.2 As outras telas

- **Fundo borrado:** as partes cinza ou brancas da capa ganham a cor dominante dela (medida na capa inteira, também no YouTube, que só mostra o meio dela), a 50%, e o brilho desce de 0,58 para 0,40. Uma capa inteira sem cor (preto e branco) continua neutra. Os pisos de contraste da seção 6 continuam valendo sobre o fundo já colorido.
- **YouTube sem letra:** no lugar da frase no meio do painel, "Sem letra para esta música" no alto e, embaixo, "A seguir · N" com os itens da fila e as ações de hoje. Sem próximos na fila, fica a frase. "A letra não carregou" não muda.
- **YouTube com a fila vazia:** o modo abre na busca, e o retângulo do vídeo mostra a capa vazia (a nota), não um bloco preto.
- **Janela normal:** o lado a lado entra a partir de 640 px (antes 750).
- **Nada tocando:** 320 × 300, sem a capa vazia de 200 px: a nota de 44 px, o título, a frase e o botão. Com a busca ou a fila aberta, 320 × 528; ao fechar, volta.
- **Sem letra:** 320 × 488, com "Artista · Sem letra" numa linha (o artista é que corta). Com a busca ou a fila aberta, ou com "Tentar de novo", 320 × 528.

**Não mudam:** a coluna com a capa nítida, a barra, as linhas da busca e da fila.

### 10.3 Como se verifica

- Um portão de faixa vazia substitui o de sobras iguais: em toda captura do modo YouTube e do lado a lado, nenhuma faixa vazia acima ou abaixo do conteúdo passa de 10% da altura da janela, e nenhuma faixa ao lado do vídeo passa de 16 px (ao lado, até o painel). Embaixo, o vídeo começa no pé da barra e o painel termina no pé da janela. O mesmo limite vale numa varredura da função de layout, de 480 a 1920 de largura.
- A galeria ganha 1280 × 800 e 1440 × 900, no modo YouTube e no lado a lado.
- O dono vê a galeria e testa ao vivo antes do merge.

### 10.4 Medidas acertadas na implementação

- **Arrasto durante a abertura:** quem puxa a borda enquanto o modo ainda abre tem o mesmo ajuste ao soltar, a partir do tamanho em que o modo abriu. Antes, a janela ficava no tamanho do arrasto, com a faixa vazia. Um clique sem arrasto nunca ajusta nada.
- **Que tamanho conta:** o Linea só lembra um tamanho, e só solta a barra travada, por causa de um arrasto da borda que a pessoa fez e terminou. O do modo YouTube é lembrado ali, com a medida em que a janela ficou depois do ajuste; a barra travada só é solta por um arrasto que a deixe mais alta que uma barra. Não conta um tamanho dado pelo programa ou pelo gerenciador de janelas, outra tela ou outra escala, nem a janela maximizada, encaixada, em tela cheia ou minimizada: ali o conteúdo preenche a janela, e nada é guardado.
- **Abrir, fechar e reabrir em seguida:** a janela só se move para o último pedido. Sair do modo não guarda nada: só volta ao tamanho de antes, mesmo que a janela tenha sido escondida ou minimizada no modo.
- **Lado a lado a 700 px:** o desenho deixa 22% da altura vazia embaixo, acima do limite de 10% da 10.3. Vale o limite: a capa cresce (288 px, no lugar de 256) e fica mais baixa. Janela com 640 px ou mais, mas quase quadrada ou alta demais para isso, fica na coluna.
- **Janela muito grande e quase 4:3** (mais de 1250 px de largura, mais alta que a disposição embaixo com o vídeo na largura toda): a letra vai para embaixo. Ao lado, por mais que o painel cedesse, sobrariam mais de 10%.
- **O painel ao lado** só cede até 248 px quando o vídeo precisa disso para manter os 480 ou a faixa vazia passaria de 10%.
- **Busca e fila nas larguras novas:** a miniatura não pode ficar menor que 120 × 70 (regra do YouTube). No lado a lado, a lista tem no mínimo 288 px, mesmo a 640, e avança sobre as margens da letra. Num resultado com menos de 296 px (o painel do YouTube abaixo de 320 px e a lista a 640), o + vai para baixo do texto, para o título caber, e o canal continua, cortado com reticências. Na fila o canal sempre aparece, com três ou quatro letras no painel de 248 px. Na busca ele só some numa linha com menos de 240 px (esse mesmo painel): o tipo e a duração já tomam a linha toda. O título e o canal inteiros estão sempre no `title` e no nome da linha.
- **O pé da letra** (lado a lado e modo YouTube): o esmaecimento de baixo só esconde a fileira que a borda cortaria, e o resto derrete por igual até o fim da área. A própria linha atual nunca derrete: se couber na área, aparece inteira, mesmo com quatro fileiras a 480 × 536. Antes ele escondia sempre uma fileira inteira, e sobravam 60 px vazios a 960 × 480. A coluna não muda.
- **O alto da letra** (lado a lado e modo YouTube) [dono, 2026-12-23]: derrete como o pé. As linhas de antes sobem até o topo da área e somem ali, com o mesmo esmaecimento: só a fileira que a borda cortaria não é desenhada, e o resto derrete por igual, com o mesmo desfoque de ~1,2 px da segunda linha de distância em diante. Sem selo, a faixa dele é da letra, que vai até a barra do topo; com selo, a letra derrete sob ele. O selo não move linha nenhuma ao aparecer ou sumir. A linha logo antes da atual não derrete enquanto couber, a atual nunca derrete, e no começo da música, sem linha anterior, nada muda. Antes, a primeira linha que não coubesse sumia inteira e a faixa do selo ficava sempre vazia: a 960 × 480 sobravam 58 px entre a barra e a letra. Na coluna vale o mesmo, sob a faixa do selo.
- **Nada corta a letra no alto** [dono, 2026-12-24], nas três telas, parada ou andando: só a máscara termina o texto ali (`openHead`). A fileira que cruza o topo não é desenhada, nem uma migalha dela, e o resto sobe de nada a inteiro ao longo de ~1,75 fileira. Durante a passagem a subida nunca tem menos que o vão entre duas linhas, e onde nada derrete em repouso ela entra e sai pela borda junto com a lista: nenhuma linha perde nem ganha luz com a lista parada. A linha de cima da atual fica inteira quando cabe; quando quebra e uma fileira dela cruza o topo, a fileira seguinte é a que derrete. Rolada com a mão, a letra derrete desde a própria borda. Antes, as fileiras da linha de cima que não cabiam saíam por um recorte reto, e na coluna sobrava uma tira de letras cortadas ao meio.
- **Altura da linha atual ao lado do vídeo:** num painel com menos de 320 px as linhas quebram, e a atual desce o bastante para as duas anteriores caberem inteiras (de 3,5 a 6,2 vezes a letra), como no desenho da janela média.
- **Letra embaixo do vídeo, na altura mínima:** a letra diminui até 22 px, para a linha anterior e a seguinte aparecerem com a atual. No tamanho cheio só a atual cabia, no meio de um painel vazio. Com mais altura, volta ao tamanho dela.
- **Sem letra:** o progresso fica 12 px sob o artista, para os 488 px fecharem sem sobra.
- **O player do YouTube** só é montado quando se pede o primeiro vídeo; até lá, a capa vazia está no lugar dele, e nada fica por cima do player.
- **Wayland** não diz quando a pessoa solta a borda nem deixa a janela se mover: ali a janela não se ajusta ao conteúdo, e uma pausa no arrasto vale como o fim dele, para lembrar o tamanho e soltar a barra travada. O conteúdo só preenche bem o tamanho que ela tiver a partir de certa altura (a 480 × 423 o painel embaixo do vídeo teria 33 px), então o mínimo do modo ali é 480 × 536, no lugar de 480 × 423, e ele abre a 960 × 536.
- **Tela pequena:** quando o tamanho ajustado não cabe na área útil, a janela vai para o maior que cabe: ao lado do vídeo se a área tem 760 px de largura (759 × 450 numa tela de 720 px de altura vira 760 × 423; 1100 × 480 numa de 1024 px de largura vira 1024 de largura), senão embaixo. O tamanho lembrado passa pela mesma conta ao abrir o modo. A janela nunca fica com faixa vazia por ser grande demais para a tela.
- **A janela que cresce fica na tela:** todo tamanho que o programa dá (o ajuste, a entrada no modo, o mini-player que abre a busca, a barra que se expande) recua a janela pelo que ela cresceu além da área útil, e só por isso. Uma janela que a pessoa deixou em parte para fora continua para fora no mesmo tanto.
- **Lado a lado sem artista:** a linha dele fica reservada, para a faixa embaixo não passar de 10%.
- **A abertura** [dono, 2026-12-24]: a primeira coisa que a pessoa vê já é a tela certa, no tamanho certo. A janela nasce escondida e aparece uma vez só, quando a primeira tela está decidida e a janela já tem o tamanho dela. Quem decide é um lugar só (`src-tauri/src/opening.rs`):
  - o modo YouTube pedido abre nele, sem esperar mais nada;
  - "Nada tocando" só depois da primeira resposta do leitor de players do sistema, que tem 1 s para isso;
  - com uma música tocando, a janela espera a letra por no máximo 600 ms, contados do início do processo: um app que não aparece parece travado. Letra em cache, ou que chega a tempo, já é a primeira tela. Passado o prazo, a janela abre no tamanho da tela com letra, com a capa, o título e "Procurando a letra…"; se no fim não houver letra, ela encolhe como em qualquer troca de faixa. A barra travada não espera a letra, porque tem o mesmo tamanho com e sem ela;
  - o que muda enquanto a janela toma o primeiro tamanho (uma letra que chega, o modo YouTube que abre) é guardado, e a janela toma o tamanho do último estado antes de aparecer: a tela e o tamanho são sempre do mesmo estado;
  - quando a letra chega depois, a janela volta ao alto de sempre: 600 × 600 ou o tamanho lembrado;
  - se a página não disser em 10 s que está pronta, a janela aparece assim mesmo, para o app nunca ficar aberto sem janela.
- **A letra certa entre as duas fontes:** cada resposta passa pelo título, pelo artista e pela relevância antes da escolha. Uma letra de outra música nunca vence a certa, e só uma letra que passa encurta a espera da abertura.
- **A janela escondida:** a página sabe que ninguém a vê e para de desenhar, nos três sistemas (no Windows, o WebView2 só sabe disso porque o app avisa). Na volta, a letra já está na linha certa, sem deslizar. Se a janela cresceu escondida, volta inteira na tela.
- **A troca de linha** [dono, 2026-12-24] é um movimento só: a lista desliza e a luz passa da linha que sai para a que entra ao mesmo tempo, com a mesma curva e a mesma duração (a mola `smooth` de `motion.ts`, ~0,52 s; `src/lib/lineStep.ts`). O esmaecimento do alto e do pé e as linhas que uma borda esconde vão junto. Linhas rápidas partem de onde a lista está. Ir para a linha vizinha sempre desliza, para a frente ou para trás, seja a música que anda ou o relógio do player que se corrige, por menos frequentes que sejam as leituras dele. Vai direto, sem deslizar: o toque numa linha (a vizinha também) ou no progresso, um pulo de várias linhas, a primeira posição, outra música, o redimensionamento, a fonte que chega, a janela escondida e o `prefers-reduced-motion`. A lista e a luz são uma decisão só: quando a lista vai direto, a luz também vai, e fora de uma troca de linha nada na letra se anima. A rolagem com a mão para o movimento onde ele está, e enquanto a pessoa rola a letra a luz troca de linha na hora, sem a lista.
