# Task 10: tradução local para pt-BR

Data: 2026-12-06. Scripts: `translate-sample.py` (Opus-MT em CTranslate2 int8), `translate-llm.py` e `run-translate-llm.sh` (LLM via llama.cpp), em `spikes/sync-gate/` no repo privado arquivado `lyric-overlay-plus`.
Amostra: 16 linhas de cada uma de 5 letras (KO, JA, ZH, EN, ES). As letras e as traduções ficam fora do git, numa pasta local, porque são protegidas por direito autoral.
Medido num desktop Linux: Ryzen 5 5600 com 6 threads, carregado por outras tarefas, e RX 6750 XT pelo Vulkan.

## Avaliação

Quem avaliou foi o agente, que lê as cinco línguas. O critério é o sentido certo, o português natural e o tom, linha a linha. A porcentagem é a fração de linhas aceitáveis.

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
