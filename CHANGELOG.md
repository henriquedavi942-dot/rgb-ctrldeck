# Changelog — RGB CtrlDeck

Todas as mudanças relevantes do projeto são documentadas neste arquivo.

## [1.2.3] — 2026-12-31

Correção de causa raiz de travamento do mouse com RAM DDR5 sincronizada em ~15 Hz e remoção total das teclas de atalho globais.

### Correções
- **PawnIO `SleepMode_AlwaysSleep` (`crates/ram-helper/src/main.rs`):** ativa `ioctl_set_sleep_mode(2)` após `pawnio_load` no `SmbusPIIX4.bin`, eliminando o busy-spin de kernel (`KeStallExecutionProcessor`) e liberando a CPU/DPC do mouse.
- **RAM sincronizada e fluida (`crates/engine/src/worker.rs`):** `MIN_SEND_INTERVAL = 65 ms` (~15 Hz) e `COLOR_DELTA_THRESHOLD = 2` com blocos SMBus de 15 bytes (`AverageSmooth`).
- **Remoção de atalhos globais (`crates/engine/src/tray.rs`, `crates/ui/src/tabs_system.rs`):** removidos `RegisterHotKey`/`UnregisterHotKey`/`WM_HOTKEY` e os rótulos `Ctrl+Alt+L`/`Ctrl+Alt+N`.
- **Qualidade:** **`400/400` testes passando**, `cargo fmt`, `clippy -D warnings`, revisão local Basalt (`qwen4`) e aprovações de **`revisor-codigo`** e **`guardiao`**.

## [1.2.2] — 2026-12-31

Refinamento final de fluidez da RAM DDR5 (sem latência no mouse) e novo menu nativo da bandeja do Windows.

### Melhorias
- **SMBus Block Write 15B (`crates/devices/src/ene_dram.rs`, `crates/ram-helper/src/main.rs`, `crates/engine/src/worker.rs`):** blocos de até 15 bytes (`cmd = 0x03`, `I2C_SMBUS_BLOCK_DATA = 5`, 2 blocos `15 + 9` por pente) com fallback automático byte-a-byte, liberação de `SmbusMutex` entre pentes (`sleep(1 ms)`) e throttle de `85 ms` / `delta >= 3`. Resultado medido: **3,2× mais pacotes** (`10` → `32`/3 s) com **~2× menos CPU** (`0,234 s` → `0,125 s`/3 s) e mouse 100% liso.
- **Novo Menu da Bandeja (`crates/engine/src/tray.rs`, `crates/engine/src/worker.rs`):** cabeçalho `RGB CtrlDeck v1.2.2 • X/4 online`, `Abrir RGB CtrlDeck` em negrito (também no clique esquerdo único), toggle contextual `Apagar` / `Reacender Luzes` (`Ctrl+Alt+L`), `Modo Noturno` (`✓` + `Ctrl+Alt+N`), submenus dinâmicos `Perfis`, `Brilho LEDs (X%)` e `Tela LCD (X%)` com `MF_CHECKED`, `Reconectar Dispositivos` e `Sair do RGB CtrlDeck`.
- **Qualidade:** **`400/400` testes passando**, `cargo fmt`, `clippy --workspace --all-targets -- -D warnings` e aprovações de **`revisor-design`** e **`guardiao`**.

## [1.2.1] — 2026-12-31

Rename completo do nome provisório antigo para **`RGB CtrlDeck`** / **`rgb-ctrldeck`**.

### Mudanças
- **Crates, binários e módulos:** `rgb-ctrldeck-{core,devices,sensors,import,engine,ui,cli,ram-helper,sensor-helper}` e `rgb_ctrldeck_*`.
- **Named pipes e tarefas agendadas:** `\\.\pipe\rgb-ctrldeck-{ipc,ram,sensors}`, `RGBCtrlDeck-SensorHelper` e `RGBCtrlDeck-RamHelper`.
- **Pasta de dados:** `%LOCALAPPDATA%\RGBCtrlDeck` (com migração automática de `%LOCALAPPDATA%\RGB95` no boot, preservando o backup antigo).
- **Documentação, agentes e empacotamento:** atualizados `README.md`, `AGENTS.md`, `.agents/*`, `docs/*` e `packaging/*` *(preservando `docs/PROMPT.md` como registro histórico e limpezas de chave legada do Windows)*.
- **Repositório GitHub:** `https://github.com/henriquedavi942-dot/rgb-ctrldeck`.

## [1.2.0] — 2026-12-31

Base do **Hub Universal de Customização** + 86 melhorias do Gauntlet Loop (`qwen4` local + revisão completa na nuvem por **Código**, **Design** e **Guardião**). Zero alterações nos drivers físicos já validados.

### Novos Módulos do Hub Universal (`rgb-ctrldeck-core` e `rgb-ctrldeck-devices`, modo simulado)
- **Ordem de Cor & Gama (`crates/core/src/color.rs`):** `ColorOrder` (`Rgb`, `Grb`, `Bgr`, `Brg`, `Rbg`, `Gbr`), `Rgb::to_ordered_bytes` e `Rgb::apply_gamma` (`NaN`/`Inf`-safe).
- **Abstração de Dispositivos (`crates/core/src/device_hub.rs`):** trait `UniversalDevice`, `DeviceKind`, `DeviceZone`, `DeviceCapabilities`, `DeviceDescriptor` e `MockUniversalDevice`.
- **Biblioteca de Componentes 2D (`crates/core/src/component_library.rs`):** 9 presets reutilizáveis estilo SignalRGB (`Fan12`/`16`/`24`, `Strip30`/`60`, `RamDdr5`, `GpuBar`, `AioBlock`, `Matrix8x8`).
- **WLED UDP Realtime & DDP (`crates/devices/src/wled_udp.rs`):** codecs puros WARLS/DRGB/DRGBW/DNRGB (porta `21324`) e DDP (porta `4048`) com `MockUdpTransport` e validação de teto UDP.
- **OpenRGB SDK (`crates/devices/src/openrgb_protocol.rs`):** codec puro do cabeçalho `"ORGB"` (16 bytes LE, porta `6742`), `UpdateLeds`, `UpdateSingleLed` e `SetClientName`.
- **Art-Net 4 `ArtDmx` (`crates/devices/src/artnet_dmx.rs`):** codec multi-universo (`170` LEDs RGB/universo, porta `6454`, OpCode `0x5000` LE, ProtVer `14` BE).
- **Pilha de Camadas estilo Artemis (`crates/core/src/layer_stack.rs`):** `Normal`, `Add`, `Multiply`, `Screen`, `Max`, opacidade e condições por telemetria.
- **Biblioteca de Efeitos Extras (`crates/core/src/effects_library.rs`):** `FirePalette`, `MeteorRain`, `Plasma2D`, `Starfield` e `ThermalAlert`.
- **Pacote Portátil `.rgbdeck.json` (`crates/core/src/profile_bundle.rs`):** `ProfileBundleV1` com validação de schema (`v1`), limite `2 MiB`, `layout.validate()` e sanitização completa de `lcd_scene`.
- **Configuração de Rede (`crates/core/src/network_devices.rs`):** `WledTarget`, `OpenRgbTarget`, `ArtNetTarget` e validação estrita sem abrir sockets.

### Segurança, Robustez e Qualidade
- **API Local CSPRNG fail-closed (`crates/engine/src/local_api.rs`, `worker.rs`):** `generate_token()` agora usa **Windows CNG `BCryptGenRandom(BCRYPT_USE_SYSTEM_PREFERRED_RNG)`** (e `/dev/urandom` em sistemas não-Windows), falhando fechado (`Result<String, String>`) sem ativar a API em caso de erro. `sync_local_api` valida porta/token e evita reinício duplo no boot.
- **Preservação de canais vazios (`crates/core/src/config.rs`):** `EngineConfig::sanitize` mantém canais ARGB vazios (`led_count == 0`, ex.: `4/7/8` na E8 F), protegendo apenas `total_leds() == 0`.
- **Hardening de borda e UX:** sanitização de `NaN`/`Inf` em efeitos/Strimer/calibração LCD, validação de `layout.json` e `led_mapping`, proteção de índice de drag em `tabs_lcd.rs`, sliders Strimer sem multiplicação acumulativa em `tabs_lighting.rs`, sanitização de linhas de log (`logger.rs`), proteção de mídia/taxa de rede (`sensors/{media,system}.rs`) e validações estritas no CLI.
- **Ferramental:** `docs/UNIVERSAL_HUB_ROADMAP.md`, `scripts/gauntlet_autonomous.py` e `scripts/gauntlet_hub_loop.py` + `scripts/gauntlet_local.py` evoluído (`create_file`, `export_mod`, `count_unsafe_in_code`, acumulação de rascunhos).
- **Testes:** **`397/397`** testes passando (de `89` na `v1.1.0` para `397` na `v1.2.0`), `cargo fmt` e `clippy --workspace --all-targets -- -D warnings` limpos.

## [1.1.0] — 2026-12-30

Rodada de endurecimento, segurança, UX e cobertura de testes produzida pelas Baterias 1 e 2 do Gauntlet Loop (`qwen4` local + revisão obrigatória Código/Guardião nos trechos `unsafe` Win32).

### Melhorias e Correções
- **Mídia & Segurança LCD (`crates/devices/src/lcd_compositor.rs`):** proteção anti-GIF-bomb em `load_gif_frames` (`MAX_GIF_FILE_BYTES = 16 MB`, `MAX_GIF_DIM = 2048`, `MAX_GIF_ALLOC_BYTES = 64 MB`, checagem de metadata antes do `GifDecoder`, `image::Limits` via `set_limits` e rejeição explícita de dimensões) + testes com GIFs reais via `GifEncoder`.
- **Persistência Segura (`crates/core/src/config.rs`):** `EngineConfig::sanitize()` chamado em `load_or_default` (clamp de brilho, FPS, LEDs, LCD e canais) e gravação atômica em `save()` via `.json.tmp` + `fs::rename`.
- **UX da RAM DDR5 (`crates/ui/src/tabs_system.rs`):** color picker inline independente para `RAM Asgard DDR5` no modo `Solid` (não altera mais a cor da placa-mãe Colorful).
- **Segurança da API Local (`crates/engine/src/local_api.rs`):** comparação constant-time (`constant_time_eq` / `token_matches`) do token Bearer em `/gsi` e demais rotas, mais testes de header `authorization:` em minúsculas e ausente.
- **CLI (`crates/cli/src/main.rs`):** suporte a `--version`/`-V`/`version` (`RGB CtrlDeck v1.1.0`) e `--help`/`-h`/`help` com saída limpa (exit 0) e testes de `classify_meta_arg`.
- **Calibração LCD ST7701S (`crates/ui/src/tabs_lcd.rs`):** tooltips em PT-BR e aplicação por teclado (`lost_focus() && changed()`) nos 3 sliders (`Gamma`, `Corte Preto`, `Saturação`).
- **Clima Open-Meteo (`crates/sensors/src/weather.rs`):** `validate_coords`, validação de temperatura finita, `User-Agent: RGBCtrlDeck/1.0`, verificação obrigatória **`WinHttpQueryHeaders == 200`** e testes unitários.
- **Áudio WASAPI / FFT (`crates/sensors/src/audio.rs`):** sanitização `NaN`/`Inf` em `compute_spectrum_bands`, helper `mix_f32_frames_to_mono`, validação `is_ieee_float_format` (incluindo `WAVEFORMATEXTENSIBLE` antes de `CoTaskMemFree`) e testes unitários.
- **Ambiente de Tela GDI (`crates/sensors/src/screen.rs`):** `GdiFlush()` após `StretchBlt`, helper `bgra_to_rgb24`, proteção contra `smoothing` não-finito em `apply_ema` e testes unitários.
- **Ferramental:** adicionado `scripts/gauntlet_local.py` (Gauntlet Loop 100% local via Basalt, com trava de arquivos de hardware/`unsafe`, fila `--queue`, commits atômicos e log automático).
- **Testes:** **89/89** testes unitários e de integração passando (de 61 na `v1.0.0` para 89 na `v1.1.0`).

## [1.0.0] — 2026-12-30

Primeiro lançamento estável do **RGB CtrlDeck**, consolidando as Fases 0–11 em um único app nativo em Rust para Windows 11.

### Destaques
- **Marca e Identidade**: nome oficial **RGB CtrlDeck** e logo M1 embutida na UI, bandeja e executáveis (`assets/brand/`).
- **Motor ultraleve + UI separada**: workspace Cargo com 9 crates; 5 executáveis release totalizando **~10 MB**; UI em `egui`/`glow` (sem WebView) com **~100 MB** apenas aberta e encerramento completo ao fechar/minimizar.
- **DeepRGB E8 F (`2023:1408`)**: controle dos 8 canais ARGB (RGB888 e comprimido 4-bit), dirty-only, firmware read-only e até 120 Hz configurável.
- **Colorful CVN B650M (`2F4C:1000`)**: controle direto ARGB na interface `2 / 0xFF01` (ignora `if 1 / 0xFF00`) com sync suave.
- **RAM Asgard / ENE DDR5 (SMBus V2)**: helper isolado e oculto (`rgb-ctrldeck-ram-helper.exe`) via PawnIO opcional; bloqueio estrito `0x50..=0x57`, escrita exclusivamente volátil (`0x80A0 = 0x01`, nunca `0xAA`), thread dedicada (`180 ms`, `delta >= 10`, wakeup imediato saindo do preto) e `AverageSmooth` priorizando o Canal 2 (top-35%).
- **Jungle Leopard Pro Flow 240 LCD (`33C3:7788`, `TXW818`, `960×480`)**:
  - YUV 4:2:0 JPEG (`<= 80 KB`) via `jpeg-encoder` puro Rust + keepalive `0x11` e calibração de cor **ST7701S**.
  - **16 temas arquiteturais** com mini-previews, **Auto-Reflow Zero-Hole**, drag-and-drop de módulos, GIF, vídeo pré-processado em MJPEG sem ffmpeg e **Playlist**.
  - Fonte oficial **Faithful 32x** (`Regular` + `Semibold`, SIL OFL 1.1) nos 7 temas retrô e títulos da UI, somada a `Pixelify Sans`, `IBM Plex Sans` e `Share Tech Mono`.
  - Telemetria completa (CPU via PawnIO `rgb-ctrldeck-sensor-helper.exe` somente leitura, GPU via NVML, RAM, disco, rede), clima Open-Meteo e mídia Windows GSMTC com capa.
- **Iluminação, Importação & Sistema**:
  - Importação somente leitura do SignalRGB e efeito **`5-FILEIRAS-STRIMER`** nativo em Rust.
  - Customização 1:1 em tempo real na aba Iluminação, fundo animado estilo SignalRGB (`80×50`) e editor de layout 2D drag-and-drop.
  - Visualizador de áudio (WASAPI loopback + `rustfft`) e ambiente de tela (GDI + EMA) sob demanda.
  - 3 temas de UI (**Retro Bege** padrão, **Escuro Padrão** e **OLED Puro**), sidebar retrátil com ícones vetoriais e instância única com foco automático.
  - Perfis com `auto_exe`, modo noturno, apagar ao bloquear/suspender, atalhos globais, inicialização opt-in, CLI completa, API local (`127.0.0.1` + Bearer token), `POST /gsi` e painel web mobile inline (`GET /`).
- **Empacotamento Windows**: scripts `packaging/install.ps1`, `packaging/uninstall.ps1`, `packaging/build-release-zip.ps1` (com `.sha256`) e `packaging/rgb-ctrldeck.iss`.

### Segurança
- Zero gravação de firmware/bootloader.
- Sem controle de bomba/ventoinhas na v1.0.0.
- Todos os drivers possuem modo simulado (`--mock`).
- 61/61 testes unitários e de integração aprovados, `cargo clippy --workspace --all-targets -- -D warnings` limpo e auditoria de privacidade/licenças aprovada pelo Guardião.
