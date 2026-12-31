# Matriz de Funcionalidades (`docs/FUNCIONALIDADES.md`)

Levantamento comparativo baseado nos 3 apps atuais (**SignalRGB**, **DRGBmod**, **Jungle Leopard Display**) e nos concorrentes abertos (**OpenRGB**, **Artemis RGB**), com viabilidade, custo de desempenho estimado e fase planejada no RGB CtrlDeck.

## 1. Importação e Compatibilidade
| Recurso | Origem | Viabilidade | Custo (CPU/RAM/GPU) | Fase |
|---|---|---|---|---|
| Importar dispositivos, canais, LEDs, brilho e layout do SignalRGB (somente leitura) | SignalRGB | Alta | Nulo (executa sob demanda) | Fase 0/2 |
| Tentativa opcional `GET localhost:16038/api/v1/lighting` | SignalRGB Pro | Baixa/Fallback (retornou `403` hoje) | Nulo | Fase 2 |
| Recriação nativa em Rust do efeito ativo (`5-FILEIRAS-STRIMER`) com parâmetros | SignalRGB | Alta | Baixo (< 0,5% CPU) | Fase 2 |
| Migrar temas estáticos / assets locais do usuário (sem copiar do app) | Jungle Leopard | Alta | Baixo | Fase 4 |

## 2. Iluminação e Efeitos
| Recurso | Origem | Viabilidade | Custo (CPU/RAM/GPU) | Fase |
|---|---|---|---|---|
| Cor fixa, respiração, ciclo, arco-íris, onda, cometa, cintilar | Todos | Alta | Muito baixo (< 0,3% CPU) | Fase 1 |
| Gradiente customizado por canal/LED | SignalRGB, OpenRGB, Artemis | Alta | Muito baixo | Fase 2 |
| Cor por temperatura ou carga (GPU via NVML; CPU via PawnIO opcional) | SignalRGB, Artemis | Alta (CPU opcional) | Baixo | Fase 2/4 |
| Visualizador de áudio (WASAPI loopback + `rustfft`) | SignalRGB, Artemis, LedFx | Alta | Baixo–Médio (~0,5–1% CPU) | Fase 3 |
| Ambiente de tela (escolha de monitor, desfoque, suavização) | SignalRGB, Artemis | Alta | Médio (< 3% CPU, GPU mín.) | Fase 3 |
| Editor visual de layout 2D (modelos de ventoinhas e fitas) | SignalRGB, Artemis | Alta | Nulo em runtime (UI) | Fase 3 |
| Correção de cor, brilho, direção e contagem de LEDs por canal | OpenRGB, SignalRGB, DRGBmod | Alta | Nulo | Fase 1/2 |
| Perfis, troca automática por programa aberto, horários, modo noturno | SignalRGB, Artemis | Alta | Muito baixo | Fase 3 |
| Apagar LEDs ao bloquear sessão ou suspender o Windows | SignalRGB, OpenRGB | Alta | Nulo | Fase 1 |
| Integrações de jogos (ex.: GSI CS2 / DOTA2) | Artemis, SignalRGB | Média | Baixo (local HTTP) | Fase 6 |
| Plugin SDK / efeitos por timeline em camadas | Artemis | Média | Médio | Fase 6 |

## 3. Tela do Water Cooler (`33C3:7788`, 960×480)
| Recurso | Origem | Viabilidade | Custo (CPU/RAM/GPU) | Fase |
|---|---|---|---|---|
| Envio de imagem estática JPEG + keepalive `0x11` | Jungle Leopard | Alta | Quase nulo (~0% após envio) | Fase 1 |
| Controle de brilho, rotação e timeout | Jungle Leopard | Alta | Nulo | Fase 1 |
| GIF e vídeo pré-processado (ffmpeg 1× → MJPEG local, toca sem ffmpeg) | Jungle Leopard | Alta | Baixo–Médio (< 2% CPU) | Fase 4 |
| Playlist de mídias e temas dia/noite | Jungle Leopard | Alta | Baixo | Fase 4 |
| Editor de camadas (texto, relógio, medidores, gráficos, barras) | Jungle Leopard, EOne-Screen | Alta | Baixo (`tiny-skia` dirty-only) | Fase 4 |
| Telemetria na tela (CPU, GPU, RAM, disco, rede) | Jungle Leopard | Alta | Baixo | Fase 4 |
| Clima (Open-Meteo HTTP leve, cache) | Jungle Leopard | Alta | Muito baixo | Fase 4 |
| Música tocando com capa (Windows Media Session / GSMTC) | Jungle Leopard, EOne-Screen | Alta | Baixo | Fase 4 |

## 4. Controladora DeepRGB E8 F (`2023:1408`)
| Recurso | Origem | Viabilidade | Custo (CPU/RAM/GPU) | Fase |
|---|---|---|---|---|
| Controle direto dos 8 canais ARGB (RGB888 `0xBB` e comprimido `0xAA`) | DRGBmod, SignalRGB, OpenRGB | Alta | Muito baixo | Fase 1 |
| Leitura de versão de firmware (`0x02`) | DRGBmod, SignalRGB | Alta | Nulo | Fase 1 |
| Efeito de inicialização gravado na controladora | DRGBmod | Média (somente com OK explícito) | Nulo | Fase 6 |
| Curvas de ventoinha (`FanSupport: True`) com fail-safe | DRGBmod | Média | Baixo | Fase 6 |
| Atualização de firmware | DRGBmod | **Fora de escopo** (usar app oficial) | — | Nunca |

## 5. Outros Dispositivos (Descobertos nesta Máquina)
| Recurso | Origem | Viabilidade | Custo | Fase |
|---|---|---|---|---|
| Teclado ROYUAN / Epomaker TH80 Pro (`3151:5029`, 2.4G/USB) | OpenRGB | Alta (porte GPL) | Muito baixo | Fase 5 |
| Placa-mãe Colorful CVN B650M (`2F4C:1000`, onboard ARGB) | OpenRGB community (`colorful-2f4c-openrgb`) | Média–Alta | Muito baixo | Fase 5 |
| RAM DDR5 Asgard Valkyrie RGB (SMBus via PawnIO opcional) | OpenRGB | Média (exige admin + PawnIO + OK) | Muito baixo | Fase 5 |
| GPU RTX 5070 (`10DE:2F04`, `10DE:205D`) — RGB via NvAPI I2C | OpenRGB | Baixa–Média (verificar se PCB possui LEDs) | Muito baixo | Fase 5 |
| Receptor mouse wireless (`1D57:FA65`) | Comunidade | Baixa (verificar se há LED controlável) | — | Fase 5 |

## 6. Sistema e Extras
| Recurso | Origem | Viabilidade | Custo | Fase |
|---|---|---|---|---|
| Motor sem janela + bandeja do sistema (perfis, brilho, apagar, abrir UI, sair) | OpenRGB, SignalRGB | Alta | Mínimo | Fase 1 |
| UI separada em `egui` (neo-brutalismo Win95) via named pipe | RGB CtrlDeck | Alta | +≤100 MB apenas aberta | Fase 3 |
| CLI de controle e diagnóstico | OpenRGB | Alta | Nulo | Fase 1/2 |
| Iniciar com o Windows (somente com OK explícito) | Todos | Alta | Nulo | Fase 3 |
| Reconexão automática após suspensão/desconexão USB | Todos | Alta | Nulo | Fase 1 |
| Atalhos globais, backup da config, logs rotativos | RGB CtrlDeck, Artemis | Alta | Nulo | Fase 3 |
| Macros | SignalRGB, Artemis | Média | Baixo | Fase 6 |
| API local (só `localhost`, com token) + controle pelo celular | OpenRGB SDK, SignalRGB | Média | Baixo | Fase 6 |
