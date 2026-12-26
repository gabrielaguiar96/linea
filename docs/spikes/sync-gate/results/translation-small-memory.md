# A melhor tradução com pouca memória (26/12/2026)

Investigação pedida depois de [translation.md](translation.md): o Hy-MT3 7B traduz bem, mas prende quase 7 GB. O modelo do app não mudou.

**Resultado:** o **Gemma 4 E4B** empata com o 7B (96 a 98 % dos versos com o sentido certo, contra 97 %) e prende 3,3 a 4,0 GB no lugar de 6,7. O **Gemma 4 E2B**
fica uns 4 pontos abaixo (93 %) com 2,1 GB, menos que os 3,7 GB do Qwen de hoje. As notas são de um avaliador só, em 2 letras por língua, e só de ko, ja e zh para o
português: dizem quem vale medir a fundo, ainda não a certeza.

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

### Os cinco finalistas

Versos de ko, ja e zh para o português, 168 por modelo (56 por língua, 2 letras de cada). Todos julgados de uma vez e do zero, com as respostas embaralhadas e sem o nome do modelo.
**Sentido** conta os versos que dizem o que o original diz, mesmo duros; **sem dureza**, só os que também soam naturais. O intervalo é de 95 %, sorteando
versos; como eles são de só duas letras por língua, o verdadeiro é mais largo.

| Modelo | ko | ja | zh | **Sentido** | Diferença para o 7B Q4 | Sem dureza |
|---|---|---|---|---|---|---|
| Gemma 4 E4B QAT Q4_0 (oficial) | 100 % | 95 % | 100 % | **98 %** [96, 100] | +1 [−2, +4] | 89 % |
| Hy-MT3 7B Q4_K_M | 98 % | 96 % | 96 % | **97 %** [94, 99] | | 89 % |
| Hy-MT3 7B IQ3_M | 95 % | 96 % | 96 % | **96 %** [93, 99] | −1 [−4, +1] | 89 % |
| Gemma 4 E4B Q3_K_M | 100 % | 95 % | 95 % | **96 %** [93, 99] | −1 [−5, +4] | 90 % |
| Gemma 4 E2B QAT Q4_0 (oficial) | 96 % | 93 % | 91 % | **93 %** [89, 97] | −4 [−7, 0] | 83 % |

Os quatro primeiros estão empatados: 168 versos não separam diferenças de 1 a 3 pontos. O E2B fica um pouco abaixo, e soa duro mais vezes.

- **Pedido de cada um:** o Hy-MT3, um verso por vez com a letra de fundo e o pedido oficial em chinês; o Gemma, 4 versos por vez. Os dois
  pedidos foram escolhidos nestas mesmas letras, o que pode inflar as notas de ambos; só letras novas corrigem isso.
- **Uma nota desigual:** no primeiro verso em chinês, "saguão" no lugar de plataforma contou como duro e "pátio" como erro de sentido. Vale no máximo um verso por modelo, não desfaz o
  empate, e fica para o segundo avaliador.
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
| Hy-MT3 7B Q4, sem mmap | 5,1 GB | 5,9 | 0,8 | **6,7 GB** | nada | 2,2 s | 32 s |
| Hy-MT3 7B IQ3_M, sem mmap | 3,6 GB | 4,3 | 0,6 | **4,9 GB** | nada | 1,9 a 2,1 s | 24 a 28 s |
| o mesmo, no mínimo que se conseguiu (com mmap) | 3,6 GB | 3,8 | 0,6 | **4,3 GB** | até o arquivo inteiro | 2,7 s | 25 s |
| Gemma 4 E4B QAT, sem mmap | 5,2 GB | 3,1 | 3,8 | **6,9 GB** | nada | 1,0 s | 14 s |
| Gemma 4 E4B QAT, com mmap | 5,2 GB | 3,1 | 0,8 a 0,9 | **3,9 a 4,0 GB** | 5,2 GB | 1,0 a 1,3 s | 14 a 19 s |
| Gemma 4 E4B Q3_K_M, com mmap | 4,1 GB | 2,7 | 0,6 | **3,3 GB** | 4,1 GB | 1,2 a 1,5 s | 14 a 24 s |
| Gemma 4 E2B QAT, com mmap | 3,4 GB | 1,6 | 0,6 | **2,1 GB** | 3,4 GB | 0,9 a 1,1 s | 8 a 21 s |

Com mmap, o arquivo inteiro aparece na memória do processo, porque a máquina tinha RAM livre. É cache: o sistema pode tirá-lo sem gravar nada. **Não foi medido** o que acontece com
pouca RAM livre, nem a velocidade depois que ele é tirado.

O formato limpo do pedido não muda a memória do Gemma. Os tempos maiores são de uma volta com o PC ocupado por outros trabalhos.

- **Por que o Gemma prende tão menos que o arquivo:** uma tabela de consulta (`per_layer_token_embd`), de 1,9 GB no E2B, 2,3 no E4B oficial e 1,6 no
  de 3 bits, só é lida nas linhas das palavras que aparecem. Com mmap ela fica em cache que o sistema pode descartar, em vez de presa. O app usa hoje `--load-mode none`, que a prende inteira: trocar
  para o Gemma exige trocar isso também.
- **O que cada ajuste rende no 7B IQ3_M:** contexto de 2048, 0,27 GB; cache KV em 8 bits, 0,13 GB; lotes de 128, 0,1 GB. A nota com esses ajustes não foi medida. Somados, não
  chegam a 4 GB. No Gemma, guardar no máximo 2 pontos de retomada (`--ctx-checkpoints 2`) poupa 0,2 GB no E2B e 0,6 no E4B, sem custo de tempo.
- **Ao lado da sincronia** (0,64 GB, medida antes), a soma estimada é de 2,8 GB com o E2B, 4,0 com o E4B de 3 bits e 4,6 com o E4B oficial: abaixo do teto de 5 GB, sem precisar
  revezar. O 7B de 3 bits fica no limite mesmo no mínimo (4,9) e passa dele sem os ajustes (5,5); o de 4 bits passa sozinho.

**Por quanto tempo ela fica ocupada.** Carregar leva de 2 a 5 s com o arquivo no cache do sistema e de 6 a 19 s do disco; houve cargas de até 29 s com o disco disputado por outros trabalhos. Carregar, traduzir a letra
e descarregar dá, então, uns 10 a 25 s por música com o E2B, 17 a 30 s com o E4B e 26 a 33 s com o 7B de 3 bits, com o arquivo no cache. Do disco, o 7B ocupou a memória por 45 s em 3 bits e 48 s em 4. Hoje o motor espera 5 minutos parado antes de sair. Sair logo depois da
letra custa só a carga na música seguinte, e a primeira linha dela em 3 a 8 s com o arquivo no cache.

**Só com CPU** (6 threads, máquina dividida com outros trabalhos; 4 versos por vez, medido antes do formato limpo):

| | Preso | Memória necessária ao todo | Primeiros versos | Por verso |
|---|---|---|---|---|
| Gemma 4 E2B, mmap, `--no-repack` | 0,25 GB | uns 1,7 GB | 3,3 s | 0,8 s |
| o mesmo, com a reordenação dos pesos | 1,3 GB | a mesma ordem: os pesos usados são a cópia reordenada | 23 s, com a máquina carregada | 1,2 s |
| Gemma 4 E4B QAT, com a reordenação | 2,6 GB | não separada | 15 s | 2,2 s |

"Ao todo" conta os pesos lidos a cada palavra, que o sistema pode descartar mas teria de reler. O E2B tem a velocidade do Hy-MT3 1.8B (0,8 s por verso). A nota dele vem da placa: na CPU, as respostas não foram julgadas.

## Recomendação provisória

**Gemma 4: o E4B oficial onde há placa com memória livre, o E2B só com CPU ou com pouca memória de vídeo.** Uma família só, com a mesma licença. O E4B oficial empata com o de 3 bits na
nota e custa 0,6 GB a mais, mas vem pronto da Google e foi, com o pedido final, o único dos dois sem verso trocado de lugar. Antes de trocar, falta:

- **Certeza da nota:** 6 letras novas por língua em ko, ja e zh, 3 nas outras, e um segundo avaliador, também às cegas. Nada foi medido com o Gemma para o inglês, nem de it, fr, es, de, nl, pl, vi, el e ar.
- **Pouca RAM livre:** se o Gemma continua rápido quando o sistema tira o arquivo do cache.
- **A qualidade na CPU:** as respostas da CPU não foram julgadas.
- **O Mac e o Windows:** nada disto foi medido neles, e por isso o Mac fica fora da recomendação. Lá a memória é uma só, e o Metal pode prender o arquivo inteiro que aqui é
  descartável: é preciso olhar a memória presa (wired) além da do processo.
- **O app:** hoje ele usa `--load-mode none` e a gramática numa linha só; o Gemma precisa das duas coisas mudadas.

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
