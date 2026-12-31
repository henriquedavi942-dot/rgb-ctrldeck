# RGB CtrlDeck — Roadmap do Hub Universal (`v1.2+`)

> Referência técnica lida automaticamente pelo Gauntlet Loop (`qwen4` 100% local).
> Objetivo: evoluir o **RGB CtrlDeck** de um controlador dedicado ao hardware atual
> para um **hub de customização leve, prático, simples e universal** — do básico ao
> avançado — **sem quebrar nem alterar** nenhum driver já validado fisicamente.

## 1. Arquitetura Atual (Workspace Rust, edition 2024, `GPL-3.0-or-later`)

| Crate | Papel | Dependências principais |
|---|---|---|
| `rgb-ctrldeck-core` | Lógica pura: cor (`Rgb`), config (`EngineConfig`), efeitos (`EffectKind`), layout 2D (`CanvasLayout` `320×200`), cenas LCD (`LcdSceneConfig`), Strimer, IPC. | `serde`, `serde_json` |
| `rgb-ctrldeck-devices` | Drivers de hardware e protocolos (todos com modo simulado obrigatório). | `rgb-ctrldeck-core`, `rgb-ctrldeck-sensors`, `hidapi`, `serialport`, `jpeg-encoder`, `image`, `tiny-skia`, `ab_glyph`, `serde`, `serde_json` |
| `rgb-ctrldeck-sensors` | Telemetria CPU/GPU/RAM/rede, mídia Windows, clima, áudio FFT, ambiente de tela. | `sysinfo`, `nvml-wrapper`, `rustfft`, `windows` |
| `rgb-ctrldeck-import` | Importação somente leitura do SignalRGB (registro/arquivos/API local opcional). | `serde`, `serde_json` |
| `rgb-ctrldeck-engine` | Daemon sem janela com bandeja, loop de render, named pipe IPC e API local opcional. | `rgb-ctrldeck-core`, `rgb-ctrldeck-devices`, `rgb-ctrldeck-sensors` |
| `rgb-ctrldeck-ui` | Interface nativa `egui` separada (fecha sem encerrar o motor). | `rgb-ctrldeck-core`, `egui` |
| `rgb-ctrldeck-cli` | Utilitário de linha de comando para controle rápido e automações. | `rgb-ctrldeck-core` |
| `ram-helper` / `sensor-helper` | Auxiliares isolados e elevados (protegidos, fora do loop local). | — |

### Arquivos protegidos (PROIBIDO alterar no loop local)
- `crates/devices/src/ene_dram.rs`
- `crates/devices/src/deeprgb_e8.rs`
- `crates/devices/src/jungle_leopard_lcd.rs`
- `crates/devices/src/colorful_mb.rs`
- `crates/ram-helper/`
- `crates/sensor-helper/`
- `Cargo.toml`, `Cargo.lock`

## 2. Referências Externas Pesquisadas (somente especificação aberta)

Nenhum código proprietário deve ser copiado. Implementações são escritas do zero em
Rust com licença `GPL-3.0-or-later`.

### 2.1 WLED UDP Realtime & DDP
- **WLED UDP Realtime** — porta UDP padrão **`21324`**:
  - Byte `0`: protocolo:
    - `1` = **WARLS** (atualização esparsa: pares `[idx u8, r, g, b]`, máx. **255** LEDs por pacote)
    - `2` = **DRGB** (`[r, g, b]` sequencial a partir do índice 0, máx. **490** LEDs)
    - `3` = **DRGBW** (`[r, g, b, w]` sequencial, máx. **367** LEDs)
    - `4` = **DNRGB** (offset inicial `u16` **big-endian** nos bytes `2..4` + `[r, g, b]`, máx. **489** LEDs por pacote)
  - Byte `1`: timeout em segundos para voltar ao modo normal (`255` = manter indefinidamente).
- **DDP (Distributed Display Protocol)** — porta UDP padrão **`4048`**:
  - Cabeçalho de **10 bytes**:
    - `flags1` (byte `0`: versão `0x40` | flag `PUSH` `0x01` no último pacote)
    - `seq` (byte `1`: contador sequencial `1..=15` ou `0` desabilitado)
    - `data_type` (byte `2`: `0x01` para RGB 8-bit)
    - `dest_id` (byte `3`: `1` = saída padrão)
    - `offset` (bytes `4..8`: `u32` **big-endian**, offset em bytes)
    - `length` (bytes `8..10`: `u16` **big-endian**, tamanho do payload RGB em bytes)
  - Payload: bytes RGB crus imediatamente após o cabeçalho.

### 2.2 OpenRGB SDK (Network Protocol)
- Porta TCP padrão **`6742`**.
- Cabeçalho `NetPacketHeader` de **16 bytes** (**little-endian**):
  - Bytes `0..4`: magic ASCII `"ORGB"` (`[0x4F, 0x52, 0x47, 0x42]`)
  - Bytes `4..8`: `pkt_dev_idx` (`u32` LE)
  - Bytes `8..12`: `pkt_id` (`u32` LE)
  - Bytes `12..16`: `pkt_size` (`u32` LE, tamanho do payload após os 16 bytes)
- IDs de comando principais:
  - `0` = `RequestControllerCount`
  - `1` = `RequestControllerData`
  - `40` = `RequestProtocolVersion`
  - `50` = `SetClientName`
  - `1050` = `UpdateLeds`
  - `1051` = `UpdateZoneLeds`
  - `1052` = `UpdateSingleLed`
  - `1100` = `SetCustomMode`
  - `1101` = `UpdateMode`

### 2.3 Art-Net 4 (`ArtDmx`)
- Porta UDP padrão **`6454`**.
- Cabeçalho **`ArtDmx`** de **18 bytes**:
  - Bytes `0..8`: assinatura `"Art-Net\0"` (`b"Art-Net\0"`)
  - Bytes `8..10`: `OpCode` **`0x5000`** (**little-endian**: `[0x00, 0x50]`)
  - Bytes `10..12`: `ProtVer` **`14`** (**big-endian**: `[0x00, 0x0E]`)
  - Byte `12`: `Sequence` (`0` = desabilitado, ou `1..=255`)
  - Byte `13`: `Physical` (`0`)
  - Bytes `14..16`: `SubUni`/`Net` (universo 15-bit **little-endian**)
  - Bytes `16..18`: `Length` (`u16` **big-endian**, par entre `2` e `512`)
- Capacidade: até **510 bytes úteis = 170 LEDs RGB por universo** (fragmentar automaticamente em múltiplos universos quando houver mais de 170 LEDs).

### 2.4 Artemis RGB (Pilha de Camadas)
- Composição por **pilha de camadas** com modos de mistura explícitos (`Normal`, `Add`, `Multiply`, `Screen`, `Max`), opacidade `0.0..=1.0` e ativação condicional por telemetria (ex.: temperatura de CPU/GPU, carga ou ausência de entrada).

### 2.5 SignalRGB (Canvas 2D & Biblioteca de Componentes)
- Canvas unificado `320×200` com geometria `(x, y)` de cada LED e **biblioteca de componentes** reutilizáveis (ventoinhas, fitas, AIO, módulos de RAM, GPU, matrizes) com dimensões, coordenadas e ordem física de mapeamento.

## 3. Fases do Hub Universal (Básico → Avançado)

1. **Básico (Core):**
   - `hub-color-order`: ordenação de bytes (`RGB`/`GRB`/`BGR`/`BRG`/`RBG`/`GBR`) e correção gama (`gamma`).
   - `hub-device-trait`: trait/tipos unificados de dispositivo universal (`UniversalDevice`, `DeviceKind`, `DeviceCapabilities`, `DeviceZone`, `MockUniversalDevice`).
   - `hub-component-library`: catálogo de componentes 2D com coordenadas `(x, y)` e presets (ventoinha 12/16/24 LEDs, fita 30/60 LEDs, RAM DDR5, GPU bar, bloco AIO, matriz 8×8).
2. **Intermediário (Protocolos de Rede em Modo Simulado):**
   - `hub-wled-udp`: codec puro + envio via trait de transporte (`MockUdpTransport`) para WLED WARLS/DRGB/DRGBW/DNRGB e DDP.
   - `hub-openrgb-sdk`: codec do cabeçalho `"ORGB"` LE + construtores/parsers de pacotes básicos do OpenRGB SDK.
   - `hub-artnet-dmx`: codec `ArtDmx` multi-universo (170 LEDs RGB/universo) com validação estrita de limites.
3. **Avançado (Composição, Efeitos e Portabilidade):**
   - `hub-layer-stack`: compositor de camadas estilo Artemis (`Normal`, `Add`, `Multiply`, `Screen`, `Max`, opacidade, condição de telemetria).
   - `hub-extra-effects`: biblioteca pura de efeitos extras (`FirePalette`, `MeteorRain`, `Plasma2D`, `Starfield`, `ThermalAlert`).
   - `hub-profile-bundle`: pacote portátil `.rgbdeck.json` (`ProfileBundleV1`) com versão de schema, sanitização e round-trip `serde_json`.

## 4. Regras Invioláveis de Implementação no Loop Local

- **100% aditivo e retrocompatível:** não quebre assinaturas públicas usadas pelos drivers existentes nem pelo `engine`/`ui`/`cli`.
- **Zero `unsafe`**, zero `unwrap()` em caminhos de produção/IO e zero novas dependências em `Cargo.toml`.
- **Modo simulado obrigatório:** codecs e protocolos de rede usam traits abstratas/in-memory (`MockUdpTransport`, buffers `&[u8]`, `Vec<u8>`) — nunca abrem sockets reais em testes unitários.
- **Limites explícitos:** valide contagens de LEDs, índices, `NaN`/`Inf`, tamanhos de pacote e tamanho máximo de JSON antes de alocar ou indexar.
- **Código mínimo e claro (YAGNI):** tipos pequenos, bem documentados em PT-BR e cobertos por testes unitários determinísticos (sucesso + borda + erro).
- **Licença:** `GPL-3.0-or-later`. Sem caminhos privados, tokens, nomes de usuário ou código proprietário.
