# A letra certa: quanto o Linea acerta sozinho

Mede a parte da letra: do que o player diz ao documento que aparece, com o `Resolver` do app e sem ninguém tocar em nada. A
parte do tempo, com áudio, é a de `docs/spikes/sync-gate/`.

## As amostras

- `tracks.json`: 109 faixas com os nomes como os players os dão (Spotify, uma aba do YouTube, o player do Linea): sufixos do
  Spotify, clipes, participações, ja/ko/zh/ru/pt/es, ao vivo, covers, remixes e acelerados, reenvios, homônimas e instrumentais.
  Uma em cada seis tem `holdout`.
- `blind.json`: 40 faixas escolhidas depois dos consertos, por regra fixa: para a busca de número n, o resultado n módulo 3 do
  YouTube, sem os que não são a música (bastidores, show inteiro).
- `blind-2.json`: 60 faixas novas, congeladas antes de rodar nelas o código que passou pela revisão de fora: artista em outro
  alfabeto, instrumentais, ao vivo, remasterizadas, remixes, nomes com "&", vírgula e "The", de uma palavra, com traço e com ano. Metade vem do
  catálogo da Apple, com os nomes como estão lá (nas de número ímpar, o sufixo escrito como no Spotify), e metade do YouTube, pela
  mesma regra de antes. Nenhuma música das outras duas amostras nem dos exemplos da revisão.
- `writing.json`: 76 faixas para ver qual dos textos da mesma música é escolhido: as mais ouvidas da Apple em 26/12/2026 no Brasil, nos
  Estados Unidos, no México, na Coreia e no Japão, com lançamentos recentes, e "Waschesalon". Não tem referências: o que conta é o
  `text` de cada linha da saída, antes e depois, e quem julga os que mudaram é quem lê.

Só há metadados. `reference` é o número no LRCLIB da letra conferida à mão; `null`, a música não tem letra.

## O que conta

- **certa**: a letra tem metade ou mais das palavras da referência (`text::overlap`). Num cover, é a da música original.
- **de outra música**: menos de 30%. Entram aqui a tradução e a letra escrita em outro alfabeto. Entre os dois, **a conferir**.
- **nenhuma, havendo** e **certo não ter** (instrumental sem letra) dizem o que o nome diz.
- **tempo da mesma gravação**: a gravação de que são os tempos (`LyricDocument::length_ms`) e a que toca diferem em 3 s ou menos na
  duração. É presunção, não medida: quem mede o tempo é o áudio. **Sem destacar verso**: os tempos são de outra gravação, ou não há.

Uma rodada só conta com todas as perguntas respondidas pelas fontes. As respostas ficam numa pasta fora do repositório (têm letra
dentro), e o antes e o depois usam as mesmas.

```sh
cargo build -p linea-core --example lyrics_gate
bun scripts/lyrics-gate/run.ts target/debug/examples/lyrics_gate <pasta fora do repo> <saída.jsonl> [--offline] [--blind | --blind-2 | --writing]
```

## Resultado (2026-12-26)

| desfecho | amostra (109): antes | depois | às cegas (40): antes | depois |
|---|---|---|---|---|
| certa, tempo da mesma gravação | 66 (61%) | 82 (75%) | 18 (45%) | 22 (55%) |
| certa, sem destacar verso | 1 (1%) | 22 (20%) | 1 (3%) | 14 (35%) |
| **certa, destacada com o tempo de outra gravação** | **15 (14%)** | **0** | **7 (18%)** | **0** |
| certo não ter | 3 (3%) | 5 (5%) | 0 | 1 (3%) |
| nenhuma, havendo | 17 (16%) | 0 | 13 (33%) | 3 (8%) |
| a conferir | 1 (1%) | 0 | 0 | 0 |
| **de outra música** | **6 (6%)** | **0** | **1 (3%)** | **0** |

- **Os zeros do tempo são por construção**: quem conta usa a mesma regra de duração do conserto. A prova de fora é o áudio já medido, abaixo.
- **Sem destacar verso é o começo, não o fim**: as legendas do vídeo ou o áudio dão os tempos, e o verso passa a ser destacado.
- **O número honesto é o da primeira vez que o código viu cada amostra às cegas**: 34 de 40 (85%) e 51 de 60 (85%). Os 37 e os 57
  são depois de consertos feitos olhando para elas, e os 109 de 109, da amostra em que os primeiros foram feitos.
- **Músicas seguidas tomadas pela mesma** (a letra da anterior ficava na tela): 7 pares antes, nenhum depois.
- **Até a letra**, com as fontes de verdade, 16 faixas, uma de cada vez, duas rodadas de cada: mediana de 914 e 868 ms antes da revisão
  de fora, 862 e 847 ms com o código final. A pior é quase sempre a primeira faixa, com as conexões por abrir: 2298 e 1879 ms antes, 2107 e
  1967 ms depois; numa rodada do caminho, 2957 ms.
- **O LRCLIB limita as perguntas**: as 60 faixas seguidas, com as fontes de verdade, levaram 38 recusas (429), e de uma a duas faixas ficaram sem
  letra em cada rodada, marcadas para nova tentativa. Nenhuma recebeu a de outra música, e sozinhas dão o resultado da tabela.

A terceira amostra (60), com o código que passou pela revisão de fora:

| desfecho | primeira passada | depois |
|---|---|---|
| certa, tempo da mesma gravação | 31 (52%) | 34 (57%) |
| certa, sem destacar verso | 13 (22%) | 16 (27%) |
| certa, destacada com o tempo de outra gravação | 0 | 0 |
| certo não ter | 7 (12%) | 7 (12%) |
| nenhuma, havendo | 8 (13%) | 3 (5%) |
| de outra música | 1 (2%) | 0 |

A de outra música na primeira passada (307) era a própria música, em letras latinas em vez de japonesas: pela medida, conta como de outra.

## Qual dos textos da mesma música (2026-12-27)

As pessoas mandam ao LRCLIB o que ouvem, e o mesmo erro é mandado de novo com outras durações: "Bush's salon" por "Waschesalon", em cinco
dos seis registros. Quantas vezes um texto está lá não diz nada. Quem decide é um lugar só, `crates/linea-core/src/lyrics/wording.rs`:

1. Só contam as palavras em disputa, as que um texto tem e o outro não, e só quando são cinco ou mais de cada lado.
2. O texto que o YouTube Music mostra para aquele vídeo, que vem da editora, decide quando toma um lado (três vezes mais palavras de um do que do outro).
3. Sem ele, decidem o do NetEase e o título cantado, se um não disser o contrário do outro.
4. Sem ninguém de fora que tome um lado, fica o texto que as outras regras escolheram.
5. O título vale quando está todo na escrita dos dois textos, sem contar o artista: "IRIS OUT" pode ser cantado e estar escrito "アイリスアウト".
6. Os tempos certos do NetEase não põem um texto ouvido errado no lugar do certo. Mas entre os outros textos só contam os que têm
   tempos tão bons quanto os do escolhido: "stage" e "스테이지" também são disputa, e o verso deixaria de ser destacado por isso (046).

Uma letra guardada por uma regra mais velha é procurada de novo quando a música toca, e só sai se vier outra. Basta uma vez, a não ser que
falte a resposta de uma fonte ou que ganhe a letra do NetEase sem disputa, que nunca é guardada.

| amostra | faixas | mudou o texto | melhor | igual | pior |
|---|---|---|---|---|---|
| `writing.json` | 76 | 8 | 8 | 0 | 0 |
| `tracks.json` | 109 | 1 | 1 | 0 | 0 |
| `blind.json` | 40 | 1 | 0 | 1 | 0 |
| `blind-2.json` | 60 | 0 | 0 | 0 | 0 |
| **todas** | **285** | **10** | **9** | **1** | **0** |

- **O que mudou, lido**: 401, 405, 421, 433, 436, 449, 450 e 476 em `writing.json`; 032 (mais completa, com as falas) e 213 (um "ぁ" a menos e os versos
  partidos em outros lugares). Os desfechos das outras três amostras são os mesmos antes e depois.
- **O texto do YouTube Music faltou** nas três amostras antigas e em "Waschesalon": ele recusou as perguntas no meio da medida. Nelas a escolha
  foi só pelo NetEase e pelo título, o caso mais fraco da regra.
- **Até a letra**, simulado com as respostas guardadas entregues no tempo que as fontes levam (perto de 0,3 s cada), 76 faixas: mediana de
  596 ms antes e 716 ms depois, a pior em 1,9 s nos dois. Com o dobro da demora, 1191 e 1341 ms, a pior em 2,8 s nos dois. É a busca a mais.
- **Perguntas ao LRCLIB por música nova**: de 3,2 para 4,2 em `writing.json` e de 4,4 para 5,7 em `tracks.json`.
- **O que o áudio ouviu não serve de desempate**: das faixas com letra e palavras ouvidas guardadas só duas eram comuns, e em "Waschesalon" o
  reconhecimento ouviu mais palavras do texto errado do que do certo (8 a 4 no peso da regra). Ele erra onde as pessoas erram.

## Quem espera o NetEase (2026-12-29)

O NetEase fica a 0,3 s de ida e volta: com a conexão aberta responde às suas duas perguntas em 0,9 s, com ela por abrir em 1,7 s, e com
o endereço por achar em até 3,4 s. Ele fecha uma conexão parada, às vezes em 5 s, então música após música a conexão está por abrir. A
letra esperava por ele sempre. Agora só enquanto ele ainda pode mudá-la (`ToTell`, em `resolve.rs`):

| a letra do LRCLIB | o NetEase ainda pode dar | a tela |
|---|---|---|
| tem os nomes pedidos, um texto só, canta o título, está numa língua conhecida, e os tempos são da gravação que toca | nada | aparece, e é a final |
| o mesmo, e os tempos são de outra gravação, ou não há | os tempos | o texto aparece sem verso aceso; só o texto quase igual com os tempos desta gravação toma o lugar |
| qualquer outro caso | o texto | espera, como antes |

Com o vídeo conhecido, o texto do YouTube Music também não pode dizer outra coisa.

- **A escolha não mudou**: nas 285 faixas das quatro amostras, com as mesmas respostas guardadas, o mesmo registro, texto, tempos e desfecho
  antes e depois. Sem o NetEase seriam 12 diferentes, três delas sem letra.
- **Até a letra**, simulado com 0,26 s por pergunta ao LRCLIB e ao YouTube Music e 0,85 s por pergunta ao NetEase (a conexão por
  abrir), 262 faixas com letra: mediana de 1804 ms antes e de 576 a 789 ms depois, em três rodadas; em menos de 1 s, 29
  antes e de 153 a 158 depois. `textMs` é quando o texto aparece, `elapsedMs` quando a busca acaba.
- **A busca do LRCLIB** traz os outros textos, em geral 300 a 400 ms depois da letra. Sem ela não se sabe se o texto é um só, e a letra
  espera o NetEase: por isso é esperada por até 1 s (`OTHER_WAIT`), e não mais 0,5. Com a busca chegando 590 ms depois, a mediana
  simulada é de 1720 ms com o limite de 0,5 s e 1084 com o de 1 s.
- **A troca na tela**: 36 faixas mostram o texto antes dos tempos, e em 4 delas o do NetEase toma o lugar (239, 326, 465 e 466). Lidas: as
  mesmas palavras, com outras quebras de linha e grafias ("because" e "cause"). Um texto com mais de uma palavra diferente em cada
  cinco não entra (`UNSEEN`). Nessas 4 a sincronia recomeça com o texto novo.
- **O que cada condição segura**: "Blue Jeans", de HANA, cujos registros com os nomes pedidos estão como se leem (as 33 letras assim entre as
  respostas guardadas não são de língua nenhuma para `language_of`), e "Waschesalon", se o LRCLIB só tivesse o texto errado. O preço: quem
  não canta o título ("Bohemian Rhapsody") espera.
- **O que sobra**: um texto que passa em todas as condições e é a tradução de outro que só o NetEase tem. Nenhum nas quatro amostras.

## O que derrubava o número

1. **"Música - Remastered 2011" era lido como "Artista - Música".** A música virava "Remastered 2011": sem letra, ou com a de outra,
   e duas seguidas do mesmo artista eram a mesma faixa. Um dono só agora lê o traço (`track_normalization::read_title`), pelo artista
   que veio.
2. **Dois artistas com uma palavra em comum eram o mesmo** ("The Weeknd" e "The Killers"): `artist::same_artist`.
3. **Canais de gravadora** (`NewJeans 'Super Shy' Official MV`, `《》`, `【】`, `Música / Canal`) não tinham a música achada.
4. **O remix ou o cover de outro ganhava por ter mais versos**: agora ganha a fonte com os nomes pedidos (`guards::evidence`).
5. **Instrumental recebia a letra da versão cantada**: vale o que o LRCLIB diz da faixa com o mesmo título e artista.
6. **Tradução ou romanização no lugar do que é cantado** ("怪獣の花唄" em letras latinas).
7. **Os tempos de outra gravação eram destacados**, até o áudio corrigir. A duração no LRCLIB não basta para saber: de 7294 pares com
   os mesmos nomes e durações diferentes, 4931 (68%) têm os mesmos tempos, copiados da música para a duração do clipe. Os tempos
   são da mais curta das que os têm iguais (`own_length`), e só destacam verso na gravação que dura o mesmo (`times_are_of`).
   Das faixas com o tempo já medido pelo áudio em `sync-gate`, as 5 certas da amostra seguem destacadas, e as 4 erradas deixam de ser.
8. **Faixa com mais de uma hora** nunca acabava de procurar: o LRCLIB recusa a pergunta com essa duração.
9. **Um traço, um "&" ou um rótulo lido demais**: o nome como o player o deu é sempre um dos perguntados, e a leitura dele, outro.

## O que ainda falha

- Títulos que não têm o nome da música como ela está nos catálogos: 214 (o nome do show, e a música só em inglês entre parênteses), 215
  ("MAYDAY [ Suddenly Missing You So Bad ]") e 229 (uma versão feita por fã); 336 ("Música - Artista", com palavras de descrição soltas),
  341 (o título é uma frase sobre a música) e 345 ("ao vivo" seguido do lugar, sem traço: "Live in Time" também é nome). Na dúvida, nenhuma.
- **O nome sozinho não separa** "Roxy" de "Roxy Music" sem recusar também "Eminem Music", nem um cantor escrito em outro alfabeto de
  outro cantor com a mesma música e a mesma duração. Dois nomes juntos são dois artistas, menos os de uma lista (`guests::ONE_NAME`): um nome
  composto fora dela ("X & Y") também casa com "X" ou "Y" que tenha uma música de mesmo título.
- **A marca de instrumental do LRCLIB é posta por pessoas**, e está em músicas cantadas. Vale, a não ser que o NetEase tenha a mesma
  música, do mesmo artista, com a mesma duração e o título cantado nela.
- **Uma apresentação ao vivo que dura o mesmo que a letra guardada** segue destacada com os tempos dela, sejam ou não os seus (072, sem medida
  de áudio aqui; outra ao vivo da mesma música, no `sync-gate`, tinha o tempo errado em 5,8 s). Quem o vê é o áudio.
- Tempos certos de um clipe que dura mais do que a música só por ter um fim mais longo esperam as legendas ou o áudio para serem destacados.
- Um player que só diz a duração depois do título procura a letra sem ela: a versão de outra duração não é procurada de novo.
- O artista e o título de um vídeo podem não dizer o bastante: nenhuma regra acerta todos os canais.
