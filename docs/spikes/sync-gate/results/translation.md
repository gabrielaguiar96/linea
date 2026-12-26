# Task 10: tradução local para pt-BR

> **Nenhum destes motores está no Linea.** Em 2026-12-26 o dono decidiu pela tradução na internet (spec 4.6). Em 324 versos de coreano, japonês e chinês, com dois avaliadores às cegas, a fração de versos certos foi: Claude Haiku 5.5, 97 e 98 %; Gemma E4B, 89 e 92 %; E2B, 82 e 83 %; Qwen, 69 e 72 %; modelo do macOS, 66 e 66 %. O que segue é o registro do que foi medido até ali; os programas e scripts citados estão no histórico do git.

Data: 2026-12-06. Scripts: `translate-sample.py` (Opus-MT em CTranslate2 int8), `translate-llm.py` e `run-translate-llm.sh` (LLM via llama.cpp), em `spikes/sync-gate/` no repo privado arquivado `lyric-overlay-plus`.
Amostra: 16 linhas de cada uma de 5 letras (KO, JA, ZH, EN, ES). As letras e as traduções ficam fora do git, numa pasta local, porque são protegidas por direito autoral.
Medido num desktop Linux: Ryzen 5 5600 com 6 threads, carregado por outras tarefas, e RX 6750 XT pelo Vulkan.

## Avaliação

Quem avaliou foi o agente, que lê as cinco línguas. O critério é o sentido certo, o português natural e o tom, linha a linha. A porcentagem é a fração de linhas aceitáveis.

**Estes números valem só para esta amostra** (16 linhas por língua, avaliadas sabendo qual era o motor). Refeita às cegas em 2026-12-26, com
outras letras, a nota do Qwen3 4B em coreano, japonês e chinês é de 35 a 52 %, e não de 85 a 90 %: ver "A qualidade, às cegas".

| Língua | Opus-MT | Qwen3 1.7B Q4 | Qwen3 4B Instruct Q4 |
|---|---|---|---|
| Coreano | ~65% (base ko-en; o tc-big ko-en sai em branco ou com lixo) | ~60% | **~90%**, natural |
| Japonês | ~30%, inventa frases | ~35%, pulou 6 de 16 linhas | **~85%** |
| Chinês | ~70% | ~70% | **~90%** |
| Inglês | ~75%, literal | ~60% ("poison" → "poeira") | **~85%** |
| Espanhol | **~85%** | ~10%, quase não traduz | ~80% |

## Tamanho e tempo

| Modelo | Disco | 16 linhas, só CPU | 16 linhas, GPU (Vulkan) |
|---|---|---|---|
| Opus-MT (por par; KO/JA/ZH passam pelo inglês: +238 MB do en→pt) | 80–238 MB | 0,7–1,4 s | não medido |
| Qwen3 1.7B Q4_K_M | 1057 MB | 6–9 s | não medido |
| Qwen3 4B Instruct 2507 Q4_K_M | 2382 MB | 18–93 s | **1,8–3,3 s** |

## Achados

- **pt-BR:** o Opus-MT en→pt sai em português de Portugal, a menos que se passe o código `>>pob<<`. Com o código, sai em pt-BR.
- **Gemma 3** ficou fora. O Hugging Face só libera o download depois de aceitar a licença numa conta logada, e o app não teria como baixar sozinho.
- **Só o Qwen3 4B** dá tradução de qualidade de produto em KO, JA e ZH. Ele passa do limite de ~1 GB e é lento só na CPU: uma letra inteira, de ~50 linhas, leva 1–5 min.
- **Com GPU, o Qwen3 4B é viável.** Uma letra inteira leva ~6–10 s e pode ser traduzida enquanto a música toca. No Mac, o Metal deve ficar na mesma faixa (não medido).
- **O Opus-MT serve para ES→PT** e, com ressalvas, para EN→PT, com modelos pequenos e rápidos.
- **Não medido:** romanização (coreano e japonês com kana precisam de análise morfológica) e o Qwen3 4B no Metal do Mac.

# Runtimes e destino inglês (plano 6, Task 1)

Data: 2026-12-25. Tudo medido nas máquinas do GitHub pelo `translate-gate.yml`, com as letras inventadas de
`crates/linea-translate/examples/lyrics` (32 linhas em ko, ja, zh, en, es e pt; 8 nas outras), pelo caminho do app: a rota, a sessão,
os modelos baixados e conferidos. Linux e Windows têm 4 CPUs virtuais e nenhuma GPU; o Mac é uma VM de um M1, com Metal.

## Opus-MT no CTranslate2, dentro do processo

`ct2rs` 0.12.0 com CTranslate2 em int8. As duas conversões são nossas (`scripts/translate/convert-opus.sh`): as publicadas são de
terceiros, e só do en-pt. Duas rodadas deram os mesmos bytes. O vocabulário dos dois modelos tem `>>pob<<`, e as amostras de
EN→PT e ES→PT saem em pt-BR.

| Sistema | Aritmética | Partida do modelo | 16 linhas, 4 hipóteses | Biblioteca a mais | Compilação a frio |
|---|---|---|---|---|---|
| Linux | **ruy** | 0,12 s | **1,6–1,8 s** | `libstdc++` | 2 min 18 s |
| Linux | oneDNN | 0,13 s | 0,5 s | `libstdc++`, `libgomp` | 11 min 49 s |
| Mac | **ruy + Accelerate** | 0,2 s | **2,3–2,7 s** | nenhuma | 2 min 29 s |
| Windows, CRT dinâmico | ruy | não linka: `LNK2038`, `/MT` contra `/MD` | | | |
| Windows, CRT estático | ruy | 0,5 s | 10,9–12,9 s | nenhuma | 3 min 38 s |
| Windows, CRT estático | **oneDNN** | 0,9 s | **1,8–2,5 s** | `VCOMP140.DLL` | 13 min 0 s |

- **Escolha:** em negrito. No Linux o ruy já fica abaixo de 2 s, sem mais uma biblioteca do sistema nem 9 min de compilação. No
  Windows o ruy é seis vezes mais lento que o oneDNN, e a `VCOMP140.DLL` é das que o CrispASR já exige e o instalador já confere.
- **O CRT estático vale para o workspace inteiro no Windows** (`.cargo/config.toml`), porque um programa só aceita um.
- Só com a parte de inferência do oneDNN, a compilação a frio no Windows cai para 10 min 45 s.

Por tamanho de lote, no `translate_gate`, com 32 linhas (o maior lote / a letra inteira, em segundos):

| Sistema | Letra | 4 | 8 | 16 |
|---|---|---|---|---|
| Linux | en | 1,1 / 7,1 | 1,4 / 5,4 | **2,5 / 4,8** |
| Linux | es | 0,9 / 5,6 | 1,4 / 5,0 | **2,3 / 4,5** |
| Windows | en | 0,5 / 2,5 | 0,5 / 2,0 | **1,0 / 1,8** |
| Windows | es | 0,4 / 2,2 | 0,5 / 1,7 | **0,8 / 1,6** |

- **Lote: 16 linhas.** Com 4 as primeiras linhas chegam antes, mas ao lado da sincronia cada lote espera a vez dele, e a letra inteira
  demora três vezes mais (ver "A sincronia ao lado da tradução").

## Qwen3 4B no `llama-server`, só CPU

Linux e Windows do GitHub, 4 CPUs virtuais. O tempo é do pedido até o primeiro lote e até a letra inteira (32 linhas), com o servidor já
de pé; do processo aberto até o modelo pronto são 1,4 a 2,9 s no Linux e 2,3 s no Windows, com o arquivo recém-baixado ainda na memória do
sistema (com o disco frio, não medido). Todas as respostas vieram com o número de linhas pedido, em lotes de 1, 4, 8 e 16.

Para o inglês, no Linux, por tamanho de lote (primeiro lote / letra inteira, em segundos):

| Origem | 1 | 4 | 8 | 16 |
|---|---|---|---|---|
| ko | **3,0 / 62** | 5,9 / 50 | 11,6 / 46 | 20,9 / 44 |
| ja | **2,4 / 38** | 2,7 / 28 | 5,8 / 25 | 11,1 / 25 |
| zh | **3,6 / 57** | 4,1 / 41 | 7,8 / 36 | 15,6 / 35 |
| es | **5,3 / 86** | 7,8 / 64 | 13,7 / 58 | 25,7 / 54 |
| pt | **3,5 / 72** | 6,8 / 58 | 13,7 / 54 | 25,9 / 53 |

Para o português, um lote por linha:

| Origem | Linux | Windows |
|---|---|---|
| ko | 4,5 / 72 | 2,6 / 45 |
| ja | 3,6 / 71 | 1,9 / 45 |
| zh | 3,7 / 67 | não medido |

As outras oito línguas (8 linhas) deram 3,9 a 4,9 s até a primeira para o português e 2,7 a 3,4 s para o inglês.

- **Lote na CPU: 1 linha.** O de 4 passa do limite de 6 s em es e pt. A letra inteira de 32 linhas sai em 40 s a 1 min 30 s.
- **Contexto:** mandar as linhas já traduzidas custa 0,8 s no primeiro lote de ko e 11 s na letra inteira (61 s sem, 72 s com; máquinas diferentes do mesmo tipo).
- **Ao lado da sincronia, sem a trava do app** (dois programas, 20 pedidos de fala): a mediana vai de 0,53 para 7,8 s, e o pior de 1,2 para
  10,8 s. Dentro do app nenhum lote começa enquanto um trecho corre, e o que já corria tem prioridade baixa: ver "No app".

## O Mac do GitHub, com Metal

É uma VM de um M1, com a GPU virtualizada: os tempos do Qwen não valem para um Mac de verdade (a rodada no Mac do dono é a decisão 9),
mas a memória e o funcionamento sim.

| Letra (32 linhas, para o português) | Partida | Primeiras linhas | Letra inteira |
|---|---|---|---|
| en (Opus-MT, lotes de 16) | 0,3 s | 1,3 s | 2,4 s |
| es (Opus-MT, lotes de 16) | 0,4 s | 1,3 s | 2,6 s |
| ko (Qwen, lotes de 8) | não separada do download | 32 a 54 s | 159 a 177 s |
| ja (Qwen, lotes de 8) | | 32 a 40 s | 131 a 152 s |

- **Por tamanho de lote** (primeiro lote / letra inteira): ko 12,8 / 223 s e ja 7,7 / 215 s com 1 linha; ko 20,6 / 154 s e ja 15,8 / 139 s com 4; ko 61 / 150 s e
  ja 73 / 168 s com 16. Nenhuma linha ficou sem tradução.
- **Memória no pico:** `llama-server` 3,1 GB e CrispASR 0,64 GB, 3,7 GB juntos, abaixo do teto de 5 GB. O processo com os dois Opus-MT
  chegou a 0,62 GB.
- **Não medido no Mac:** a tradução para o inglês. O GitHub não deu máquina para esse trabalho.

## Uma placa de vídeo de verdade, com Vulkan

Um PC com Linux e uma Radeon da série RX 6700 (12 GB), pelo caminho do app. O GitHub não tem máquina com placa.

- **Letra em coreano** (32 linhas, lotes de 8, servidor de pé): primeiras linhas em 1,2 s, letra inteira em 4,5 s.
- **No app, com a primeira carga do modelo lida do disco:** primeiras linhas em 14,9 s, letra inteira em 24,2 s.
- **A sincronia:** 0,46 s sozinha, 0,55 s com o Qwen traduzindo (duas das cinco voltas em 1,3 e 1,7 s) e 0,44 s com ele partindo.
- **Enquanto toca**, uma linha a cada 3 s e a sincronia ouvindo a música inteira: 31 de 32 linhas prontas antes da vez delas.
- **Memória comum:** `llama-server` 0,2 GiB e CrispASR 0,7 GiB; os pesos ficam na placa.

## No app, com os modelos reais

`translate-app.yml`, Linux do GitHub, só CPU; o app de verdade sob o Xvfb, com os modelos já baixados (`tests/e2e/translate.e2e.test.ts`).
As máquinas do GitHub variam até o dobro entre rodadas: cada número abaixo é a faixa de várias, e as comparações são de uma mesma rodada.

| Letra (32 linhas, para o português) | Letra na tela | Primeiras linhas, depois da letra | Letra inteira |
|---|---|---|---|
| en (Opus-MT) | 0,2 a 0,3 s | 1,8 a 3,6 s | 3,2 a 6,8 s |
| es (Opus-MT) | 0,2 a 0,3 s | 1,7 a 3,9 s | 2,7 a 7,4 s |
| ko (Qwen, com a partida do servidor) | 0,1 a 0,3 s | 5,1 a 13,9 s | 50 a 105 s |

- **Ouvida de novo:** a tradução vem do disco, 0,5 s depois da música.
- **Memória residente dos dois servidores:** 3,6 a 4,0 GiB, com o modelo lido (`--load-mode none`). Mapeado, o padrão do `llama-server`, eram
  5,2 GiB, acima do teto de 5 GB: a CPU guarda os pesos na ordem dela, e as páginas do arquivo ficam em dobro. No Windows, não medida.
- **O preço de ler:** cerca de 4 s a mais nas primeiras linhas da primeira letra que usa o Qwen.
- **O servidor some** 0,2 a 0,3 s depois de a tradução ser desligada, e 0,2 a 2,3 s depois de a pessoa sair ou de o app cair.
- **Trocar de faixa no meio de um lote:** o servidor ainda trabalha 1,0 a 1,1 s (mediana de 5; 1,8 s no pior caso) no que já não serve. Fica
  assim: a sincronia não espera por ele, e nos primeiros trechos da faixa nova ele está suspenso.
- **Pular para o fim da música:** a linha de lá vem 2,6 a 5,6 s depois.

### A sincronia ao lado da tradução

Da letra na tela à correção dos tempos, na letra falada em espanhol; mediana de 5 voltas, antes (ee349fc) e depois, na mesma máquina:

| Ao lado de | Antes | Depois |
|---|---|---|
| nada | 1,28 s | 1,31 s |
| Opus-MT, de 16 em 16 linhas | 1,24 s | igual ao de antes |
| Qwen já carregado | 1,33 s | 1,33 s |
| Qwen partindo | **10,0 s** (uma volta: antes ele só partia uma vez) | **1,29 s** |

- **O que atrasava era a partida do Qwen**, que lê 2,4 GB e os arruma na memória. Suspendê-lo enquanto o trecho corre resolve, e a letra
  inteira não termina depois (19 s, contra 26 s na volta de antes).
- **Depois dos primeiros tempos** a sincronia e o Qwen dividem o processador: um trecho, que traz 13 s de música nova, passa de 1,0 a
  1,7 s para até 4,6 s. Continua a ouvir mais depressa do que a música toca, e a letra já está no tempo dela.
- **Os 3,5 a 4,0 s medidos antes** com o Qwen já carregado não se repetem: aquele teste não esperava que os servidores acabassem o que
  tinham da faixa anterior, e agora espera.
- **Opus-MT de 4 em 4 linhas**, testado e recusado: a sincronia fica igual (1,23 s), e a tradução da faixa vai de 2,0 para 6,6 a 8,4 s.

**Com o servidor de fala ainda por partir**, no PC com a Radeon: o app aberto de novo a cada volta, os modelos fora do cache do disco, voltas
com e sem tradução alternadas. Mediana (menor e maior), da letra na tela à correção:

| | CPU, sem tradução | CPU, com o Qwen | Vulkan, sem tradução | Vulkan, com o Qwen |
|---|---|---|---|---|
| Os dois partindo juntos (4 voltas) | 1,6 s (1,4 a 1,9) | 1,9 s (1,6 a 2,1) | 1,7 s (1,6 a 2,1) | 2,0 s (1,9 a 2,4) |
| O Qwen no meio de outra letra (3 voltas) | 1,6 s (1,6 a 2,3) | 1,8 s (1,8 a 2,1) | 2,1 s (1,7 a 4,0) | 1,7 s (1,4 a 2,2) |

Uma vez, fora destas voltas, o servidor de fala levou 13,6 s para partir nessa máquina, com o Qwen traduzindo. Não se repetiu em
nenhuma das 28, e a causa não foi achada.

### A letra enquanto toca

A letra em coreano, com a música andando e a sincronia ouvindo a faixa inteira ao lado (adiantada: 136 s de áudio em 17 a 32 s, no começo).
Linhas com a tradução pronta antes da vez delas, de 32; cada número é uma volta, e as máquinas não são as mesmas:

| Qual linha vai primeiro | Uma linha a cada 4 s | Uma linha a cada 3 s |
|---|---|---|
| A cantada (antes) | 24 e 25 | 0 e 23 |
| A seguinte à cantada | 21 | 0 |
| **A que dá tempo de chegar na hora (o que ficou)** | **25 e 25** | **26 e 21** |
| Placa de vídeo (Vulkan, 8 linhas por lote) | não medido | 31 |

- **Só na CPU, nem toda linha chega a tempo.** Com uma linha a cada 4 s, as atrasadas são as do começo (até a 7ª), enquanto a sincronia
  ouve a faixa e o servidor parte. Com uma a cada 3 s, numa das voltas atrasaram também três do fim, de 0,6 a 2,2 s. As linhas que a
  música já passou são traduzidas depois das outras, mais de um minuto atrasadas ou só depois de ela acabar.
- **Numa máquina lenta**, mirar a linha cantada entrega todas atrasadas: foi o 0 de 32. Refeita a conta com os tempos medidos em três
  máquinas, a regra nova leva de 0 para 14, de 4 para 23 e de 22 para 27 linhas a tempo. É conta, não medida.
- **Sem a sincronia ao lado** (a faixa ouvida antes, ou sem áudio): de 21 a 32 de 32, com a regra de antes.

# A qualidade, às cegas

Data: 2026-12-26. Duas letras inventadas: a de `crates/linea-translate/examples/lyrics` (32 versos) e uma segunda, de outro assunto e mais
coloquial, em `examples/lyrics/second` (24 versos; ko, ja e zh). As outras oito línguas têm só 8 versos cada uma: por língua, o número delas é
indício, não medida.

**Como foi avaliado.** Para cada verso, as respostas distintas de todas as condições, embaralhadas e sem dizer de onde vinham; cada uma é
certa ou errada (sentido certo **e** português ou inglês natural; gênero errado, sobra de texto e verso trocado são erro). Entre as novas voltavam
respostas já avaliadas: 454 de 460 tiveram a mesma nota. Quem avaliou foi um só, o agente. Com 56 versos por língua, uma diferença de menos de
uns 10 pontos não diz nada. As condições foram escolhidas na primeira letra; a segunda foi escrita depois e serve de confirmação.

Tudo com temperatura 0 e a mesma semente, na mesma placa de vídeo (Vulkan), e com a gramática da escrita (abaixo), menos a primeira linha da
tabela, que é o pedido de antes (`json_schema`): com a gramática ela dá a mesma nota.

## O que muda no Qwen3 4B

Para o português, versos certos em ko, ja e zh (letra 1, 96 versos; as que passaram à letra 2, 168 no total):

| Pedido | Letra 1 | As duas |
|---|---|---|
| 1 linha, com o que já foi traduzido (**o do app só com CPU**) | 40 % | 35 % |
| 1 linha, sem o que já foi traduzido | 33 % | |
| 1 linha, com a letra inteira à vista | 35 % | |
| 1 linha, com as duas coisas | 46 % | |
| 1 linha, temperatura 0,7 | 40 % | |
| **1 linha, pedido em português** | 48 % | **47 %** |
| 4 linhas | 52 % | 52 % |
| 8 linhas (**o do app com placa**) | 51 % | 52 % |
| 8 linhas, pedido em português | 49 % | 48 % |
| 8 linhas, com a letra inteira à vista | 50 % | |
| A letra inteira de uma vez | 52 % | 52 % |
| A letra inteira, temperatura 0,7 | 51 % | |

- **Nenhum pedido passa de 52 %.** O limite é o modelo, não o pedido.
- **Tirar o que já foi traduzido piora.** O refrão errado se repete igual, mas o resto perde o fio.
- **Uma linha por vez, pedida em inglês, a segunda letra em chinês voltou inteira em inglês**: a primeira resposta saiu em inglês e as outras 23
  a seguiram. A regra da escrita não vê isso, porque o inglês também é latino. Pedida em português, não aconteceu, e a nota sobe: é como
  o app pede agora. Com 8 linhas o pedido em português não ajuda, e numa letra trocou versos de lugar: esse continua em inglês.

## Modelos mais novos

**Hy-MT3** (Tencent, 2026-11-24), em GGUF do próprio autor. Apache-2.0; o `LICENSE.txt` diz que não há restrição além da licença, e portanto vale
na União Europeia, no Reino Unido e na Coreia do Sul, que a licença do HY-MT1.5 excluía. Traduz entre 102 línguas, com as 14 daqui.

| Arquivo | Revisão | sha256 |
|---|---|---|
| `Hy-MT3-1.8B-Q8_0.gguf` (1,9 GB) | `02969629feae5b30a9c084179517a5de188f8862` | `03e246991a57d31fe01ac203331e032eabd327ffd0098e570411b811f6119af8` |
| `Hy-MT3-1.8B-Q4_K_M.gguf` (1,3 GB) | a mesma | `bae6e591103654ff43ef0de7d1492f6e6df1f955505f6bb2cc52e86fc399a942` |
| `Hy-MT3-7B-Q4_K_M.gguf` (5,1 GB) | `4447cb3fa166b0a9b7219fe942a7fa979ac46423` | `e08a5098918c6615e1a84fbe714637237bfdc832e17761bdde4bb65878eb17c9` |
| `Hy-MT3-7B-IQ2.gguf` (3,9 GB) | a mesma | `78a1aea29301d7aab917ce9fe29ed22f37713ea4c2a61bd0459d307930977e50` |

Outros modelos, e versões menores do 7B, estão em [translation-small-memory.md](translation-small-memory.md), que é posterior e muda a recomendação abaixo.

**Versos certos.** O pedido de cada um é o melhor dos que o app pode fazer, a partir da linha cantada:

| Para o português | Qwen, 1 linha (era o do app na CPU) | Qwen, 8 linhas (app na placa) | Hy-MT3 1.8B Q8 | Hy-MT3 7B IQ2 | Hy-MT3 7B Q4 |
|---|---|---|---|---|---|
| ko (56) | 25 % | 46 % | 73 % | 89 % | **96 %** |
| ja (56) | 54 % | 54 % | 79 % | 80 % | **89 %** |
| zh (56) | 25 % | 55 % | 79 % | 82 % | **86 %** |
| it, fr, de, nl, pl, vi, el, ar (8 cada) | 55 % | 69 % | 81 % | 89 % | **94 %** |

| Para o inglês | Qwen, 1 linha (app na CPU) | Qwen, 8 linhas (app na placa) | Hy-MT3 1.8B Q8 | Hy-MT3 7B Q4 |
|---|---|---|---|---|
| ko (24) | 62 % | 67 % | 88 % | **100 %** |
| ja (24) | 79 % | 71 % | 75 % | **92 %** |
| zh (24) | 83 % | 71 % | 75 % | **100 %** |
| es (32) | não medido | 94 % | 94 % | 94 % |
| pt (32) | não medido | 91 % | 84 % | **97 %** |

O pedido em português (114 tokens, contra 99) custa uns 0,6 s até a primeira linha só com CPU: de 5,8 a 6,8 s para 6,4 a 7,4 s no tipo mais lento de máquina do
GitHub, e de 3,6 a 4,5 s para 4,1 a 5,2 s no mais rápido. O resto da letra leva o mesmo tempo.

Com o pedido em português, o Qwen de 1 linha dá 36 % em ko, 46 % em ja, 59 % em zh e 61 % nas outras oito, para o português.

- **1.8B**, 4 linhas por vez, com as anteriores na conversa. Cada mensagem: `Please translate the following text into {língua}. Note that the
  translation style must strictly conform to [natural, colloquial song lyrics]:`, uma linha em branco e os versos, um por linha. O Q4 dele dá de 3 a 12
  pontos a menos que o Q8.
- **7B**, 1 linha por vez, sem conversa, com a letra inteira como fundo: `[Background Information]`, a letra, `Please translate the following
  text into {língua}, taking the provided background information into consideration.`, `[Source Text]` e o verso. Nenhum verso depende da
  tradução de outro, e um erro não se propaga. Com mais de uma linha e o fundo, ele devolve a letra toda.
- **O 1.8B com a letra de fundo** às vezes despeja a letra inteira no primeiro verso; com o 7B não aconteceu.

**Custo**, num desktop com Ryzen 5 5600 (6 threads) e uma Radeon da série RX 6700, com outros trabalhos na máquina (os tempos na CPU variam até o dobro):

| | Qwen3 4B | Hy-MT3 1.8B Q8 | Hy-MT3 7B IQ2 | Hy-MT3 7B Q4 |
|---|---|---|---|---|
| Download | 2,5 GB | 1,9 GB | 3,9 GB | 5,1 GB |
| Placa: por verso | 0,14 s | 0,13 s | 0,27 s | 0,28 s |
| Placa: memória de vídeo | 3,2 GB | 2,3 GB | 4,6 GB | 5,8 GB |
| Só CPU: por verso | 1,7 a 3,3 s | 0,8 s | 4,2 s | 3,3 a 4,4 s |
| Só CPU: primeira resposta | 1 a 6 s | 3,3 s (4 linhas) | 13 s | 11 a 14 s |
| Só CPU: memória do servidor | 3,2 GB | 2,3 GB | 4,6 GB | 5,9 GB |

**Não medidos:** o Hy-MT3 no Mac e no Windows; o 7B IQ2 para o inglês; it, fr, de, nl, pl, vi, el e ar para o inglês, em qualquer motor.

## Recomendação

(De antes de [translation-small-memory.md](translation-small-memory.md).)

**Trocar o Qwen3 4B pelo Hy-MT3, no tamanho que a máquina aguenta:** o **7B Q4** onde há placa com uns 6 GB livres, além do que a fala usa, e no Mac, e o **1.8B Q8** só com CPU.
A regra de hoje só pergunta se há placa; falta-lhe o limite de memória, que o `llama-server --list-devices` já diz.

- **7B Q4:** 86 a 100 % em ko, ja e zh, nos dois destinos. Em chinês para o português são 48 de 56 (86 %): no limite dos 85 %, e não acima dele com folga.
- **1.8B Q8:** melhor que o Qwen por 20 pontos ou mais em ko, ja e zh para o português; para o inglês ganha em ko e fica igual ou 1 a 2 versos atrás em ja, zh, es
  e pt. Com menos download, menos memória e cerca de metade do tempo só com CPU.

É do dono:

- **O teto de 5 GB** para os dois servidores juntos (decisão 6 do plano). Num Mac, onde a memória é uma só, a estimativa (soma do que se mediu no Linux e
  no Mac do GitHub) é de 6,5 GB com o 7B Q4 e de 5,3 GB com o IQ2: os dois passam. Se o teto ficar, o Mac fica com o 1.8B Q8.
- **Lançar as línguas que não chegam a 85 %.** Só com CPU, com o 1.8B: ko, ja e zh para o português (73, 79 e 79 %), ja e zh para o inglês (75 %) e, no
  limite, pt para o inglês (84 %). O 7B ali leva 3 a 4 s por verso e 11 a 14 s até o primeiro: não acompanha a música.
- **Se ficar o Qwen:** ko, ja e zh ficam abaixo de 85 % em toda máquina e nos dois destinos.

# A escrita da língua da pessoa

O Qwen às vezes deixa uma palavra como estava: "At坐 na parada, o último ônibus partiu", "The rain伞 you left at my house".

- **Antes:** nas rodadas do `translate-gate` com as linhas no log (Linux, Windows e Mac), 4 de 2.730 linhas, as mesmas 2 em duas rodadas; todas do
  Qwen (4 de 2.090), nenhuma do Opus-MT (0 de 640).
- **A regra** é uma tabela (`crates/linea-translate/src/writing.rs`): toda letra é latina; números, pontuação, símbolos e emoji passam. Uma palavra que já estava
  assim no original não é exceção: quem lê a tradução não lê aquela escrita.
- **Na origem:** a gramática do pedido, feita da mesma tabela, só deixa o Qwen escrever aqueles caracteres. Custo: nenhum que se meça, nem na placa
  (6,1 s por letra com e sem) nem na CPU (40,0 e 41,5 s, uma volta depois da outra).
- **O que a regra não vê:** uma resposta noutra língua de escrita latina, como a letra em chinês que voltou em inglês. O pedido em português evita-a nas
  letras medidas; nada a detecta.
- **Na chegada:** a mesma regra confere a linha, de qualquer motor. A que falha fica sem tradução, e não serve de exemplo para as seguintes. O
  motor escreveria o mesmo de novo, e por isso a letra é guardada sem ela.
- **Depois:** nenhuma, contando também as linhas vazias, onde a conferência esconderia uma falha da gramática. Pelo caminho do app: PC com placa, todas as línguas e
  os dois destinos, 0 de 1.056; GitHub (rodada 51888433772), 0 de 1.376 no Linux e no Windows, com os dois motores. No Mac do GitHub, 12 de 1.024: 8 são os dois versos já em inglês, e 4 são um lote que passou dos 180 s do pedido (a VM fazia 3 tokens por segundo), não a escrita. No PC, no Linux e no Windows,
  as únicas vazias, antes e depois, são os dois versos que já estavam em inglês, com destino inglês. As duas linhas que falhavam: "Sentado na parada, o último ônibus já partiu" e "That raincoat you left at my house". A escrita está certa; o sentido
  da segunda, não (é guarda-chuva), e isso é da qualidade do modelo. Na bancada desta página, 0 de 8.656.
