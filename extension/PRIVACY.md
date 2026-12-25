# Privacidade da extensão do Linea

Vale para a extensão "Linea: letras no YouTube", no Chrome e no Edge. [English below](#privacy-of-the-linea-extension).

**Em uma frase:** a extensão conta ao app Linea, no seu próprio computador, qual vídeo do YouTube está tocando e onde ele está na tela. A extensão não manda nada para a internet, nem para nós, nem para terceiros.

## Só com o seu sim

Ao ser instalada, a extensão abre uma página que diz o que ela lê, para onde isso vai e para quê. Enquanto você não apertar "Concordo", nenhum código dela entra nas páginas do YouTube e nada é lido nem mandado, nem ao app. Fechar a página ou escolher "Agora não" vale como não.

Você pode mudar de ideia quando quiser: clique no ícone do Linea na barra do navegador e depois em "Desligar a extensão". Ela para na hora de ler, também nas abas abertas, e a última coisa que o app recebe é o aviso de que o vídeo saiu, para a letra sair dele.

## O que ela lê

Só nas páginas de `www.youtube.com` e `music.youtube.com`, e só enquanto há um vídeo nelas:

- o código do vídeo, o título, o artista ou canal e a duração;
- a posição, a velocidade, se está tocando ou parado, e se o que passa é um anúncio;
- o tamanho e o lugar da janela do navegador, da área útil da tela e do vídeo, o zoom da página, se ela está à frente ou em tela cheia, se os controles do player aparecem e se a página está sendo fechada ou trocada por outra;
- o último movimento do mouse sobre a página, só para calcular onde a página começa dentro da janela. O lugar do mouse não sai do navegador, só o resultado dessa conta.

## Para onde vai

- Para o app Linea, no mesmo computador (`http://127.0.0.1:17931`), cerca de duas vezes por segundo e quando algo muda. Se o app está fechado, ninguém recebe.
- O app usa esses dados como já usa o que o sistema lhe diz de qualquer player: com o título, o artista e o código do vídeo, procura a letra nas fontes públicas dele e, para acertar o tempo dela, o áudio e as legendas do vídeo. As letras que achou e os tempos que ouviu ficam no cache dele, neste computador. O resto fica só na memória.

## O que fica guardado

- No navegador: o seu "Concordo", só neste navegador, até você desligar a extensão ou removê-la.
- No navegador: a sua escolha de esconder ou não as legendas do YouTube enquanto a letra está no vídeo. Se a sincronização do navegador estiver ligada, ele a leva para os seus outros aparelhos.
- No app: a sua escolha de ter ou não a letra no vídeo.

## O que ela nunca faz

- Não lê senha, cookie, token nem nada da sua conta, não abre o histórico do navegador e não lê outros sites.
- Não vende, não compartilha e não usa os dados para anúncios, perfil ou medição de uso.
- Não bloqueia, não pula e não esconde anúncios.
- Não aperta botões da página nem muda o que toca.
- Não baixa nem executa código de fora do pacote.

## Dúvidas

Abra uma questão em https://github.com/gabrielaguiar96/linea/issues. Se este texto mudar, a mudança fica no histórico deste arquivo.

---

# Privacy of the Linea extension

This covers the "Linea: lyrics on YouTube" extension, in Chrome and Edge.

**In one sentence:** the extension tells the Linea app, on your own computer, which YouTube video is playing and where it is on the screen. The extension sends nothing to the internet, to us or to anyone else.

## Only with your yes

When it is installed, the extension opens a page that says what it reads, where that goes and what for. Until you press "I agree", none of its code goes into YouTube's pages and nothing is read or sent, not even to the app. Closing the page or choosing "Not now" counts as a no.

You can change your mind at any time: click Linea's icon in the browser's toolbar and then "Turn the extension off". It stops reading at once, in the open tabs too, and the last thing the app gets is that the video is gone, for the lyrics to leave it.

## What it reads

Only on the pages of `www.youtube.com` and `music.youtube.com`, and only while there is a video on them:

- the video's code, title, artist or channel, and length;
- its position, its speed, whether it plays, and whether what is on is an ad;
- the size and place of the browser's window, of the screen's usable area and of the video, the page's zoom, whether the page is in front or in full screen, whether the player's controls show, and whether the page is being closed or left for another;
- the mouse's last move over the page, only to work out where the page starts in the window. The mouse's place never leaves the browser, only the result of that sum does.

## Where it goes

- To the Linea app, on the same computer (`http://127.0.0.1:17931`), about twice a second and when something changes. With the app closed, nobody gets it.
- The app uses this as it already uses what the system tells it of any player: with the title, the artist and the video's code, it looks for the lyrics in its public sources and, to time them, for the video's audio and captions. The lyrics it found and the times it heard stay in its cache, on this computer. The rest stays in memory only.

## What is kept

- In the browser: your "I agree", in this browser alone, until you turn the extension off or remove it.
- In the browser: your choice of hiding YouTube's captions, or not, while the lyrics are on the video. If your browser's sync is on, the browser takes it to your other devices.
- In the app: your choice of having the lyrics on the video, or not.

## What it never does

- It reads no password, cookie, token or anything of your account, does not open the browser's history, and does not read other sites.
- It does not sell or share the data, nor use it for ads, profiles or usage statistics.
- It does not block, skip or hide ads.
- It presses no button of the page and does not change what plays.
- It downloads and runs no code from outside its package.

## Questions

Open an issue at https://github.com/gabrielaguiar96/linea/issues. If this text changes, the change stays in this file's history.
