# A melhor tradução com pouca memória (26/12/2026)

> **Nenhum destes modelos entrou no Linea:** no mesmo dia o dono decidiu pela tradução na internet (spec 4.6). Fica o registro da medição.

Investigação pedida depois de [translation.md](translation.md): o Hy-MT3 7B traduz bem, mas prende quase 7 GB. O modelo do app não mudou.

**Resultado:** o **Gemma 4 E4B** oficial é a melhor tradução que cabe em 4 GB. Em letras novas, com dois avaliadores às cegas, acerta o sentido de 93 % e 90 % dos versos de ko, ja e zh, contra
95 % e 92 % do Hy-MT3 7B e 80 % e 68 % do Qwen de hoje. Prende 3,9 GB no lugar de 6,7. O **Gemma 4 E2B** prende 2,1 GB, mas fica 10 pontos abaixo do 7B (85 % e 81 %). O ponto fraco do E4B é o
vietnamita (78 % e 69 %).

## Quem entrou e quem saiu, antes de baixar

| Modelo | Licença (lida no arquivo ou na página do autor) | Decisão |
|---|---|---|
| Hy-MT3 7B em 3 bits | Apache-2.0, sem restrição a mais | entrou: o caminho curto para caber em 4 GB |
| Gemma 4 E2B e E4B | Apache-2.0 (a do Gemma 4; as versões antigas têm termos próprios) | entraram |
| Index-Translate 2B | Apache-2.0 (no GitHub do autor) | entrou, rival do Hy-MT3 1.8B |
| Index-Translate 9B | a mesma | entrou só como teto: já passa de 4 GB em 3 bits |
| MiLMMT-46 4B v1.0 | termos do Gemma 3: permitem redistribuir, repassando as restrições de uso | entrou, para saber se valia a licença |
| TranslateGemma 4B | os mesmos termos | fora: o MiLMMT parte da mesma base e perdeu |
| PLaMo 3 Translate | PLaMo Community License: o art. 4(2)(iv) nega a entrega simples a usuários finais quando o código do produto é público; sobram o acordo repassado a cada pessoa, cadastro e limite de receita para uso comercial | fora |
| LMT-60 | Apache-2.0 | fora: treinado em torno do chinês e do inglês, não de ko ou ja para o português |
| MADLAD-400 3B | Apache-2.0 | fora: traduz frase a frase, sem instrução nem o resto da letra |
| Hy-MT2 | Apache-2.0 | fora: o Hy-MT3 o substitui, com o mesmo tamanho |
| Rikai (ja e zh para o inglês), kanana-1.5 (ko e en) | MIT ou própria; Apache-2.0 | fora: sem português; só serviriam a uma passagem pelo inglês |
| Tower, Aya, NLLB, North-Small-Translate | CC-BY-NC | fora |
| EXAONE, HyperCLOVA X, kanana-2, VoxNexus-MT | próprias | fora |

`translation.md` tinha deixado o Gemma 4 E4B de fora pelo tamanho do arquivo. Foi um erro: quase metade dele não precisa estar na memória (abaixo).

## Notas

### Letras novas, dois avaliadores

30 letras que nenhum modelo tinha visto nesta bancada, 18 versos cada: 6 em ko, 6 em ja, 6 em zh e 3 em en, es, fr e vi, todas para o português. Foram inventadas uma a uma em cada língua (rap, idol, trot,
enka, city pop, rock, indie, estilo antigo chinês, country, reggaeton, chanson, bolero vietnamita), e não a mesma traduzida. Os pedidos ficaram congelados antes: os mesmos da tabela seguinte. A régua também foi
escrita antes. O primeiro avaliador é o Claude; o segundo, um GPT, de outra família que não a do Gemma. Os dois viram as mesmas respostas embaralhadas, sem o nome do modelo e sem a nota do outro.

Versos com o **sentido certo**, mesmo duros: primeiro avaliador / segundo. O intervalo é de 95 %, sorteando letras inteiras.

| | Gemma 4 E4B | Gemma 4 E2B | Hy-MT3 7B Q4 | Motor de hoje no app |
|---|---|---|---|---|
| ko (108) | 91 / 88 % | 81 / 81 % | 94 / 94 % | Qwen 72 / 63 % |
| ja (108) | 94 / 93 % | 88 / 81 % | 95 / 92 % | Qwen 80 / 65 % |
| zh (108) | 94 / 88 % | 87 / 81 % | 95 / 91 % | Qwen 88 / 76 % |
| **ko, ja e zh (324)** | **93** [90, 95] / **90** [87, 92] % | **85** [81, 90] / **81** [76, 85] % | **95** [93, 97] / **92** [90, 94] % | Qwen **80** [73, 86] / **68** [61, 75] % |
| diferença para o 7B | −2,5 [−5, 0] / −2,5 [−6, +1] | −10 [−14, −6] / −11 [−15, −6] | | −15 [−22, −9] / −24 [−31, −17] |
| **também natural** (324) | 72 / 66 % | 61 / 52 % | 78 / 70 % | Qwen 40 / 31 % |
| en (54) | 96 / 93 % | 94 / 93 % | 98 / 93 % | Opus-MT 81 / 81 % |
| es (54) | 96 / 96 % | 85 / 78 % | 98 / 96 % | Opus-MT 74 / 74 % |
| fr (54) | 91 / 87 % | 85 / 81 % | 96 / 91 % | Qwen 78 / 67 % |
| vi (54) | 78 / 69 % | 52 / 46 % | 96 / 85 % | Qwen 67 / 57 % |

- **Concordância:** em 1.945 respostas, os avaliadores concordam em 92 % sobre haver ou não erro de sentido (kappa 0,73). O GPT é mais rigoroso: 389 erros contra 276, e 258 são os mesmos. Num segundo pacote ele
  reviu 69 respostas que já tinha julgado, e em 64 manteve a opinião sobre o sentido. A ordem dos modelos é a mesma para os dois em ko, ja e zh juntos.
- **O empate das letras antigas não se confirmou por inteiro:** lá o pedido tinha sido escolhido nas mesmas letras. O E4B fica uns 2 a 3 pontos abaixo do 7B, no limite do que 324 versos distinguem; o E2B, claramente abaixo.
- **Fora do asiático** o ganho sobre o motor de hoje é parecido: 11 a 22 pontos nas quatro línguas. São 3 letras por língua: serve para o sentido da diferença, não para o tamanho.
- **O vietnamita** diz quem fala pelos pronomes (anh, em), e os dois Gemma trocam quem fez o quê. O E2B ainda devolveu uma das três letras quase inteira em vietnamita. Um app com ele teria de recusar a resposta igual ao original.
- **Nenhum verso no lugar do vizinho** entre os erros do E4B que os dois avaliadores apontaram.
- **O que estas letras não provam:** são inventadas pelo primeiro avaliador, e letra real tem mais gíria, elipse e nome próprio.

### Os cinco finalistas, nas letras antigas

Versos de ko, ja e zh para o português, 168 por modelo (56 por língua, 2 letras de cada). Todos julgados de uma vez e do zero, com as respostas embaralhadas e sem o nome do modelo.
**Sentido** conta os versos que dizem o que o original diz, mesmo duros; **sem dureza**, só os que também soam naturais. O intervalo é de 95 %, sorteando
versos; como eles são de só duas letras por língua, o verdadeiro é mais largo.

| Modelo | ko | ja | zh | **Sentido** | Diferença para o 7B Q4 | Sem dureza |
|---|---|---|---|---|---|---|
| Gemma 4 E4B QAT Q4_0 (oficial) | 100 % | 95 % | 98 % | **98 %** [95, 99] | +1 [−2, +4] | 89 % |
| Hy-MT3 7B Q4_K_M | 98 % | 96 % | 96 % | **97 %** [94, 99] | | 89 % |
| Hy-MT3 7B IQ3_M | 95 % | 96 % | 96 % | **96 %** [93, 99] | −1 [−4, +1] | 89 % |
| Gemma 4 E4B Q3_K_M | 100 % | 95 % | 93 % | **96 %** [93, 99] | −1 [−5, +4] | 90 % |
| Gemma 4 E2B QAT Q4_0 (oficial) | 96 % | 93 % | 91 % | **93 %** [89, 97] | −4 [−7, 0] | 83 % |

Os quatro primeiros estão empatados: 168 versos não separam diferenças de 1 a 3 pontos. O E2B fica um pouco abaixo, e soa duro mais vezes.

- **Pedido de cada um:** o Hy-MT3, um verso por vez com a letra de fundo e o pedido oficial em chinês; o Gemma, 4 versos por vez. Os dois
  pedidos foram escolhidos nestas mesmas letras, o que pode inflar as notas de ambos; só letras novas corrigem isso.
- **Uma nota corrigida:** no primeiro verso em chinês, "saguão" no lugar de plataforma contava como duro e "pátio" como erro. Os dois agora são erro, para os dois avaliadores: um verso a menos em cada E4B.
- **O formato do pedido decide se o Gemma serve.** Ele quer responder com a lista em várias linhas, um verso em cada. A gramática que a bancada usava, e que o app usa com o
  Qwen, só aceita a lista numa linha: o modelo começava então o verso por `>>` ou `">`, em até 168 de 168 respostas. Com a gramática na forma dele, 0 respostas
  sujas, vazias ou longas em 2.520. Um app com o Gemma precisa dessa gramática.
- **Um verso no lugar do vizinho** é o pior erro para quem lê. Com a gramática certa sobrou um caso: no japonês, o E4B de 3 bits juntou dois versos num só, e os dois seguintes
  andaram uma casa. Nenhum no oficial nem no E2B. Pedir um verso por vez o impede por construção e saiu igualmente limpo, com até 1,5 a 2 vezes o tempo; a nota desse pedido não foi dada.

### A triagem que escolheu os finalistas

Mais antiga e menos exata: serve para dizer quem ficou longe, não para comparar os de cima. As notas do Gemma dessa rodada foram descartadas, porque vinham com a sujeira acima.

| Modelo | ko | ja | zh | Total |
|---|---|---|---|---|
| Index-Translate 9B Q3_K_M (teto) | 96 % | 95 % | 100 % | 97 % [94, 99] |
| Hy-MT3 7B Q3_K_S | 89 % | 93 % | 96 % | 93 % [89, 96] |
| Index-Translate 2B Q8 | 79 % | 84 % | 96 % | 86 % [81, 92] |
| Hy-MT3 1.8B Q8 | 73 % | 79 % | 79 % | 77 % [70, 83] |
| Qwen3 4B, o melhor pedido | 36 % | 61 % | 61 % | 52 % [45, 60] |

Só na letra 2 (72 versos): Hy-MT3 7B IQ3_XXS, 83 %; MiLMMT-46 4B, 85 %. Abaixo de uns 3,4 GB de arquivo, o 7B começa a perder.

As notas são um pouco mais generosas que as de `translation.md`: em 548 respostas que voltaram a aparecer, 30 mudaram, todas de errado para certo. O 1.8B e o Qwen, julgados antes, ficam
um pouco prejudicados, mas não a ponto de mudar de lugar.

## Memória

`llama-server` b13368 numa Radeon RX 6700 e num Ryzen 5 5600, com uma letra de 88 versos (coreano), contexto de 4096. "Preso" é o que o sistema não pode tirar: a placa,
a RAM que a placa reserva e a memória do processo. O arquivo mapeado (mmap) fica fora: o sistema o descarta quando precisa.

| Na placa | Download | Placa | RAM presa | **Preso** | Arquivo em cache, descartável | Primeiros versos | Letra inteira |
|---|---|---|---|---|---|---|---|
| Qwen3 4B Q4 (como no app) | 2,5 GB | 3,2 | 0,5 | **3,7 GB** | nada | 0,4 s | 18 s |
| Hy-MT3 7B Q4, sem mmap | 5,1 GB | 5,9 | 0,8 | **6,7 GB** | nada | 2,0 a 2,2 s | 28 a 32 s |
| Hy-MT3 7B IQ3_M, sem mmap | 3,6 GB | 4,3 | 0,6 | **4,9 GB** | nada | 1,9 a 2,1 s | 24 a 28 s |
| o mesmo, no mínimo que se conseguiu (com mmap) | 3,6 GB | 3,8 | 0,6 | **4,3 GB** | até o arquivo inteiro | 2,7 s | 25 s |
| Gemma 4 E4B QAT, sem mmap | 5,2 GB | 3,1 | 3,8 | **6,9 GB** | nada | 1,0 s | 14 s |
| Gemma 4 E4B QAT, com mmap | 5,2 GB | 3,1 | 0,8 a 0,9 | **3,9 a 4,0 GB** | 5,2 GB | 0,9 a 1,3 s | 14 a 19 s |
| Gemma 4 E4B Q3_K_M, com mmap | 4,1 GB | 2,7 | 0,6 | **3,3 GB** | 4,1 GB | 1,2 a 1,5 s | 14 a 24 s |
| Gemma 4 E2B QAT, com mmap | 3,4 GB | 1,6 | 0,6 | **2,1 GB** | 3,4 GB | 0,6 a 1,1 s | 8 a 21 s |

Com mmap, o arquivo inteiro aparece na memória do processo quando a máquina tem RAM livre. É cache: o sistema pode tirá-lo sem gravar nada.

**Com pouca RAM livre, na placa, quase nada se perde até 1,2 GB**; com 0,8 GB o E4B leva 29 s na letra, em vez de 17. O mesmo servidor num cgroup com limite de RAM e sem swap, carga do disco e a letra de 88 versos, o PC com carga de 6 a 8:

| Limite de RAM | E2B: carga, primeiros versos, letra | E4B oficial: carga, primeiros versos, letra |
|---|---|---|
| 8 GB (sem efeito) | 6,9 s, 0,6 s, 11,5 s | 12,3 s, 0,9 s, 16,9 s |
| 3 GB | | 10,9 s, 1,4 s, 19,1 s |
| 2 GB | 5,3 s, 0,6 s, 11,0 s | 17,9 s, 0,9 s, 18,3 s |
| 1,2 GB | 8,0 s, 0,6 s, 11,0 s | 11,1 s, 0,9 s, 17,7 s |
| 0,8 GB | 8,3 s, 0,6 s, 12,2 s | 16,4 s, 1,3 s, 28,8 s |
| 0,5 GB | 7,6 s, 0,6 s, 10,5 s | não medido |

O limite conta a memória do processo e o cache do arquivo, mas não a RAM que a placa reserva (0,4 GB no E2B e 0,6 no E4B), que vai por cima. O que sai do cache é lido de novo do disco: num disco mais lento
que o SSD do teste, o resultado pode ser outro.

O formato limpo do pedido não muda a memória do Gemma. Os tempos maiores são de uma volta com o PC ocupado por outros trabalhos.

- **Por que o Gemma prende tão menos que o arquivo:** uma tabela de consulta (`per_layer_token_embd`), de 1,9 GB no E2B, 2,3 no E4B oficial e 1,6 no
  de 3 bits, só é lida nas linhas das palavras que aparecem. Com mmap ela fica em cache que o sistema pode descartar, em vez de presa. O app usa hoje `--load-mode none`, que a prende inteira: trocar
  para o Gemma exige trocar isso também.
- **O que cada ajuste rende no 7B IQ3_M:** contexto de 2048, 0,27 GB; cache KV em 8 bits, 0,13 GB; lotes de 128, 0,1 GB. A nota com esses ajustes não foi medida. Somados, não
  chegam a 4 GB. No Gemma, guardar no máximo 2 pontos de retomada (`--ctx-checkpoints 2`) poupa 0,2 GB no E2B e 0,6 no E4B, sem custo de tempo.
- **Ao lado da sincronia** (0,64 GB, medida antes), a soma estimada é de 2,8 GB com o E2B, 4,0 com o E4B de 3 bits e 4,6 com o E4B oficial: abaixo do teto de 5 GB, sem precisar
  revezar. O 7B de 3 bits fica no limite mesmo no mínimo (4,9) e passa dele sem os ajustes (5,5); o de 4 bits passa sozinho.

**Por quanto tempo ela fica ocupada.** Carregar leva de 2 a 5 s com o arquivo no cache do sistema e de 6 a 19 s do disco; houve cargas de até 29 s com o disco disputado por outros trabalhos. Nas voltas
mais calmas da última rodada, carregar e traduzir os 88 versos ocupou a memória por 16 a 20 s com o E2B, 28 a 36 s com o E4B oficial e 38 a 43 s com o 7B em 4 bits. Hoje o motor espera 5 minutos parado antes de sair. Sair logo depois da
letra custa só a carga na música seguinte, e a primeira linha dela em 3 a 8 s com o arquivo no cache, e em 6 a 9 s (E2B) ou 12 a 19 s (E4B) sem ele.

**Só com CPU** (Ryzen 5 5600, 6 threads, 4 versos por vez, mmap e `--no-repack`, 18 versos). O PC tinha outros trabalhos: "calmo" é carga de até uns 11 nos 12 threads.

| | Preso | RAM necessária ao todo | Primeiro pedido depois da carga | Os seguintes, PC calmo | Letra de 40 versos, PC calmo (conta) | Sentido certo em ko, ja e zh |
|---|---|---|---|---|---|---|
| Gemma 4 E2B | 0,25 GB | cerca de 2 GB | 3 a 6 s | 2,5 a 3 s | uns 30 s | 86 / 81 % (324 versos) |
| Gemma 4 E4B oficial | 0,33 GB | uns 3,2 GB (conta, não medida) | 10 a 21 s | 7 a 10 s | 70 a 100 s | 94 / 88 % (162 versos; na placa, 94 / 89 %) |

Com o processador disputado os tempos desabam: na pior volta (carga de até 34), o E2B levou 85 s até os primeiros versos e 243 s em 18.

- **A qualidade é a da placa:** 426 de 504 respostas saíram idênticas, e as outras foram julgadas às cegas pelos dois avaliadores.
- **Pouca RAM na CPU dói:** aqui os pesos são lidos a cada palavra. O E2B com limite de 2 GB fez 32 versos em 29 s, contra 21 s sem limite; com 1,6 GB não terminou em 110 s.
- **`--no-repack` vale a pena:** sem ele o servidor prende uma cópia dos pesos, 1,3 GB no E2B e 2,5 no E4B, e o ganho de tempo não se distingue do ruído.
- **Quais línguas passam de 85 % com os dois avaliadores:** no E4B, ko, ja, zh, en, es e fr; vi não. No E2B, só en. Na CPU mediram-se só ko, ja e zh; as outras são da placa. O que mais melhora a CPU é, então, usar o E4B e traduzir a próxima da fila adiantado, já que ele
  leva de 1 a 2 minutos por letra. Passar pelo inglês ou escolher entre dois rascunhos não foi medido.

## Recomendação

**Gemma 4 E4B oficial onde houver memória; o E2B só onde o E4B não couber.** Sem placa, o E4B é provisório: vale para uma CPU como a do teste. A escolha é pela memória livre, antes de baixar: na placa, 3,1 GB livres além do que a fala usa; só com
CPU, uns 4 GB de RAM livres. O E2B prende 1,6 GB a menos que o Qwen e é melhor que o motor de hoje em ko, ja, en, es e fr, empata em zh e **piora o vietnamita** (52 / 46 % contra 67 / 57 %). O 7B é o melhor em qualidade, por 2 a 3 pontos, mas os 6,7 GB passam do teto de 5 GB.

O que ainda é incerto:

- **Letra real:** as de teste são inventadas. O resultado em músicas de verdade pode ser pior, para todos os modelos.
- **O vietnamita**, fraco no E4B, e de, it, nl, pl, el e ar, não medidos. **Para o inglês** também nada foi medido com o Gemma.
- **O Mac e o Windows:** nada disto foi medido neles. No Mac a memória é uma só, e o Metal pode prender o arquivo inteiro que aqui é descartável: é preciso olhar a memória presa (wired) além da do processo.
- **CPU mais fraca** que a do teste: o E4B pode não acompanhar a música. E, sem placa, a sincronia e a tradução disputam o mesmo processador: ninguém mediu as duas juntas.
- **Os dois avaliadores são modelos de IA.** Nenhuma pessoa fluente nas línguas conferiu as notas.
- **Ao lado da sincronia,** a soma é de medidas separadas; os dois não rodaram juntos com o Gemma.
- **O app:** hoje ele usa `--load-mode none` e a gramática numa linha só; o Gemma precisa das duas coisas mudadas, de recusar a resposta igual ao original e de `--ctx-checkpoints 2`.

**Licença:** Apache-2.0 sem cláusula a mais, lida em <https://ai.google.dev/gemma/docs/gemma_4_license>; os repositórios não pedem aceite, e o próprio arquivo GGUF diz `apache-2.0`. Os termos antigos do Gemma e a política de usos
proibidos não se aplicam: o apêndice deles não lista o Gemma 4. Para distribuir basta levar o texto da licença junto.

## Arquivos medidos

| Arquivo | Revisão | sha256 |
|---|---|---|
| google `gemma-4-E2B_q4_0-it.gguf` | `675cff42a74c774d6cb76f76d8eacb49b48c9b93` | `fa401b55b07ee70a54c6dae3903c783a6e65064312529ea57175cb5f8dec6634` |
| google `gemma-4-E4B_q4_0-it.gguf` | `4b4a2c1d584be7264f87aac328a1bc739ce81b6c` | `676c35070db6dbe52f93e9c864ee0fba4eddea94b9c875d9cb10daff453fbaee` |
| unsloth `gemma-4-E4B-it-Q3_K_M.gguf` | `bfc15c382204943c3a8fff0c750b94ae2364d7a3` | `0980898d0e7d9c75cea05141bf4010393312101ef6cf5b31f8197e0de18655f4` |
| mradermacher `Hy-MT3-7B.i1-IQ3_M.gguf` | `9426810141f5ab1052a4e623bb12f4f30879c83d` | `fdef0cb75a04ee90eda37a732dd6b5f625da90df7fcd7ba5257c73662f7a44ab` |
| mradermacher `Hy-MT3-7B.i1-IQ3_XXS.gguf` | a mesma | `a79addb428cfc71e0bc9802d02225b7ec7a7e543a7b6dfeebe848d88e646d44f` |
| mradermacher `Hy-MT3-7B.i1-Q3_K_S.gguf` | a mesma | `84845631d51d5e49c610e0e9acd65c08014cde410e2a4347e2cbdcefc32296a7` |
| mradermacher `Hy-MT3-7B.i1-IQ4_XS.gguf` | a mesma | `217302865cf1af3aef334c039802a1a38e6e3311fb81d12c22797d2da6485912` |
| IndexTeam `Index-Translate-2B.Q8_0.gguf` | `3a0eca6ce931d88d00614d427ab3ed8ff0743902` | `a09d287f41d297206947a2e51acc29dd03c8b22356111fdb1e289c0c97c173f3` |
| IndexTeam `Index-Translate-9B.Q3_K_M.gguf` | `645939fbab839a656f1bc39975a872bc8ad749f8` | `7144b4aeb76febd2d6295bbade0f8fa5eb047bb20c11f94bc03ad5fa9a5071c0` |
| mradermacher `MiLMMT-46-4B-v1.0.Q4_K_M.gguf` | `3d05b58ace3d89a89af0574cdc49c84567f33969` | `25424cbb5423afaa22b1b53bfb3d8aa116cfd84b5f8dcfa82363bfb3c4221ddf` |

As letras novas não estão no repositório; o sha256 das 30, em ordem, é `615b660e6ab73460df458ce5890aba55206dc7370fd084b57a9bd274c9cc3905`, e o da régua, `1f5d4c8d9a8f22e17458130eeb33c05ce8a4b5060c3a3dc388825d3dd359ebdc`. O Opus-MT foi
convertido dos mesmos pesos que `scripts/translate/convert-opus.sh` fixa.
