# Publicar o servidor da tradução

O servidor é o Cloudflare Worker de `server/translate/`. O que ele faz e o que promete está em `AGENTS.md`, "The translation's
server", e no plano `docs/plans/2026-12-14-fase1-traducao-romanizacao.md`. Aqui está só como pô-lo no ar e cuidar dele.

Precisa de uma conta da Cloudflare (o plano gratuito basta para começar), de uma conta da API da Anthropic e do `bun`.

## Uma vez

1. **A chave da IA.** No Console da Anthropic, crie um workspace só para isto, com teto de gasto de US$ 10 por mês, e uma chave
   dentro dele. O servidor já tem o próprio teto; este é o segundo cadeado, do lado de quem cobra.
2. **O servidor.** Na pasta `server/translate`:
   ```sh
   bun install --frozen-lockfile
   bun run check                  # os testes, sem internet nem chave
   bunx wrangler login            # abre o navegador
   bun run deploy                 # diz o endereço, https://linea-translate.<conta>.workers.dev
   bunx wrangler secret put ANTHROPIC_API_KEY
   openssl rand -hex 32           # um token para apagar letras: guarde-o nas suas senhas
   bunx wrangler secret put ADMIN_TOKEN
   ```
   Os dois segredos são digitados no terminal e ficam só na Cloudflare. Nenhum vai para arquivo, commit ou para o app.
3. **Conferir.** `ID` é o número de uma letra da LRCLIB (`https://lrclib.net/api/search?q=…`, campo `id`):
   ```sh
   curl -i https://ENDERECO/v1/translate -H 'Content-Type: application/json' -d '{"source":"lrclib","id":ID,"target":"pt"}'
   ```
   A primeira vez demora alguns segundos; a segunda vem na hora, do que ficou guardado.
4. **O app.** Ponha o endereço em `TRANSLATIONS_URL` (`src-tauri/src/app_state.rs`). Enquanto ele é `None`, a bandeja não oferece
   a tradução. O endereço vale para sempre: os apps já instalados perguntam a ele. Para não depender do nome da conta, ligue
   antes um domínio próprio ao Worker, no painel da Cloudflare.

## Depois

- **Apagar uma letra**, se alguém reclamar de direitos. Ela não volta a ser traduzida, e cada app que a tinha guardada a perde
  em até 7 dias, na próxima vez que a tocar com internet:
  ```sh
  curl -i -X DELETE https://ENDERECO/v1/translations/lrclib/ID -H "Authorization: Bearer TOKEN"   # ou netease/ID; responde 204
  ```
- **O gasto do mês** é o do Console da Anthropic. O teto do servidor é `MONTHLY` em `src/gate.ts`; o mês vira à meia-noite UTC.
- **O limite por conexão** é `NEW_SONGS_A_DAY` em `wrangler.jsonc`: quantas músicas que o servidor ainda não tem uma conexão pode
  pedir por dia. Mude o número e publique com `bun run deploy`; não precisa de versão nova do app.
- **Mudar o pedido, o modelo ou os limites:** suba `VERSION` em `src/model.ts` (um teste cobra) e publique com `bun run deploy`.
  Cada letra guardada é refeita, e paga de novo, quando for tocada; a antiga serve até lá. Isso não gasta as músicas novas de
  ninguém, só o teto do mês.
- **Ligar uma língua:** `languages.json`, depois de medir a qualidade, e suba `VERSION` como acima: a lista faz parte do pedido, e
  cada letra guardada é refeita, e paga de novo, quando for tocada. O arquivo é o mesmo que o app lê, então a língua nova só
  aparece na versão do app que sair com ele: publique o servidor antes.
- **Trocar a chave ou o token:** `bunx wrangler secret put` de novo; vale na hora.
