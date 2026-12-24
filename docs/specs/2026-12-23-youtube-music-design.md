# YouTube Music dentro do Linea (design)

Data: 2026-12-23. **[dono]** foi decidido pelo dono; **[autor]** é escolha minha, que ele pode corrigir; **[medido]** vem do teste da seção 3.

Substitui o player do quadro (`docs/plans/2026-12-08-fase1-player-youtube.md`) e o login do PR #17. Desfaz, só para o YouTube Music, a decisão de 2026-12-05 de não ter login nem motor próprio. Spotify, Apple Music e o resto continuam só acompanhados.

## 1. Intenção e porquê

O dono usou o player do quadro e pediu quatro coisas: suas recomendações, tocar com a janela minimizada, o vídeo sem a interface do YouTube por cima e música que não acaba no fim da fila. O player incorporado não dá as duas primeiras, e a terceira só em parte.

A régua dele: "uma experiência extremamente simples para o usuário com o feel premium; se parecer feito de qualquer jeito não vai funcionar".

**A pessoa abre o Linea, clica numa capa e a música toca.**

## 2. A experiência [dono: protótipo aprovado]

A referência é `assets/2026-12-23-youtube-music/prototipo.html` (clicável; capas de Josh Woodward, CC BY 4.0).

1. **Início.** Sem boas-vindas nem configuração: busca no alto e prateleiras de capas, já na primeira abertura e sem login. O fundo tem a cor da capa sob o cursor.
2. **Entrar.** Sem login, uma pílula de vidro embaixo: "Veja aqui as suas músicas do YouTube Music" e **Entrar**. Some para quem entrou. Abre uma folha dentro da janela do Linea, com cabeçalho nosso e a página de login do Google. Fecha sozinha quando a pessoa entra.
3. **Início de quem entrou.** Saudação pela hora e as prateleiras da pessoa, com os títulos que o YouTube Music dá.
4. **Tocar.** A música toca na forma em que a janela está (abaixo, **Formas da janela**). Em duas colunas, a capa clicada cresce até o lugar dela, e a letra entra ao lado. A casinha volta ao início: a capa volta para a prateleira e a música continua.
5. **Minimizar** só minimiza, e a música continua. O mini-player de vídeo saiu.
6. **Reprodução automática** ligada, com botão na fila que o Linea lembra. O que entra com + toca antes das automáticas; escolher uma música na busca ou no início troca as automáticas; desligar tira as que esperam; limpar a fila não muda o botão; 5 músicas seguidas que não tocam param a fila com um aviso. [dono]

**Qual tela abre** [dono, 2026-12-23]: ao abrir o app sem nada tocando, o Início. Com algo tocando em qualquer player, a letra, como hoje, e a casinha leva ao Início. O que ficou pausado antes de abrir, como o vídeo de uma aba, não conta como tocando. Fechado como barra e sem nada tocando, também abre no Início, e tocar leva à barra. Quem foi ao Início pela casinha fica nele até escolher. Quando outro player para, fica a tela compacta "Nada tocando", com o botão que leva ao Início: a janela, que está sempre na frente, não cresce sozinha.

**Fechar (X)** [dono, 2026-12-23]: continua parando a música, como decidido em 2026-12-08. Só minimizar mudou.

**Cartões de álbum, playlist e mix** [autor]: são a maior parte do Início de quem entrou (medido: 29 de 53) e tocam como os de música. O clique toca a primeira faixa, e as outras entram na fila como escolhidas.

**Clipe ou capa** [autor]: com clipe, o vídeo; faixa só de áudio mostra a nossa capa no mesmo lugar, nunca um vídeo parado.

**Formas da janela** [dono, 2026-12-24; prévia aprovada em `assets/modos-da-janela.html`]: uma coluna, duas colunas e a barra, para qualquer player, cada uma com o seu botão. Tocar, passar de música e escolher na busca ou na fila não mudam a forma. Trocar de forma nunca pausa, recarrega nem perde o ponto. O Linea lembra a última forma e o tamanho de cada uma. Em duas colunas, **Música** mostra a capa e **Vídeo** mostra o clipe; escolher Vídeo em uma coluna abre as duas. Não há mais um "modo YouTube" de que se sai. Plano: `docs/plans/2026-12-24-modos-da-janela.md`.

**Botão Música | Vídeo** [dono, 2026-12-24]: quando a faixa de áudio tem clipe, ou o contrário, um botão troca entre os dois sem perder o ponto da música, e o Linea lembra a última escolha. Só aparece quando o par existe. As durações diferem: a posição se converte pelo que a resposta der (`segmentMap`); sem isso, a mesma posição, limitada à duração. A troca não é música nova, nem na fila nem na reprodução automática.

**Anúncios** (sem Premium): o Linea não bloqueia, não pula e não esconde. O anúncio aparece com os controles do YouTube, a letra espera e o Linea diz "Anúncio" no lugar do artista. Onde ele fica [dono, 2026-12-24]: em duas colunas, no lugar do clipe ou, em Música, no da capa; em uma coluna, no da letra (com a busca ou a fila aberta, acima delas); sem letra, no da capa; no Início, no canto de baixo à direita, acima da barra da música. A barra não cresce: só diz que há um.

### Regras de acabamento [dono]
1. **Nenhuma página do YouTube Music aparece crua.** A página só fica à vista quando mostra apenas o vídeo. Qualquer falha tem mensagem nossa, com uma ação. A única página de terceiros à vista é a do Google, na folha de entrar.
2. **Nada vazio, piscando ou pulando.** O espaço nasce no formato final. O último Início fica guardado e aparece na hora.
3. **O dono aprova cada tela no app rodando** antes de ela ser dada como pronta.
4. Título, controles e progresso sempre visíveis; nenhuma sobra de espaço (regras que já valem).

## 3. O que foi medido

Sonda `src-tauri/examples/ytm_probe.rs`, branch `spike/ytmusic-engine`:

| | Linux (sem login) | macOS (com a conta do dono) | Windows |
|---|---|---|---|
| Toca dentro da janela | sim | sim | falta: a máquina do CI recebe a tela anti-robô |
| Só o vídeo, tocando e pausado | sim | sim | falta |
| Acompanha o tamanho e a troca de música | sim | sim | falta |
| Minimizado, escondido e fora da janela | sim, no tempo do relógio | sim, 25 s cada | falta |
| Anúncio | aparece, com o botão de pular | nenhum, em 2 músicas | falta |
| Login continua depois de fechar | não medido | sim | falta |
| Início e músicas parecidas (50), sem conta | sim | sim | sim |
| Início **da conta** | não se aplica | sim, mas só pelos pedidos da própria página | falta |

- No macOS o identificador padrão do WKWebView recebe "não está otimizado para seu navegador"; com o do Safari a página abre.
- O vídeo só enche o lugar com segurança na camada do topo da página (`popover`): um ancestral com `transform` desloca o `position: fixed`. O conserto passou no Linux; falta repetir no macOS.
- Um pedido feito pelo nosso script com a sessão da página volta 200, mas **deslogado** (`logged_in: 0`), com o Início genérico. O da conta vem no pedido que a própria página faz (`logged_in: 1`) e nos dados das prateleiras que ela monta (5 prateleiras: 20 músicas, 22 álbuns, 7 playlists e 4 vídeos).
- Ao abrir logada, a página já chega com a última música carregada, pausada. O Linea nunca a toca sem um clique.
- O login por código do YouTube de TV funcionou, mas a página para de tocar minimizada. Fora.

## 4. Abordagens
1. **A página do YouTube Music como motor, com a tela do Linea** (escolhida) [dono].
2. O player incorporado: sem recomendações, e as políticas dele proíbem tocar minimizado.
3. Extrair o áudio e o vídeo: os termos proíbem baixar, e quebra com frequência.

## 5. Como funciona
- **A página** é um webview filho da janela principal, com `music.youtube.com`. Não tem acesso a nenhum comando do Linea: o Rust pergunta, ela responde.
- **Um dono por decisão.** A fila é do `YouTubePlayer` (`linea-core`), que já existe; a página só toca o que ele manda e nunca avança sozinha. A busca continua a do Rust. Início e músicas parecidas vêm da página, porque dependem da conta.
- **O que depende da conta sai do que a própria página pede e recebe.** O Linea lê a resposta dentro da página e não monta pedido com a sessão da pessoa, porque isso exigiria ler um cookie. Ele não lê, guarda nem registra cookie, senha, token, nome, e-mail ou foto. Sabe só se há alguém logado.
- **O Início guardado** (títulos, artistas, ids e endereços de imagem) fica no computador e é apagado ao sair. Nunca vai para o log.
- **A página só existe quando precisa:** nasce ao abrir o Início ou tocar. Quem só acompanha outro player não paga por ela.
- **A página fica por cima de tudo na janela** (é um webview filho). Por isso sai da vista no Início, com a folha de entrar aberta e em qualquer tela que não seja a de tocar.

## 6. Riscos aceitos [dono: informado em 2026-12-23]
- Os termos do YouTube proíbem acesso automatizado e contornar partes do serviço; controlar a página e esconder partes dela pode ser enquadrado aí. O YouTube pode pedir a retirada.
- Uma mudança no site pode quebrar o player até uma versão nova. O modo Acompanhar não depende dele.

## 7. Fora
Biblioteca, abrir a página de um álbum ou playlist, editar playlists, curtir, várias contas, letra do YouTube Music, baixar, login de TV, e tocar Spotify ou Apple Music dentro do Linea.
