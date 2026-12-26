# A melhor tradução com pouca memória (26/12/2026)

Investigação pedida depois de [translation.md](translation.md): o Hy-MT3 7B traduz bem, mas prende uns 6 GB. O modelo do app não mudou.

**Resultado:** o **Gemma 4 E4B** fica no nível do 7B com 3,3 GB presos, e o **Gemma 4 E2B** fica uns 3 pontos abaixo dele com 2,1 GB, menos que os
3,7 GB do Qwen de hoje. As notas são de um avaliador só, em 2 letras por língua, e só de ko, ja e zh para o português: é uma triagem, ainda não a
certeza.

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

## Notas da triagem

Versos certos de ko, ja e zh para o português, 168 por modelo (56 por língua), com as respostas de todos embaralhadas e sem o nome do modelo. O intervalo é
de 95 %, sorteando versos; como os versos são de só duas letras por língua, o verdadeiro é mais largo.

| Modelo | ko | ja | zh | Total | Diferença para o 7B Q4 |
|---|---|---|---|---|---|
| Index-Translate 9B Q3_K_M (teto) | 96 % | 95 % | 100 % | 97 % [94, 99] | +4 [−1, +8] |
| Gemma 4 E4B Q3_K_M | 98 a 100 % | 95 a 96 % | 93 a 95 % | 96 % [93, 99] | +2 a +3 [−2, +8] |
| Gemma 4 E4B QAT Q4_0 (oficial) | 100 % | 95 % | 82 a 93 % | 92 a 96 % [88, 99] | −1 a +2 [−6, +7] |
| Hy-MT3 7B IQ3_M | 95 % | 96 % | 93 % | 95 % [91, 98] | +1 [−2, +5] |
| Hy-MT3 7B Q4_K_M | 96 % | 95 % | 89 % | 93 % [89, 97] | |
| Hy-MT3 7B Q3_K_S | 89 % | 93 % | 96 % | 93 % [89, 96] | −1 [−4, +3] |
| Gemma 4 E2B QAT Q4_0 (oficial) | 88 a 96 % | 88 a 93 % | 88 % | 89 a 90 % [85, 95] | −3 a −4 [−10, +2] |
| Index-Translate 2B Q8 | 79 % | 84 % | 96 % | 86 % [81, 92] | −7 [−13, −1] |
| Hy-MT3 1.8B Q8 | 73 % | 79 % | 79 % | 77 % [70, 83] | −17 [−24, −10] |
| Qwen3 4B, o melhor pedido | 36 % | 61 % | 61 % | 52 % [45, 60] | −41 [−49, −33] |

Só na letra 2 (72 versos): Hy-MT3 7B IQ3_XXS, 83 %; MiLMMT-46 4B, 85 %. Abaixo de uns 3,4 GB de arquivo, o 7B começa a perder.

- **As duas pontas de um intervalo** são os dois pedidos medidos: 4 e 8 versos por vez. No chinês, os lotes do Gemma às vezes deslocam uma tradução para o verso ao lado: é o
  que derruba o oficial para 82 % com 8 versos.
- **O 7B ganhou 3 pontos** com o pedido oficial em chinês no lugar do inglês. Os dois estão aqui no melhor pedido de cada um.
- **Rigor:** em 548 respostas que voltaram a aparecer, 30 mudaram de nota, todas de errado para certo. As notas novas são um pouco mais generosas
  que as de `translation.md`, e o 1.8B e o Qwen, julgados antes, ficam um pouco prejudicados na comparação.
- **Os pedidos foram escolhidos nas mesmas letras** em que receberam a nota, o que também a infla. As letras novas do próximo passo corrigem isso.

## Memória

`llama-server` b13368 numa Radeon RX 6700 e num Ryzen 5 5600, com uma letra de 88 versos (coreano), contexto de 4096. "Preso" é o que o sistema não pode tirar: a placa,
a RAM que a placa reserva e a memória do processo. O arquivo mapeado (mmap) fica fora: o sistema o descarta quando precisa.

| Na placa | Download | Placa | RAM | **Preso** | Primeiros versos | Letra inteira |
|---|---|---|---|---|---|---|
| Qwen3 4B Q4 (como no app) | 2,5 GB | 3,2 | 0,5 | **3,7 GB** | 0,4 s | 18 s |
| Hy-MT3 7B Q4, sem mmap | 5,1 GB | 5,8 | não medida | **mais de 5,8 GB** | 1 s | não medida |
| Hy-MT3 7B IQ3_M, sem mmap | 3,6 GB | 4,3 | 0,6 | **4,9 GB** | 1,9 s | 24 s |
| o mesmo, no mínimo que se conseguiu | 3,6 GB | 3,8 | 0,6 | **4,3 GB** | 2,7 s | 25 s |
| Gemma 4 E4B QAT, sem mmap | 5,2 GB | 3,1 | 3,8 | **6,9 GB** | 1,0 s | 14 s |
| Gemma 4 E4B QAT, com mmap | 5,2 GB | 3,1 | 0,9 | **3,9 GB** | 1,0 a 1,3 s | 14 s |
| Gemma 4 E4B Q3_K_M, com mmap | 4,1 GB | 2,7 | 0,6 | **3,3 GB** | 1,2 a 1,5 s | 14 s |
| Gemma 4 E2B QAT, com mmap | 3,4 GB | 1,6 | 0,6 | **2,1 GB** | 0,9 s | 8 a 10 s |

- **Por que o Gemma prende tão menos que o arquivo:** uma tabela de consulta (`per_layer_token_embd`), de 1,9 GB no E2B, 2,3 no E4B oficial e 1,6 no
  de 3 bits, só é lida nas linhas das palavras que aparecem. Com mmap ela fica no disco. O app usa hoje `--load-mode none`, que a prenderia inteira: trocar
  para o Gemma exige trocar isso também.
- **O que cada ajuste rende no 7B IQ3_M:** contexto de 2048, 0,27 GB; cache KV em 8 bits, 0,13 GB; lotes de 128, 0,1 GB. A nota com esses ajustes não foi medida. Somados, não
  chegam a 4 GB. No Gemma, guardar no máximo 2 pontos de retomada (`--ctx-checkpoints 2`) poupa 0,2 GB no E2B e 0,6 no E4B, sem custo de tempo.
- **Ao lado da sincronia** (0,64 GB, medida antes), a soma estimada é de 2,8 GB com o E2B, 4,0 com o E4B de 3 bits e 4,6 com o E4B oficial: todos abaixo do teto de 5 GB, sem precisar
  revezar.

**Por quanto tempo ela fica ocupada.** Carregar leva de 2 a 5 s com o arquivo no cache do sistema e de 6 a 19 s do disco; houve cargas de até 29 s com o disco disputado por outros trabalhos. Carregar, traduzir a letra
e descarregar dá, então, uns 10 a 25 s por música com o E2B e 17 a 35 s com o E4B. Hoje o motor espera 5 minutos parado antes de sair. Sair logo depois da
letra custa só a carga na música seguinte, e a primeira linha dela em 3 a 6 s com o arquivo no cache.

**Só com CPU** (6 threads, máquina dividida com outros trabalhos; 4 versos por vez):

| | Memória do processo | Arquivo em uso, descartável | Primeiros versos | Por verso |
|---|---|---|---|---|
| Gemma 4 E2B, mmap, `--no-repack` | 0,25 GB | uns 1,4 GB | 3,3 s | 0,8 s |
| o mesmo, com a reordenação dos pesos | 1,3 GB | uns 1,4 GB | 23 s, com a máquina carregada | 1,2 s |
| Gemma 4 E4B QAT, mmap | 2,6 GB | uns 2,8 GB | 15 s | 2,2 s |

O E2B só com CPU tem a mesma velocidade do Hy-MT3 1.8B (0,8 s por verso), com 12 pontos a mais.

## Recomendação provisória

**Gemma 4: o E4B onde há placa ou Mac, o E2B só com CPU ou com pouca memória de vídeo.** Uma família só, com a mesma licença. Antes de trocar, falta:

- **Certeza da nota:** 6 letras novas por língua em ko, ja e zh, 3 nas outras, e um segundo avaliador. Nada foi medido ainda com o Gemma para o inglês, nem de it, fr, de, nl, pl, vi, el e ar.
- **Qual arquivo do E4B:** o oficial, da Google, prende 3,9 GB; o de 3 bits, da Unsloth, prende 3,3 GB e foi igual ou melhor na triagem. Um arquivo de terceiro teria de ser refeito por nós do peso
  oficial.
- **O lote no chinês**, que às vezes desloca uma tradução.
- **O Mac e o Windows:** nada disto foi medido neles. No Mac a memória é uma só, e o mmap com Metal pode se comportar de outro jeito.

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
