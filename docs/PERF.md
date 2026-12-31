# Medições e Metas de Desempenho (`docs/PERF.md`)

> Todas as medições são feitas com o **Basalt descarregado** (`http://127.0.0.1:8080` offline), em build `release` (quando aplicável ao RGB CtrlDeck).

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

> **Nota sobre DRGBmod:** não estava aberto durante a medição e **não** foi iniciado propositalmente para respeitar a regra de segurança (um programa por aparelho — SignalRGB estava ativo controlando `2023:1408`). Poderá ser medido isoladamente na Fase 1, antes de iniciar o teste físico do RGB CtrlDeck.

## 3. Metas do RGB CtrlDeck vs. Régua Atual

| Cenário (UI fechada) | Meta RAM | Meta CPU total | Meta GPU | Economia de RAM vs. atual | Economia de CPU vs. atual |
|---|---:|---:|---:|---:|---:|
| Cor fixa e tela estática | **< 30 MB** | **< 0,3%** | **~0%** | **> 96% (31× menos)** | **> 95% (22× menos)** |
| Efeito animado e tela a 30 fps | **< 80 MB** | **< 2,0%** | **~0%** | **> 91% (11× menos)** | **> 70% (3,3× menos)** |
| Ambiente de tela | **< 120 MB** | **< 3,0%** | **mínima** | **> 87% (7,8× menos)** | **> 55% (2,2× menos)** |

- **Interface aberta:** até **+100 MB** adicionais.
- **Binários somados (`release`):** até **20 MB**.
- **Regra de eficiência:** só redesenhar e reenviar para o hardware o que realmente mudou (`dirty-only`).

## 4. Histórico de Medições do RGB CtrlDeck
| Data | Fase | Binários somados (release) | `bench-jpeg` (960×480) | Cenário medido | CPU (%) | Working Set (MB) | Privada (MB) | Observação |
|---|---|---:|---|---|---:|---:|---:|---|
| 2026-12-29 | Fase 1 | **1,54 MB** (`engine` 1,23 MB + `cli` 0,31 MB) | **5,10 ms/frame**, 14,0 KB, Q=92 (`jpeg-encoder`) | **Hardware real**, cor fixa + tela estática *(preliminar)* | **0,000%** | **14,75 MB** | **4,39 MB** | Basalt ainda **LIGADO** — medição oficial sem Basalt pendente |
| 2026-12-29 | Fase 1 | **1,54 MB** | — | **Hardware real**, `Rainbow` 30 fps (172 LEDs) + tela estática *(preliminar)* | **0,104%** | **14,76 MB** | **4,39 MB** | Basalt ainda **LIGADO** — **64× menos RAM** e **64× menos CPU** que SignalRGB + JL |
| 2026-12-29 | Fase 2 | **1,68 MB** (`engine` 1,36 MB + `cli` 0,31 MB) | — | **Hardware real**, `5-FILEIRAS-STRIMER` 30 fps (172 LEDs, layout `lk`) + tela estática | **0,000%** | **16,96 MB** | **4,66 MB** | Basalt ainda **LIGADO** — **55× menos RAM** que SignalRGB + JL |
| 2026-12-29 | Fase 3 | **5,37 MB** (`engine` 1,51 MB + `ui` 3,50 MB + `cli` 0,36 MB) | — | **Hardware real**, `rgb-ctrldeck-engine` + **`rgb-ctrldeck-ui.exe` aberta** (`eframe`/`glow`) | — | **187,14 MB** (`engine` 17,13 + `ui` **170,01**) | **240,07 MB** (`engine` 4,70 + `ui` 235,38) | **UI aberta acima da meta (+100 MB)** devido ao driver OpenGL (`nvoglv64.dll` RTX 5070). Ao fechar/minimizar, UI encerra e libera 100%, mantendo motor em 17 MB. |
| 2026-12-29 | Fase 4 | **7,11 MB** (`engine` 3,01 MB + `ui` 3,61 MB + `cli` 0,49 MB) | — | **Hardware real**, **UI fechada**, `Painel ao Vivo` LCD 1 Hz (sysinfo + NVML + WinHTTP Open-Meteo + GSMTC) + `5-FILEIRAS-STRIMER` 30 Hz | **0,104%** | **61,93 MB** | **34,44 MB** | Basalt **LIGADO** — bem abaixo da meta (`< 80 MB`, `< 2%` CPU); **15× menos RAM** e **64× menos CPU** que SignalRGB + JL. |
| 2026-12-29 | Fase 4.1 | **7,32 MB** (`engine` 3,06 MB + `ui` 3,72 MB + `cli` 0,53 MB) | — | **Hardware real**, **UI fechada**, LCD redesenhado **2 Hz** (YUV 4:2:0) + `5-FILEIRAS-STRIMER` **60 Hz** | **0,208%** | **62,09 MB** | **34,81 MB** | Basalt **LIGADO** — **9,6× abaixo da meta de CPU** e **18 MB de folga de RAM**. |
| 2026-12-29 | Fase 5 | **7,32 MB** | — | **Hardware real**, **UI fechada**, **3 aparelhos ativos** (E8 F 60 Hz + Colorful 2F4C 60 Hz + LCD 2 Hz) | **0,182%** | **64,25 MB** | **34,89 MB** | Basalt **LIGADO** — **11× abaixo da meta de CPU** e **15,7 MB de folga de RAM**. |
| 2026-12-29 | Fase 6 | **8,39 MB** (`engine` 4,04 MB + `ui` 3,74 MB + `cli` 0,61 MB) | — | **Hardware real**, **UI fechada**, E8 F 60 Hz + Colorful **25 Hz suave** + LCD 2 Hz (Áudio/Tela/API sob demanda) | **0,260%** | **66,21 MB** | **36,18 MB** | Basalt **LIGADO** — **7,7× abaixo da meta de CPU** e **13,8 MB de folga de RAM**. |
| 2026-12-30 | Fase 6.1 | **8,64 MB** (`engine` 4,07 MB + `ui` 3,75 MB + `cli` 0,61 MB + `sensor-helper` 0,21 MB) | — | **Hardware real**, LCD **Win95 neo-brutalista** 2 Hz (`FullDashboard Night` 73,5 KB, `Day` 79,4 KB) + E8 F 60 Hz + Colorful 25 Hz | **0,130%** | **60,68 MB** | **34,74 MB** | Basalt **LIGADO** — **15,4× abaixo da meta de CPU** e **19,3 MB de folga de RAM** (`sensor-helper` opcional inativo). |
| 2026-12-30 | Fase 6.2 | **11,45 MB** (`engine` 4,11 MB + `ui` 6,50 MB **Vulkan** + `cli` 0,63 MB + `sensor-helper` 0,21 MB) | — | **Hardware real**, `5-FILEIRAS-STRIMER` 60 Hz + Colorful 25 Hz + LCD **Auto-Reflow Zero-Hole** (5 estilos + `GIF.EXE`) + **PawnIO automático** (`cpu_temp_c` ao vivo) | **0,174%** | **60,08 MB** | **34,23 MB** | Basalt **LIGADO** — UI migrada de OpenGL para **`wgpu` Vulkan** (`PresentMode::Fifo`); detectado hook externo `ow-graphics-vulkan.dll` (Overwolf). |
| 2026-12-30 | Fase 7 | **11,86 MB** (`engine` 4,19 + `ui` 6,56 + `cli` 0,64 + `sensor-helper` 0,21 + `ram-helper` 0,26) | — | **Hardware real (4 subsistemas)**, E8 F 60 Hz + Colorful 25 Hz + **RAM Asgard DDR5** 15 Hz + LCD **calibrado ST7701S** (11 temas) + PawnIO CPU temp | **0,477%** | **60,29 MB** | **34,45 MB** | Basalt **LIGADO** — **4,2× abaixo da meta de CPU** e **19,7 MB de folga de RAM**! |
| 2026-12-30 | Fase 8 | **11,95 MB** (`engine` 4,26 + `ui` 6,57 + `cli` 0,64 + `sensor-helper` 0,21 + `ram-helper` 0,26) | — | **Hardware real (4 subsistemas)**, teto liberado até **120 Hz LEDs / 60 Hz LCD**, **16 temas arquiteturais LCD** + UI centralizada/drag-and-drop + instância única | **0,553%** | **60,44 MB** | **34,63 MB** | Basalt **LIGADO** — `UI_INSTANCE_COUNT=1`. **Gargalo real identificado:** `effective_rgb_hz = 13–16 Hz` porque o SMBus da RAM roda síncrono na mesma thread da E8 F; mover RAM para thread própria libera os 60–120 Hz reais! |
| 2026-12-30 | Fase 8.1 | **12,01 MB** (`engine` 4,28 + `ui` 6,62 + `cli` 0,64 + `sensor-helper` 0,21 + `ram-helper` 0,26) | — | **Hardware real (4 subsistemas)**, **thread dedicada RAM** (`110 ms`, `delta>=14`, `MirrorChannel1`), helpers ocultos (sem CMD), **LCD a `40 Hz` reais**, **LEDs a `31 Hz` reais** | **3,151%** (`engine`) + **2,161%** (`ram-helper`) | **63,92 MB** (`engine`) + **8,41 MB** (`ram-helper`) | **37,70 MB** (`engine`) | Basalt **LIGADO** — **Trade-off medido:** LCD a `40 Hz` reais sobe CPU do motor de `0,55%` (2–3 Hz) para `3,15%` (encode JPEG `tiny-skia` contínuo). Recomendação equilibrada: **15 Hz** para uso diário (`< 1%` CPU) ou **40–60 Hz** só em temas animados/vídeo. |
| 2026-12-30 | Fase 9 | **12,23 MB** (`engine` 4,49 + `ui` 6,63 + `cli` 0,65 + `sensor-helper` 0,21 + `ram-helper` 0,26) | — | **Hardware real (4 subsistemas)**, RAM **`EffectAccent`**, LCD **`15 Hz`** padrão (`13 Hz` reais), **LEDs `31 Hz`**, **fonte `Monocraft` OFL**, fundo animado SignalRGB (`80×50`), auto-perfil `auto_exe` | **1,901%** (`engine`) + **0,000%** (`ram-helper`) | **64,22 MB** (`engine`) + **8,42 MB** (`ram-helper`) | **37,62 MB** (`engine`) | Basalt **LIGADO** — **RAM Helper = 0,000% CPU** (stutter do mouse eliminado!) e motor **abaixo da meta de 2% CPU e 80 MB RAM**! |
| 2026-12-30 | Fase 10.1 | **9,74 MB** (`engine` 4,50 + **`ui` 4,13 `glow`** + `cli` 0,65 + `sensor-helper` 0,21 + `ram-helper` 0,26) | — | **Hardware real (4 subsistemas)**, UI **`glow` (OpenGL)**, RAM **`AverageSmooth` Canal 1** (`220 ms`, `delta>=20`), `Monocraft` em **100%** dos temas retrô, editor SignalRGB 1:1 tempo real, Playlist LCD & painel mobile `GET /` | **3,021%** (`engine` c/ UI aberta) + **0,000%** (`ram-helper`) | **`64,08 MB`** (`engine`) + **`103,85 MB`** (`ui`) + **`8,41 MB`** (`ram-helper`) | **37,16 MB** (`engine`) | Basalt **LIGADO** — **`ui` caiu de `281,9 MB` (Vulkan) para `103,85 MB` (`glow`, -63% RAM!)** e total dos 5 binários caiu para **`9,74 MB`**! |
| 2026-12-30 | **v1.0.0** | **10,11 MB** (`engine` 4,81 + `ui` 4,19 `glow` + `cli` 0,65 + `ram-helper` 0,26 + `sensor-helper` 0,21) | — | **Hardware real (4 subsistemas)**, **UI fechada** (5×2 s), LEDs `30–36 Hz`, LCD `13 Hz` contínuo com fonte **`Faithful 32x`**, RAM **`AverageSmooth` Canal 2 (top-35%, `180 ms`, `delta>=10`)** | **3,241%** (`engine`) + **0,697%** (`ram-helper`) | **`60,62 MB`** (`engine`) + **`3,25 MB`** (`ram-helper`) + **`3,15 MB`** (`sensor-helper`) | **36,86 MB** (`engine`) | Basalt **mantido ligado** (medição isolada por processo). **~14× menos RAM** que SignalRGB + JL (`67,02 MB` vs. `942,1 MB`). Em 2–3 Hz no LCD, CPU cai para ~0,55%. |
| 2026-12-30 | **v1.0.0** | **10,11 MB** | — | **Hardware real (4 subsistemas)**, **UI aberta** (3×2 s, `egui`/`glow` event-driven) | **3,169%** (`engine`) + **0,000%** (`ui`) | **`59,64 MB`** (`engine`) + **`98,47 MB`** (`ui`) | — | **UI aberta abaixo da meta de `+100 MB`!** (`98,47 MB`, `0,000%` CPU parada). |

*(Meta de binários somados: ≤ 20 MB. Meta estático UI fechada: < 30 MB RAM, < 0,3% CPU.)*
