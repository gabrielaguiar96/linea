# A letra certa: quanto o Linea acerta sozinho

Mede a parte da letra: do que o player diz ao documento que aparece, com o `Resolver` do app e sem ninguém tocar em nada. A
parte do tempo, com áudio, é a de `docs/spikes/sync-gate/`.

## As amostras

- `tracks.json`: 109 faixas com os nomes como os players os dão (Spotify, uma aba do YouTube, o player do Linea): sufixos do
  Spotify, clipes, participações, ja/ko/zh/ru/pt/es, ao vivo, covers, remixes e acelerados, reenvios, homônimas e instrumentais.
  Uma em cada seis tem `holdout`.
- `blind.json`: 40 faixas escolhidas depois dos consertos, por regra fixa: para a busca de número n, o resultado n módulo 3 do
  YouTube, sem os que não são a música (bastidores, show inteiro).

Só há metadados. `reference` é o número no LRCLIB da letra conferida à mão; `null`, a música não tem letra.

## O que conta

- **certa**: a letra tem metade ou mais das palavras da referência (`text::overlap`). Num cover, é a da música original.
- **de outra música**: menos de 30%. Entram aqui a tradução e a letra escrita em outro alfabeto. Entre os dois, **a conferir**.
- **nenhuma, havendo** e **certo não ter** (instrumental sem letra) dizem o que o nome diz.
- **tempo da mesma gravação**: a duração do catálogo e a do player diferem em 2,5 s ou menos. É presunção, não medida: quem mede o
  tempo é o áudio.

Uma rodada só conta com todas as perguntas respondidas pelas fontes. As respostas ficam numa pasta fora do repositório (têm letra
dentro), e o antes e o depois usam as mesmas.

```sh
cargo build -p linea-core --example lyrics_gate
bun scripts/lyrics-gate/run.ts target/debug/examples/lyrics_gate <pasta fora do repo> <saída.jsonl> [--offline] [--blind]
```

## Resultado (2026-12-26)

| desfecho | amostra (109): antes | depois | às cegas (40): antes | depois |
|---|---|---|---|---|
| certa, tempo da mesma gravação | 71 (65%) | 90 (83%) | 21 (53%) | 26 (65%) |
| certa, sem destacar verso | 1 (1%) | 1 (1%) | 1 (3%) | 1 (3%) |
| certa, tempo de outra gravação | 10 (9%) | 13 (12%) | 4 (10%) | 9 (23%) |
| certo não ter | 3 (3%) | 5 (5%) | 0 | 1 (3%) |
| nenhuma, havendo | 17 (16%) | 0 | 13 (33%) | 3 (8%) |
| a conferir | 1 (1%) | 0 | 0 | 0 |
| **de outra música** | **6 (6%)** | **0** | **1 (3%)** | **0** |

- **O número honesto é o das 40.** Na primeira vez que o código as viu, deu 34 de 40 (85%), e nenhuma de outra música; os 37 de 40
  da tabela são depois de mais consertos, feitos olhando para elas. Os 109 de 109 são da amostra em que os consertos foram feitos.
- **Músicas seguidas tomadas pela mesma** (a letra da anterior ficava na tela): 7 pares antes, nenhum depois.
- **Até a letra**, com as fontes de verdade, 16 faixas, uma de cada vez, uma rodada: mediana de 987 para 936 ms, 90% em 2796 e em
  1846 ms, a pior de 2953 para 2007 ms.

## O que derrubava o número

1. **"Música - Remastered 2011" era lido como "Artista - Música".** A música virava "Remastered 2011": sem letra, ou com a de outra,
   e duas seguidas do mesmo artista eram a mesma faixa. Um dono só agora lê o traço (`track_normalization::read_title`), pelo artista
   que veio.
2. **Dois artistas com uma palavra em comum eram o mesmo** ("The Weeknd" e "The Killers"): `artist::same_artist`.
3. **Canais de gravadora** (`NewJeans 'Super Shy' Official MV`, `《》`, `【】`, `Música / Canal`) não tinham a música achada.
4. **O remix ou o cover de outro ganhava por ter mais versos**: agora ganha a fonte com os nomes pedidos (`guards::evidence`).
5. **Instrumental recebia a letra da versão cantada**: vale o que o LRCLIB diz da faixa com o mesmo título e artista.
6. **Tradução ou romanização no lugar do que é cantado** ("怪獣の花唄" em letras latinas).
7. **Faixa com mais de uma hora** nunca acabava de procurar: o LRCLIB recusa a pergunta com essa duração.

## O que ainda falha

- Títulos que não têm o nome da música como ela está nos catálogos: 214 (o nome do show, e a música só em inglês entre parênteses), 215
  ("MAYDAY [ Suddenly Missing You So Bad ]") e 229 (uma versão feita por fã).
- **13 e 9 faixas têm a letra certa com o tempo de outra gravação**, e o verso é destacado com ele até o áudio corrigir.
- O artista e o título de um vídeo podem não dizer o bastante: nenhuma regra acerta todos os canais.
