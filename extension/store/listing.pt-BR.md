# Textos da loja (pt-BR)

Para o painel da Chrome Web Store e o do Edge Add-ons. O pacote é o artefato `linea-extension` do workflow `extension`, na `main`. Quem envia é o dono do projeto.

## Vitrine

- **Nome** e **resumo:** vêm do pacote (`_locales/pt_BR/messages.json`): "Linea: letras no YouTube" e "Diz ao app Linea qual vídeo está tocando e onde ele está, para a letra sincronizada segui-lo com exatidão."
- **Categoria:** Entretenimento.
- **Idiomas:** português (Brasil) e inglês.
- **Página inicial e suporte:** https://github.com/gabrielaguiar96/linea e https://github.com/gabrielaguiar96/linea/issues.
- **Imagens:** ícone de 128 × 128 (`extension/icons/icon-128.png`) e as capturas de 1280 × 800 de `extension/store/screenshots/`, refeitas por `scripts/extension/store-shots.sh`. A música e a capa são de Josh Woodward, CC BY 4.0, com o crédito na imagem.

**Descrição:**

> O Linea mostra a letra sincronizada do que está tocando no seu computador. Com esta extensão, ele acompanha o YouTube e o YouTube Music com exatidão.
>
> O que muda:
>
> • A letra aparece no próprio vídeo, no canto de baixo, enquanto a janela do navegador está na frente. Ela acompanha a janela, sai nos anúncios e na tela cheia, e volta para onde estava quando você muda de aba.
> • O Linea sabe exatamente qual vídeo toca e em que ponto ele está, mesmo quando você avança ou volta.
> • As legendas do YouTube podem dar lugar à letra enquanto ela está no vídeo. Você escolhe.
>
> Você precisa do app Linea aberto, no macOS, no Windows ou no Linux (no Linux com Wayland, a letra fica na janela do app). Sozinha, a extensão não mostra letra.
>
> Sua privacidade: ao instalar, a extensão diz o que lê e para onde isso vai, e só começa depois que você concorda. Ela lê, nas páginas do YouTube e do YouTube Music, qual vídeo está aberto e onde ele está na tela, e só fala com o app, no seu próprio computador. Não lê sua conta, suas senhas nem outros sites, e não mexe nos anúncios. Você pode desligá-la quando quiser, no ícone dela.
>
> O Linea é gratuito e de código aberto. Não tem vínculo com o YouTube nem com o Google.

## Práticas de privacidade

- **Finalidade única:** dizer ao app Linea, no mesmo computador, qual vídeo do YouTube está tocando, em que ponto, e onde ele está na tela, para que a letra sincronizada o acompanhe.
- **Política de privacidade:** https://github.com/gabrielaguiar96/linea/blob/main/extension/PRIVACY.md
- **Código remoto:** não. Todo o código está no pacote.

**Justificativa de cada permissão:**

| Permissão | Justificativa |
| --- | --- |
| `storage` | Guarda o consentimento da pessoa e uma escolha dela: esconder ou não as legendas do YouTube enquanto a letra está no vídeo. |
| `scripting` | Põe os scripts da extensão nas páginas do YouTube só depois que a pessoa concorda, também nas abas que já estavam abertas, e deixa de pô-los quando ela desliga a extensão. Só roda arquivos do próprio pacote. |
| `https://www.youtube.com/*` | Ler, na página do vídeo, qual é ele, o título, a posição, se é um anúncio e onde está na janela. |
| `https://music.youtube.com/*` | O mesmo, no YouTube Music. |
| `http://127.0.0.1:17931/*` | O app Linea, neste mesmo computador: é o único lugar para onde a extensão manda alguma coisa. |

**Dados tratados.** A Chrome Web Store pede que se declare também o que só é tratado no computador da pessoa. Marcar:

- **Conteúdo do site:** o código, o título, o artista e a posição do vídeo.
- **Atividade do usuário:** o último movimento do mouse sobre a página, usado só para calcular onde a página começa na janela. O lugar do mouse não sai do navegador.
- **Histórico da Web** (confira a definição que o painel mostra): a extensão não lê o histórico do navegador, mas o código e o título de cada vídeo dizem que página do YouTube está aberta, e a política da loja conta isso como atividade de navegação.

Não marcar as outras: a extensão não trata identificação, saúde, finanças, senhas, mensagens nem localização.

**Certificar** as três declarações, que são verdadeiras: não vende nem transfere os dados, não os usa para nada fora da finalidade única e não os usa para avaliar crédito.

**Aviso e consentimento.** A página que abre ao instalar (`options.html`) diz o que a extensão lê, para onde vai e para quê, e nada é lido nem mandado antes do "Concordo". É o que pede a política da loja, que não aceita só a descrição nem a política de privacidade ([Disclosure Requirements](https://developer.chrome.com/docs/webstore/program-policies/disclosure-requirements), [User Data FAQ, 10](https://developer.chrome.com/docs/webstore/program-policies/user-data-faq)).

## Nota para quem revisa

> Ao instalar, a extensão abre a página que pede o consentimento; antes dele, não põe nenhum script em página alguma. Sem o app aberto, ela mostra "O Linea não está aberto" nessa página e não faz mais nada. Para testar: 1) aperte "Concordo"; 2) instale o Linea em https://github.com/gabrielaguiar96/linea/releases e abra-o; 3) abra um clipe musical em www.youtube.com; 4) em alguns segundos a letra aparece no canto de baixo do vídeo. O pedido a http://127.0.0.1:17931 vai para o app, no mesmo computador.
