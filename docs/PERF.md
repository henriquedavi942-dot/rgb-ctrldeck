# Medições e Metas de Desempenho (`docs/PERF.md`)

> Todas as medições são feitas com o **Basalt descarregado** (`http://127.0.0.1:8080` offline), em build `release` (quando aplicável ao RGB95).

## 1. Ambiente de Medição (Régua da Fase 0)
- **Data:** 2026-12-29
- **CPU:** AMD Ryzen 5 7500F (6C / 12T)
- **RAM:** 32 GB DDR5 (2×16 GB 6000 MT/s)
- **GPU:** NVIDIA GeForce RTX 5070 (12 GB VRAM) — `nvidia-smi` baseline: 5% util, 2687 MiB used, 38.33 W
- **Monitor:** 2560×1440
- **Basalt:** `OFFLINE` (verificado antes da coleta)
- **Metodologia:** 5 amostras consecutivas (~3–6 s por amostra via `Get-Process` e contadores `\GPU Engine(*)\Utilization Percentage` e `\GPU Process Memory(*)\Dedicated Usage`). CPU % normalizado pelo total de 12 threads lógicos.

## 2. Régua de Comparação — Apps Originais (Fase 0)

| App | Processos | CPU média (%) | Working Set (MB) | Memória Privada (MB) | GPU média (%) | VRAM dedicada (MB) |
|---|---:|---:|---:|---:|---:|---:|
| **SignalRGB** (v2.5.86) | 3 | **2,32%** | **516,0 MB** | **751,0 MB** | **0,00%** | **5,7 MB** |
| **Jungle Leopard Display** | 6 | **4,37%** | **426,1 MB** | **730,5 MB** | **3,45%** | **214,4 MB** |
| **DRGBmod** | 0 | *não medido* | *não medido* | *não medido* | *não medido* | *não medido* |
| **TOTAL combinado hoje** | **9** | **6,69%** | **942,1 MB** | **1.481,5 MB** | **3,45%** | **220,1 MB** |

### Detalhamento da última amostra — SignalRGB
| Processo | CPU (%) | Working Set (MB) | Privada (MB) | GPU (%) | VRAM (MB) |
|---|---:|---:|---:|---:|---:|
| `SignalRgb` | 1,80% | 469,6 MB | 681,4 MB | 0,00% | 5,7 MB |
| `SignalRgbLauncher` | 0,00% | 25,1 MB | 58,5 MB | 0,00% | 0,0 MB |
| `SignalRgbService` | 0,00% | 21,0 MB | 10,8 MB | 0,00% | 0,0 MB |

> **Nota sobre DRGBmod:** não estava aberto durante a medição e **não** foi iniciado propositalmente para respeitar a regra de segurança (um programa por aparelho — SignalRGB estava ativo controlando `2023:1408`). Poderá ser medido isoladamente na Fase 1, antes de iniciar o teste físico do RGB95.

## 3. Metas do RGB95 vs. Régua Atual

| Cenário (UI fechada) | Meta RAM | Meta CPU total | Meta GPU | Economia de RAM vs. atual | Economia de CPU vs. atual |
|---|---:|---:|---:|---:|---:|
| Cor fixa e tela estática | **< 30 MB** | **< 0,3%** | **~0%** | **> 96% (31× menos)** | **> 95% (22× menos)** |
| Efeito animado e tela a 30 fps | **< 80 MB** | **< 2,0%** | **~0%** | **> 91% (11× menos)** | **> 70% (3,3× menos)** |
| Ambiente de tela | **< 120 MB** | **< 3,0%** | **mínima** | **> 87% (7,8× menos)** | **> 55% (2,2× menos)** |

- **Interface aberta:** até **+100 MB** adicionais.
- **Binários somados (`release`):** até **20 MB**.
- **Regra de eficiência:** só redesenhar e reenviar para o hardware o que realmente mudou (`dirty-only`).

## 4. Histórico de Medições do RGB95
*(A preencher a partir da Fase 1 em build `release`, sempre com Basalt descarregado.)*
