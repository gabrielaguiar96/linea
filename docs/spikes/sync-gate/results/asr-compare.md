# Cohere Transcribe 2 e Qwen3-ASR contra MOSS e Phonon (2026-12-07)

Mesmo harness e mesmas flags da `moss-quantized-table.md`: pedaços de 15 s, casamento por palavra, 15 faixas, partindo do primeiro verso e do meio. Desktop Linux: Ryzen 5 5600 (6 threads), RX 6750 XT (Vulkan, sem ROCm). Os scripts citados (`*.mjs`) ficam em `spikes/sync-gate/`, no repo privado arquivado `lyric-overlay-plus`.

## Veredito

**O Cohere Transcribe 2 Nano (450M, Apache-2.0) empata com o MOSS na qualidade, em todas as línguas, e corrige muito mais rápido.**
- **Qualidade:** mesma ordem de erro por trecho do MOSS Q8 nas 15 faixas.
  - Melhor em vampire-live, super-shy, velha-infância e love-wins-all.
  - Pior em telephone partindo do 1º verso (1.897 × 909 ms, o clipe com cenas inseridas) e em light-years (≤300 ms: 66% × 85%).
- **Velocidade, 1ª correção (ms de processamento):**
  - Vulkan, os dois residentes no mesmo servidor CrispASR: nano 0,2–5,8 s (mediana 0,56 s), MOSS Q8 1,1–11,8 s (mediana 2,8 s). Cerca de 5× mais rápido.
    - O MOSS pelo moss-transcribe.cpp, que recarrega o modelo a cada pedaço, levou 2,6–76 s (mediana 7,7 s).
    - Por pedaço de 15 s: nano 0,6 s, MOSS residente 1,9–2,6 s.
  - CPU: nano 0,9–9,9 s, contra 9,6–84 s do MOSS Q8 pelo CLI. O MOSS residente na CPU não foi medido.
- **Tamanho:** GGUF Q8 com 504 MB, contra 942 MB do MOSS Q8 (mudler) e 1,4 GB do MOSS Q8 no CrispASR (cstr).
- **Tempo por palavra nativo:** vem de cabeças de timestamp do próprio modelo, a 10 ms. Já o MOSS devolve trechos, e o harness espalha as palavras uniformemente dentro de cada trecho.
- **Runtime sem Python:** CrispASR (MIT, ggml: CPU, Metal, Vulkan, CUDA) em modo servidor com o modelo residente.
  - O GGUF Q8 reproduz quase igual a versão Python: mesmas palavras e tempos no pedaço de teste e o mesmo erro na maioria das faixas.
  - Diferenças: kickback no 1º verso foi de 98 para 129 ms na CPU. Com o mesmo GGUF, o Vulkan e a CPU divergem num caso: usseewa partindo do meio dá 199 ms · 62% no Vulkan e 139 ms · 79% na CPU.
- **O MOSS no CrispASR (`moss-diarize`, GGUF da cstr) erra mais que o moss-transcribe.cpp:**
  - telephone partindo do 1º verso: 28 s, contra 909 ms;
  - vampire-live e love-wins-all-live partindo do meio: não corrige;
  - usseewa partindo do meio: 516 ms, contra 154 ms.

  Portanto, um runtime único (CrispASR) só serve sem perda para o nano. Quem quiser o MOSS precisa do moss-transcribe.cpp.
- **No Mac (medido, M-series 16 GB):** MLX 8 bit (`mlx-community/cohere-transcribe-2.0-nano-8bit`, 565 MB), pelo mlx-audio 0.6.10 instalado do GitHub (o suporte entrou em 2026-12-07 e ainda não está no PyPI).
  - **Qualidade:** a mesma do desktop Linux.
  - **Velocidade:** ~0,15 s por pedaço de 15 s; 1ª correção em 0,12–2 s, contra 0,5–4,5 s do MOSS MLX.
  - **Divergência de backend:** em telephone partindo do meio, o MLX não corrige (como o MOSS MLX), e o Vulkan corrige (924 ms).
  - **Dois pedaços sem resultado:** o nano MLX devolveu vazio em 2 pedaços (os runtimes do desktop Linux, em 0).

**Qwen3-ASR:** só o 0.6B foi medido, numa triagem de 7 faixas com 6 pedaços por caso.
- Erra mais que o nano: piorou bzrp-53 para 964 ms (o LRCLIB cru tinha 483) e não corrigiu telephone nem velha-infância.
- Em bf16 na CPU leva 20–100 s até a 1ª correção. Em fp32 o pico de RAM foi 9,3 GB.
- O 1.7B e o Cohere 2B (3,4 e 4,3 GB) ficam fora do teto de ~1 GB e foram interrompidos.

**Nemotron 3.5 Transcribe:** a licença (OpenMDW-1.1) é permissiva, mas o modelo é um MoE de 30B (20 GB no IQ4). Fica fora pelo tamanho.

## Ressalvas

- **Assimetria de dica de língua:** o MOSS e o Phonon rodaram sem dica de língua. O Cohere e o Qwen receberam a língua da letra, como prevê a spec 4.4: a letra chega antes, então a língua já se sabe antes de ouvir.
- **MOSS via CLI:** as colunas "MOSS Q8 · CLI" recarregam o modelo a cada pedaço. A comparação justa de velocidade é com o MOSS residente no CrispASR, que aparece numa tabela própria abaixo.
- **Máquina carregada:** o desktop Linux estava com carga de 20–80 por causa de outros processos. Os tempos de CPU têm ruído; o Vulkan sofre menos com isso.
- **Queda no Vulkan:** o servidor do CrispASR caiu uma vez no Vulkan, com carga 83, na 10ª faixa. A conexão fechou no meio do pedido. A segunda rodada completa não teve queda. O app precisa supervisionar e reiniciar o processo.
- **Colunas antes e depois da correção:** "MOSS Q8 CPU" é anterior à correção do 1º pedaço (ver `moss-quantized-table.md`); partindo do meio pode estar pessimista. "Phonon CPU" e "MOSS Q8 Vulkan" são posteriores.

Célula: erro por trecho · % ≤300 ms · 1ª correção (ms de processamento; — = nunca).


#### Início: primeiro verso

| faixa | língua | LRCLIB cru | Phonon CPU | MOSS Q8 CPU | MOSS Q8 Vulkan | nano Python CPU | nano GGUF Q8 CPU | nano GGUF Q8 Vulkan |
|---|---|---|---|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 124 ms · 83% · 8156 | 115 ms · 80% · 17343 | 115 ms · 80% · 12955 | 104 ms · 80% · 4492 | 124 ms · 80% · 5330 | 106 ms · 80% · 5796 |
| fufn | en | 50200 ms | 230 ms · 66% · 1797 | 190 ms · 67% · 9587 | 190 ms · 67% · 2599 | 210 ms · 67% · 1242 | 210 ms · 67% · 1103 | 210 ms · 67% · 311 |
| anti-hero | en | 372 ms | 297 ms · 53% · 3819 | 278 ms · 53% · 18830 | 282 ms · 53% · 5397 | 286 ms · 58% · 2318 | 286 ms · 58% · 5867 | 286 ms · 58% · 639 |
| telephone | en | 239290 ms | 28280 ms · 18% · 3063 | 909 ms · 27% · 21265 | 909 ms · 27% · 5936 | 1897 ms · 18% · 2929 | 1897 ms · 18% · 5907 | 1897 ms · 18% · 511 |
| vampire-live | en | 5759 ms | 333 ms · 38% · 1217 | 387 ms · 43% · 10357 | 389 ms · 40% · 2999 | 337 ms · 45% · 1225 | 337 ms · 45% · 2098 | 337 ms · 45% · 210 |
| bzrp-53 | es | 483 ms | 436 ms · 32% · 3464 | 421 ms · 43% · 18723 | 421 ms · 43% · 5034 | 454 ms · 43% · 2399 | 454 ms · 43% · 2597 | 454 ms · 43% · 402 |
| tqg | es | 10430 ms | 110 ms · 88% · 2571 | 110 ms · 88% · 20640 | 110 ms · 88% · 5866 | 135 ms · 81% · 3201 | 135 ms · 81% · 3013 | 135 ms · 81% · 545 |
| super-shy | ko | 571 ms | 290 ms · 54% · 4621 | 311 ms · 44% · 33130 | 342 ms · 41% · 11813 | 272 ms · 54% · 5836 | 272 ms · 54% · 5176 | 272 ms · 54% · 862 |
| o-sol | pt | 226 ms | 226 ms · 62% · — | 226 ms · 62% · — | 226 ms · 62% · — | 226 ms · 62% · — | 226 ms · 62% · — | 226 ms · 62% · — |
| velha-infancia | pt | 165 ms | 285 ms · 52% · 5323 | 363 ms · 34% · 59647 | 369 ms · 34% · 13021 | 315 ms · 48% · 7747 | 315 ms · 48% · 6329 | 315 ms · 48% · 565 |
| love-wins-all | ko | 32804 ms | n/d | 74 ms · 100% · 18987 | 74 ms · 100% · 4892 | 43 ms · 94% · 967 | 41 ms · 94% · 873 | 45 ms · 97% · 204 |
| love-wins-all-live | ko | 5328 ms | n/d | 54 ms · 97% · 18520 | 44 ms · 97% · 13458 | 120 ms · 97% · 3777 | 115 ms · 97% · 3726 | 115 ms · 97% · 541 |
| kickback | ja | 294 ms | n/d | 115 ms · 88% · 19911 | 115 ms · 88% · 6442 | 98 ms · 88% · 2396 | 129 ms · 88% · 2765 | 113 ms · 88% · 491 |
| usseewa-first-take | ja | 28594 ms | n/d | 189 ms · 77% · 18319 | 189 ms · 77% · 12851 | 178 ms · 74% · 15654 | 168 ms · 77% · 9048 | 148 ms · 75% · 2689 |
| light-years | zh | 495 ms | n/d | 219 ms · 85% · 18534 | 219 ms · 85% · 6119 | 250 ms · 66% · 5028 | 250 ms · 66% · 2643 | 250 ms · 66% · 558 |

#### Início: meio da música

| faixa | língua | LRCLIB cru | Phonon CPU | MOSS Q8 CPU | MOSS Q8 Vulkan | nano Python CPU | nano GGUF Q8 CPU | nano GGUF Q8 Vulkan |
|---|---|---|---|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 263 ms · 61% · — | 140 ms · 83% · 58388 | 140 ms · 83% · 21798 | 183 ms · 65% · 8302 | 183 ms · 65% · 9040 | 183 ms · 65% · 1467 |
| fufn | en | 50200 ms | 130 ms · 84% · 927 | 120 ms · 87% · 21920 | 120 ms · 87% · 4573 | 120 ms · 84% · 1562 | 120 ms · 84% · 1074 | 120 ms · 84% · 290 |
| anti-hero | en | 372 ms | 338 ms · 30% · — | 338 ms · 30% · — | 338 ms · 30% · — | 338 ms · 30% · — | 338 ms · 30% · — | 338 ms · 30% · — |
| telephone | en | 239290 ms | 28966 ms · 15% · 4329 | 834 ms · 21% · 51131 | 834 ms · 21% · 23393 | 924 ms · 18% · 5935 | 924 ms · 18% · 9900 | 924 ms · 18% · 1080 |
| vampire-live | en | 5759 ms | 5642 ms · 0% · — | 599 ms · 15% · 47818 | 599 ms · 15% · 22849 | 407 ms · 35% · 6087 | 407 ms · 35% · 7943 | 407 ms · 35% · 1062 |
| bzrp-53 | es | 483 ms | 438 ms · 33% · 1866 | 332 ms · 48% · 33859 | 332 ms · 48% · 26379 | 345 ms · 48% · 2423 | 345 ms · 48% · 4405 | 345 ms · 48% · 552 |
| tqg | es | 10430 ms | 115 ms · 89% · 1590 | 120 ms · 89% · 21835 | 120 ms · 89% · 6070 | 165 ms · 84% · 4033 | 165 ms · 84% · 3480 | 165 ms · 84% · 552 |
| super-shy | ko | 571 ms | 537 ms · 35% · — | 308 ms · 46% · — | 368 ms · 42% · — | 277 ms · 54% · 4607 | 277 ms · 54% · 7487 | 277 ms · 54% · 1003 |
| o-sol | pt | 226 ms | 198 ms · 66% · — | 198 ms · 66% · — | 198 ms · 66% · — | 198 ms · 66% · — | 198 ms · 66% · — | 198 ms · 66% · — |
| velha-infancia | pt | 165 ms | 210 ms · 52% · — | 210 ms · 52% · — | 210 ms · 52% · — | 210 ms · 52% · — | 210 ms · 52% · — | 210 ms · 52% · — |
| love-wins-all | ko | 32804 ms | n/d | 109 ms · 100% · 28118 | 107 ms · 100% · 29577 | 97 ms · 100% · 4571 | 82 ms · 100% · 6970 | 82 ms · 100% · 685 |
| love-wins-all-live | ko | 5328 ms | n/d | 78 ms · 100% · 38562 | 78 ms · 100% · 76107 | 79 ms · 100% · 1792 | 79 ms · 100% · 4266 | 79 ms · 100% · 410 |
| kickback | ja | 294 ms | n/d | 122 ms · 93% · 19844 | 125 ms · 93% · 7693 | 128 ms · 100% · 2347 | 133 ms · 100% · 5746 | 125 ms · 100% · 582 |
| usseewa-first-take | ja | 28594 ms | n/d | 139 ms · 83% · 12150 | 154 ms · 83% · 3747 | 171 ms · 83% · 3022 | 139 ms · 79% · 4265 | 199 ms · 62% · 609 |
| light-years | zh | 495 ms | n/d | 509 ms · 11% · 84301 | 509 ms · 11% · 23667 | 509 ms · 11% · — | 509 ms · 11% · — | 509 ms · 11% · — |

## Segurança: a 1ª correção nos 30 s seguintes (spec 5.3)

Célula: erro mediano das linhas nos 30 s depois da correção · % dessas linhas a mais de 1 s (— = não corrigiu).

- **Os erros são do casamento e do gate, não do modelo.** Os quatro motores erram nas mesmas faixas:
  - bzrp-53 partindo do 1º verso: 14% das linhas acima de 1 s em todos;
  - telephone: 29% acima de 1 s;
  - velha-infância: todos pioram a letra crua (165 ms → 300–570 ms), e o nano piora menos.
- **Exclusivo do nano:** super-shy partindo do meio, com 677 ms e 33% acima de 1 s. Ali o MOSS nunca corrige.
- **Em bzrp-53 partindo do 1º verso:** o nano e o Phonon pioram (770 e 795 ms, contra 483 ms crus); o MOSS fica em ~428 ms.
- **Para o plano 4:** não aplicar offset pequeno quando a letra crua já está perto (ideia já registrada no RESULTS.md), seja qual for o modelo.

#### Início: primeiro verso

| faixa | língua | LRCLIB cru | Phonon CPU | MOSS Q8 Vulkan CLI | MOSS MLX Mac | nano Q8 Vulkan |
|---|---|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 140 ms · 0% | 74 ms · 0% | 110 ms · 0% | 50 ms · 0% |
| fufn | en | 50200 ms | 260 ms · 0% | 238 ms · 0% | 238 ms · 0% | 240 ms · 0% |
| anti-hero | en | 372 ms | 242 ms · 0% | 226 ms · 0% | 226 ms · 0% | 247 ms · 0% |
| telephone | en | 239290 ms | 324 ms · 29% | 376 ms · 29% | 376 ms · 29% | 444 ms · 29% |
| vampire-live | en | 5759 ms | 114 ms · 13% | 136 ms · 13% | 110 ms · 13% | 108 ms · 0% |
| bzrp-53 | es | 483 ms | 795 ms · 14% | 428 ms · 14% | 425 ms · 14% | 770 ms · 14% |
| tqg | es | 10430 ms | 120 ms · 0% | 195 ms · 0% | 150 ms · 0% | 225 ms · 0% |
| super-shy | ko | 571 ms | 203 ms · 22% | 325 ms · 22% | 233 ms · 22% | 178 ms · 11% |
| o-sol | pt | 226 ms | — | — | — | — |
| velha-infancia | pt | 165 ms | 430 ms · 0% | 447 ms · 0% | 570 ms · 0% | 300 ms · 0% |
| love-wins-all | ko | 32804 ms | n/d | 25 ms · 0% | n/d | 99 ms · 0% |
| love-wins-all-live | ko | 5328 ms | n/d | 23 ms · 0% | n/d | 140 ms · 0% |
| kickback | ja | 294 ms | n/d | 156 ms · 0% | n/d | 188 ms · 0% |
| usseewa-first-take | ja | 28594 ms | n/d | 173 ms · 0% | n/d | 193 ms · 0% |
| light-years | zh | 495 ms | n/d | 134 ms · 0% | n/d | 141 ms · 0% |

#### Início: meio da música

| faixa | língua | LRCLIB cru | Phonon CPU | MOSS Q8 Vulkan CLI | MOSS MLX Mac | nano Q8 Vulkan |
|---|---|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | — | 103 ms · 0% | 103 ms · 0% | 192 ms · 0% |
| fufn | en | 50200 ms | 115 ms · 0% | 115 ms · 0% | 120 ms · 0% | 120 ms · 0% |
| anti-hero | en | 372 ms | — | — | — | — |
| telephone | en | 239290 ms | — ms · 0% | — ms · 0% | — ms · 0% | — ms · 0% |
| vampire-live | en | 5759 ms | — | 443 ms · 0% | 488 ms · 0% | 286 ms · 0% |
| bzrp-53 | es | 483 ms | 624 ms · 25% | 573 ms · 25% | 487 ms · 25% | 574 ms · 25% |
| tqg | es | 10430 ms | 150 ms · 0% | 120 ms · 0% | 120 ms · 0% | 165 ms · 0% |
| super-shy | ko | 571 ms | — | — | — | 677 ms · 33% |
| o-sol | pt | 226 ms | — | — | — | — |
| velha-infancia | pt | 165 ms | — | — | — | — |
| love-wins-all | ko | 32804 ms | n/d | 103 ms · 0% | n/d | 77 ms · 0% |
| love-wins-all-live | ko | 5328 ms | n/d | 70 ms · 0% | n/d | 246 ms · 0% |
| kickback | ja | 294 ms | n/d | 194 ms · 0% | n/d | 124 ms · 0% |
| usseewa-first-take | ja | 28594 ms | n/d | 173 ms · 0% | n/d | 172 ms · 0% |
| light-years | zh | 495 ms | n/d | 218 ms · 0% | n/d | — |






## Velocidade justa: MOSS e nano residentes no mesmo servidor (CrispASR, Vulkan)

Célula: erro por trecho · % ≤300 ms · 1ª correção (ms de processamento; — = nunca).

#### Início: primeiro verso

| faixa | língua | LRCLIB cru | MOSS Q8 Vulkan CLI | MOSS Q8 Vulkan residente (CrispASR) | nano Q8 Vulkan residente (CrispASR) |
|---|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 115 ms · 80% · 12955 | 131 ms · 80% · 2831 | 106 ms · 80% · 5796 |
| fufn | en | 50200 ms | 190 ms · 67% · 2599 | 190 ms · 69% · 1077 | 210 ms · 67% · 311 |
| anti-hero | en | 372 ms | 282 ms · 53% · 5397 | 206 ms · 60% · 2543 | 286 ms · 58% · 639 |
| telephone | en | 239290 ms | 909 ms · 27% · 5936 | 28153 ms · 15% · 5524 | 1897 ms · 18% · 511 |
| vampire-live | en | 5759 ms | 389 ms · 40% · 2999 | 454 ms · 32% · 5035 | 337 ms · 45% · 210 |
| bzrp-53 | es | 483 ms | 421 ms · 43% · 5034 | 409 ms · 45% · 2201 | 454 ms · 43% · 402 |
| tqg | es | 10430 ms | 110 ms · 88% · 5866 | 95 ms · 86% · 2689 | 135 ms · 81% · 545 |
| love-wins-all | ko | 32804 ms | 74 ms · 100% · 4892 | 62 ms · 100% · 1760 | 45 ms · 97% · 204 |
| super-shy | ko | 571 ms | 342 ms · 41% · 11813 | 307 ms · 49% · 11835 | 272 ms · 54% · 862 |
| love-wins-all-live | ko | 5328 ms | 44 ms · 97% · 13458 | 66 ms · 97% · 1832 | 115 ms · 97% · 541 |
| kickback | ja | 294 ms | 115 ms · 88% · 6442 | 134 ms · 88% · 2293 | 113 ms · 88% · 491 |
| usseewa-first-take | ja | 28594 ms | 189 ms · 77% · 12851 | 179 ms · 70% · 1618 | 148 ms · 75% · 2689 |
| o-sol | pt | 226 ms | 226 ms · 62% · — | 226 ms · 62% · — | 226 ms · 62% · — |
| velha-infancia | pt | 165 ms | 369 ms · 34% · 13021 | 340 ms · 43% · 4821 | 315 ms · 48% · 565 |
| light-years | zh | 495 ms | 219 ms · 85% · 6119 | 200 ms · 88% · 2016 | 250 ms · 66% · 558 |

#### Início: meio da música

| faixa | língua | LRCLIB cru | MOSS Q8 Vulkan CLI | MOSS Q8 Vulkan residente (CrispASR) | nano Q8 Vulkan residente (CrispASR) |
|---|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 140 ms · 83% · 21798 | 133 ms · 83% · 10453 | 183 ms · 65% · 1467 |
| fufn | en | 50200 ms | 120 ms · 87% · 4573 | 120 ms · 87% · 2591 | 120 ms · 84% · 290 |
| anti-hero | en | 372 ms | 338 ms · 30% · — | 338 ms · 30% · — | 338 ms · 30% · — |
| telephone | en | 239290 ms | 834 ms · 21% · 23393 | 29106 ms · 15% · — | 924 ms · 18% · 1080 |
| vampire-live | en | 5759 ms | 599 ms · 15% · 22849 | 5642 ms · 0% · — | 407 ms · 35% · 1062 |
| bzrp-53 | es | 483 ms | 332 ms · 48% · 26379 | 610 ms · 26% · 7925 | 345 ms · 48% · 552 |
| tqg | es | 10430 ms | 120 ms · 89% · 6070 | 105 ms · 89% · 3090 | 165 ms · 84% · 552 |
| love-wins-all | ko | 32804 ms | 107 ms · 100% · 29577 | 163 ms · 100% · 3226 | 82 ms · 100% · 685 |
| super-shy | ko | 571 ms | 368 ms · 42% · — | 293 ms · 54% · — | 277 ms · 54% · 1003 |
| love-wins-all-live | ko | 5328 ms | 78 ms · 100% · 76107 | 5346 ms · 0% · — | 79 ms · 100% · 410 |
| kickback | ja | 294 ms | 125 ms · 93% · 7693 | 135 ms · 87% · 3238 | 125 ms · 100% · 582 |
| usseewa-first-take | ja | 28594 ms | 154 ms · 83% · 3747 | 516 ms · 24% · 1279 | 199 ms · 62% · 609 |
| o-sol | pt | 226 ms | 198 ms · 66% · — | 198 ms · 66% · — | 198 ms · 66% · — |
| velha-infancia | pt | 165 ms | 210 ms · 52% · — | 210 ms · 52% · — | 210 ms · 52% · — |
| light-years | zh | 495 ms | 509 ms · 11% · 23667 | 509 ms · 11% · 9172 | 509 ms · 11% · — |

## Mac: nano em MLX contra MOSS e Phonon em MLX

Célula: erro por trecho · % ≤300 ms · 1ª correção (ms de processamento; — = nunca).
As colunas MOSS e Phonon no Mac são de 05/12: anteriores à correção do 1º pedaço e sem as faixas KO/JA/ZH acrescentadas depois (n/d).

#### Início: primeiro verso

| faixa | língua | LRCLIB cru | MOSS MLX Mac | Phonon MLX Mac | nano MLX Mac | nano Q8 Vulkan PC |
|---|---|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 118 ms · 83% · 783 | 125 ms · 83% · 262 | 110 ms · 78% · 262 | 106 ms · 80% · 5796 |
| fufn | en | 50200 ms | 190 ms · 67% · 529 | 230 ms · 66% · 85 | 210 ms · 67% · 142 | 210 ms · 67% · 311 |
| anti-hero | en | 372 ms | 278 ms · 55% · 1164 | 297 ms · 53% · 169 | 286 ms · 58% · 258 | 286 ms · 58% · 639 |
| telephone | en | 239290 ms | 894 ms · 24% · 1603 | 28300 ms · 18% · 253 | 1897 ms · 18% · 286 | 1897 ms · 18% · 511 |
| vampire-live | en | 5759 ms | 347 ms · 47% · 657 | 350 ms · 40% · 181 | 353 ms · 45% · 149 | 337 ms · 45% · 210 |
| bzrp-53 | es | 483 ms | 422 ms · 38% · 1288 | 405 ms · 30% · 162 | 429 ms · 45% · 269 | 454 ms · 43% · 402 |
| tqg | es | 10430 ms | 110 ms · 91% · 1475 | 125 ms · 88% · 166 | 125 ms · 84% · 357 | 135 ms · 81% · 545 |
| super-shy | ko | 571 ms | 324 ms · 46% · 2845 | 290 ms · 54% · 262 | 272 ms · 54% · 548 | 272 ms · 54% · 862 |
| o-sol | pt | 226 ms | 226 ms · 62% · — | 226 ms · 62% · — | 226 ms · 62% · — | 226 ms · 62% · — |
| velha-infancia | pt | 165 ms | 411 ms · 30% · 4454 | 265 ms · 55% · 301 | 315 ms · 48% · 673 | 315 ms · 48% · 565 |
| love-wins-all | ko | 32804 ms | n/d | n/d | 41 ms · 94% · 124 | 45 ms · 97% · 204 |
| love-wins-all-live | ko | 5328 ms | n/d | n/d | 115 ms · 97% · 395 | 115 ms · 97% · 541 |
| kickback | ja | 294 ms | n/d | n/d | 113 ms · 88% · 329 | 113 ms · 88% · 491 |
| usseewa-first-take | ja | 28594 ms | n/d | n/d | 168 ms · 79% · 1984 | 148 ms · 75% · 2689 |
| light-years | zh | 495 ms | n/d | n/d | 250 ms · 66% · 588 | 250 ms · 66% · 558 |

#### Início: meio da música

| faixa | língua | LRCLIB cru | MOSS MLX Mac | Phonon MLX Mac | nano MLX Mac | nano Q8 Vulkan PC |
|---|---|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 140 ms · 83% · 3465 | 263 ms · 61% · — | 183 ms · 65% · 763 | 183 ms · 65% · 1467 |
| fufn | en | 50200 ms | 125 ms · 84% · 2073 | 50330 ms · 0% · — | 120 ms · 84% · 144 | 120 ms · 84% · 290 |
| anti-hero | en | 372 ms | 338 ms · 30% · — | 338 ms · 30% · — | 338 ms · 30% · — | 338 ms · 30% · — |
| telephone | en | 239290 ms | 28986 ms · 15% · 3721 | 29006 ms · 15% · 402 | 28916 ms · 6% · 709 | 924 ms · 18% · 1080 |
| vampire-live | en | 5759 ms | 592 ms · 15% · 3368 | 5642 ms · 0% · — | 407 ms · 35% · 607 | 407 ms · 35% · 1062 |
| bzrp-53 | es | 483 ms | 434 ms · 41% · 2873 | 458 ms · 33% · 163 | 345 ms · 48% · 300 | 345 ms · 48% · 552 |
| tqg | es | 10430 ms | 110 ms · 84% · 1817 | 100 ms · 89% · 174 | 165 ms · 84% · 304 | 165 ms · 84% · 552 |
| super-shy | ko | 571 ms | 309 ms · 50% · — | 537 ms · 35% · — | 277 ms · 54% · 709 | 277 ms · 54% · 1003 |
| o-sol | pt | 226 ms | 198 ms · 66% · — | 198 ms · 66% · — | 198 ms · 66% · — | 198 ms · 66% · — |
| velha-infancia | pt | 165 ms | 210 ms · 52% · — | 210 ms · 52% · — | 210 ms · 52% · — | 210 ms · 52% · — |
| love-wins-all | ko | 32804 ms | n/d | n/d | 97 ms · 100% · 361 | 82 ms · 100% · 685 |
| love-wins-all-live | ko | 5328 ms | n/d | n/d | 79 ms · 100% · 263 | 79 ms · 100% · 410 |
| kickback | ja | 294 ms | n/d | n/d | 125 ms · 100% · 308 | 125 ms · 100% · 582 |
| usseewa-first-take | ja | 28594 ms | n/d | n/d | 138 ms · 83% · 449 | 199 ms · 62% · 609 |
| light-years | zh | 495 ms | n/d | n/d | 509 ms · 11% · — | 509 ms · 11% · — |

## Mac: um runtime só (CrispASR com Metal)

O CrispASR não publica binário para Mac ARM, então foi compilado aqui (v0.8.57, alvo `crispasr-cli`, ~6 min com 4 núcleos).
- **Qualidade:** igual à do MLX, faixa a faixa. Em telephone partindo do meio, onde o MLX não corrige (28,9 s), o Metal corrige (924 ms), como o Vulkan.
- **Pedaços:** nenhum sem resultado, contra 2 no MLX.
- **Velocidade:** 1ª correção em 0,17–2,2 s, ~1,2–1,5× o MLX.
- **Carga:** a 1ª carga levou 12 s (compilação dos shaders Metal).
- **Consequência:** o mesmo runtime e o mesmo GGUF Q8 (504 MB) servem Mac, Windows e Linux, sem Python.
- **Empacotamento:** o binário compilado aqui ligou na `lame` e na `opus` do Homebrew. O build do app tem de desligá-las ou empacotá-las.

Célula: erro por trecho · % ≤300 ms · 1ª correção (ms de processamento; — = nunca).

#### Início: primeiro verso

| faixa | língua | LRCLIB cru | nano MLX Mac | nano CrispASR Metal Mac | nano CrispASR Vulkan PC |
|---|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 110 ms · 78% · 262 | 118 ms · 78% · 1502 | 106 ms · 80% · 5796 |
| fufn | en | 50200 ms | 210 ms · 67% · 142 | 210 ms · 67% · 192 | 210 ms · 67% · 311 |
| anti-hero | en | 372 ms | 286 ms · 58% · 258 | 286 ms · 58% · 352 | 286 ms · 58% · 639 |
| telephone | en | 239290 ms | 1897 ms · 18% · 286 | 1897 ms · 18% · 387 | 1897 ms · 18% · 511 |
| vampire-live | en | 5759 ms | 353 ms · 45% · 149 | 337 ms · 45% · 171 | 337 ms · 45% · 210 |
| bzrp-53 | es | 483 ms | 429 ms · 45% · 269 | 454 ms · 43% · 324 | 454 ms · 43% · 402 |
| tqg | es | 10430 ms | 125 ms · 84% · 357 | 135 ms · 81% · 365 | 135 ms · 81% · 545 |
| love-wins-all | ko | 32804 ms | 41 ms · 94% · 124 | 45 ms · 97% · 168 | 45 ms · 97% · 204 |
| super-shy | ko | 571 ms | 272 ms · 54% · 548 | 272 ms · 54% · 600 | 272 ms · 54% · 862 |
| love-wins-all-live | ko | 5328 ms | 115 ms · 97% · 395 | 115 ms · 97% · 441 | 115 ms · 97% · 541 |
| kickback | ja | 294 ms | 113 ms · 88% · 329 | 98 ms · 88% · 392 | 113 ms · 88% · 491 |
| usseewa-first-take | ja | 28594 ms | 168 ms · 79% · 1984 | 168 ms · 77% · 2218 | 148 ms · 75% · 2689 |
| o-sol | pt | 226 ms | 226 ms · 62% · — | 226 ms · 62% · — | 226 ms · 62% · — |
| velha-infancia | pt | 165 ms | 315 ms · 48% · 673 | 315 ms · 48% · 517 | 315 ms · 48% · 565 |
| light-years | zh | 495 ms | 250 ms · 66% · 588 | 250 ms · 66% · 367 | 250 ms · 66% · 558 |

#### Início: meio da música

| faixa | língua | LRCLIB cru | nano MLX Mac | nano CrispASR Metal Mac | nano CrispASR Vulkan PC |
|---|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 183 ms · 65% · 763 | 183 ms · 65% · 916 | 183 ms · 65% · 1467 |
| fufn | en | 50200 ms | 120 ms · 84% · 144 | 120 ms · 84% · 194 | 120 ms · 84% · 290 |
| anti-hero | en | 372 ms | 338 ms · 30% · — | 338 ms · 30% · — | 338 ms · 30% · — |
| telephone | en | 239290 ms | 28916 ms · 6% · 709 | 924 ms · 18% · 1593 | 924 ms · 18% · 1080 |
| vampire-live | en | 5759 ms | 407 ms · 35% · 607 | 407 ms · 35% · 1322 | 407 ms · 35% · 1062 |
| bzrp-53 | es | 483 ms | 345 ms · 48% · 300 | 345 ms · 48% · 372 | 345 ms · 48% · 552 |
| tqg | es | 10430 ms | 165 ms · 84% · 304 | 165 ms · 84% · 616 | 165 ms · 84% · 552 |
| love-wins-all | ko | 32804 ms | 97 ms · 100% · 361 | 82 ms · 100% · 472 | 82 ms · 100% · 685 |
| super-shy | ko | 571 ms | 277 ms · 54% · 709 | 277 ms · 54% · 755 | 277 ms · 54% · 1003 |
| love-wins-all-live | ko | 5328 ms | 79 ms · 100% · 263 | 79 ms · 100% · 322 | 79 ms · 100% · 410 |
| kickback | ja | 294 ms | 125 ms · 100% · 308 | 101 ms · 100% · 358 | 125 ms · 100% · 582 |
| usseewa-first-take | ja | 28594 ms | 138 ms · 83% · 449 | 127 ms · 79% · 483 | 199 ms · 62% · 609 |
| o-sol | pt | 226 ms | 198 ms · 66% · — | 198 ms · 66% · — | 198 ms · 66% · — |
| velha-infancia | pt | 165 ms | 210 ms · 52% · — | 210 ms · 52% · — | 210 ms · 52% · — |
| light-years | zh | 495 ms | 509 ms · 11% · — | 509 ms · 11% · — | 509 ms · 11% · — |

## Offset pequeno: aplicar sempre (`small-offset.mjs`, nano Metal)

A pergunta era se a 1ª correção deve ser descartada quando o offset é pequeno. A medida é o erro nos 30 s seguintes, com a correção aplicada e com o tempo cru do LRCLIB.

**Resposta: aplicar sempre (T = 0).**
- Offsets pequenos também melhoram a letra: olivia (−297 ms) vai de 247 para 50 ms, e anti-hero, kickback e light-years também melhoram.
- Só um caso piora: super-shy partindo do meio, com 677 ms contra 502 ms crus.
- Na tabela de segurança, bzrp-53 e velha-infância pareciam piorar, mas isso vinha da comparação com o erro cru da música inteira. Na mesma janela de 30 s, o corrigido empata com o cru: 770 × 798 ms e 300 × 300 ms.

| T (não aplica se \|offset\| < T) | casos que pioram > 100 ms | casos que melhoram > 100 ms | soma do erro |
|---|---|---|---|
| 0 ms | 1 | 19 | 5945 ms |
| 200 ms | 1 | 17 | 6256 ms |
| 300 ms | 1 | 15 | 6708 ms |
| 400 ms | 1 | 14 | 6850 ms |
| 500 ms | 1 | 13 | 7230 ms |
| 750 ms | 0 | 13 | 7055 ms |
| 1000 ms | 0 | 13 | 7055 ms |

## Letra sem tempo: alinhamento por palavra (nano Metal, música inteira)

O `alignUnsyncedWords` é o mesmo casamento monotônico por palavra, sem desempate por tempo: um alinhamento forçado da letra contra a transcrição da música inteira. As linhas sem âncora são interpoladas entre as vizinhas.

Antes, com o MOSS, o alinhamento era por trecho (`quality.md`).

| faixa | linhas com tempo | erro (MOSS, por trecho) | erro (nano, por palavra) | ≤300 ms (nano) |
|---|---|---|---|---|
| olivia-the-cure | 61/62 | 130 ms | 157 ms | 87% |
| fufn | 62/63 | 220 ms | 200 ms | 69% |
| anti-hero | 61/61 | 399 ms | 193 ms | 73% |
| telephone | 62/62 | 1300 ms | 1054 ms | 20% |
| vampire-live | 54/54 | 431 ms | 295 ms | 53% |
| bzrp-53 | 60/63 | 156 ms | 128 ms | 89% |
| tqg | 47/49 | 160 ms | 140 ms | 88% |
| love-wins-all | 30/38 | 526 ms | 51 ms | 81% |
| super-shy | 39/42 | 81 ms | 73 ms | 68% |
| love-wins-all-live | 26/38 | 128 ms | 118 ms | 86% |
| kickback | 36/46 | 2508 ms | 631 ms | 44% |
| usseewa-first-take | 50/53 | 242 ms | 79 ms | 74% |
| o-sol | 66/67 | 302 ms | 182 ms | 81% |
| velha-infancia | 59/62 | 805 ms | 335 ms | 36% |
| light-years | 41/41 | 214 ms | 253 ms | 59% |

## Faixa equivalente quando o navegador toca o clipe (`equivalent-clips.mjs`)

A busca usa o que a fonte informa no navegador: o título e o canal do próprio vídeo. Ela roda nos 12 clipes e versões ao vivo do spike, de `youtubeId` conhecido.

- **Regra de app** (Topic primeiro, sem versões alternativas): 10/12. Perde vampire-live e love-wins-all-live, porque o título traz "live".
- **Regra de navegador** (título idêntico primeiro, depois a duração mais próxima): 12/12.
- **O vídeo certo:** apareceu entre os 5 primeiros resultados em todas as 12 buscas.

Decisão no plano 4: a regra é escolhida pelo tipo de fonte. O navegador usa a regra de navegador; os apps, como o Spotify, usam a regra de app.


## Formato do áudio do YouTube: 251 (Opus) × 140 (AAC) — nano Metal, 15 faixas

O spike sempre usou o 251 (Opus em WebM, o que o navegador toca). O app, na 1ª versão do plano 4, baixava o 140 (AAC). Por correlação cruzada, o 140 começa 36 ms depois do 251. Além do deslocamento, o modelo ouve os dois de jeito diferente.

- **Partindo do 1º verso, soma do erro por trecho:** 4.926 ms com o 251 e 5.124 ms com o 140.
- **olivia, 1ª correção contra a legenda de referência (`offset-truth.mjs`):** 50 ms com o 251 e 230 ms com o 140. O LRCLIB cru dá 247 ms.
- **telephone partindo do meio:** só o 251 corrige (924 ms contra 28 s).
- **Partindo do meio, sem telephone:** o 140 sai um pouco melhor (3.103 × 3.141 ms).

**Decisão (plano 4):** baixar o 251 quando o vídeo o oferece e o 140 quando não.

Célula: erro por trecho · % ≤300 ms · 1ª correção (ms de processamento; — = nunca).

#### Início: primeiro verso

| faixa | língua | LRCLIB cru | 251 (spike) | 140 (AAC) |
|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 118 ms · 78% · 1502 | 159 ms · 80% · 320 |
| fufn | en | 50200 ms | 210 ms · 67% · 192 | 230 ms · 67% · 121 |
| anti-hero | en | 372 ms | 286 ms · 58% · 352 | 317 ms · 48% · 223 |
| telephone | en | 239290 ms | 1897 ms · 18% · 387 | 1860 ms · 15% · 244 |
| vampire-live | en | 5759 ms | 337 ms · 45% · 171 | 297 ms · 51% · 118 |
| bzrp-53 | es | 483 ms | 454 ms · 43% · 324 | 452 ms · 36% · 228 |
| tqg | es | 10430 ms | 135 ms · 81% · 365 | 165 ms · 84% · 253 |
| love-wins-all | ko | 32804 ms | 45 ms · 97% · 168 | 96 ms · 94% · 91 |
| super-shy | ko | 571 ms | 272 ms · 54% · 600 | 310 ms · 49% · 385 |
| love-wins-all-live | ko | 5328 ms | 115 ms · 97% · 441 | 116 ms · 97% · 191 |
| kickback | ja | 294 ms | 98 ms · 88% · 392 | 109 ms · 85% · 243 |
| usseewa-first-take | ja | 28594 ms | 168 ms · 77% · 2218 | 188 ms · 68% · 981 |
| o-sol | pt | 226 ms | 226 ms · 62% · — | 226 ms · 62% · — |
| velha-infancia | pt | 165 ms | 315 ms · 48% · 517 | 285 ms · 54% · 315 |
| light-years | zh | 495 ms | 250 ms · 66% · 367 | 314 ms · 49% · 219 |

#### Início: meio da música

| faixa | língua | LRCLIB cru | 251 (spike) | 140 (AAC) |
|---|---|---|---|---|
| olivia-the-cure | en | 253 ms | 183 ms · 65% · 916 | 175 ms · 65% · 742 |
| fufn | en | 50200 ms | 120 ms · 84% · 194 | 130 ms · 84% · 125 |
| anti-hero | en | 372 ms | 338 ms · 30% · — | 338 ms · 30% · — |
| telephone | en | 239290 ms | 924 ms · 18% · 1593 | 28429 ms · 18% · 559 |
| vampire-live | en | 5759 ms | 407 ms · 35% · 1322 | 317 ms · 45% · 614 |
| bzrp-53 | es | 483 ms | 345 ms · 48% · 372 | 345 ms · 48% · 411 |
| tqg | es | 10430 ms | 165 ms · 84% · 616 | 145 ms · 89% · 262 |
| love-wins-all | ko | 32804 ms | 82 ms · 100% · 472 | 71 ms · 94% · 199 |
| super-shy | ko | 571 ms | 277 ms · 54% · 755 | 331 ms · 46% · 701 |
| love-wins-all-live | ko | 5328 ms | 79 ms · 100% · 322 | 60 ms · 100% · 279 |
| kickback | ja | 294 ms | 101 ms · 100% · 358 | 111 ms · 100% · 204 |
| usseewa-first-take | ja | 28594 ms | 127 ms · 79% · 483 | 163 ms · 83% · 132 |
| o-sol | pt | 226 ms | 198 ms · 66% · — | 198 ms · 66% · — |
| velha-infancia | pt | 165 ms | 210 ms · 52% · — | 210 ms · 52% · — |
| light-years | zh | 495 ms | 509 ms · 11% · — | 509 ms · 11% · — |


