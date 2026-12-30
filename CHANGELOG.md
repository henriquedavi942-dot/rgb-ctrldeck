# Changelog — RGB CtrlDeck

Todas as mudanças relevantes do projeto são documentadas neste arquivo.

## [1.0.0] — 2026-12-30

Primeiro lançamento estável do **RGB CtrlDeck**, consolidando as Fases 0–11 em um único app nativo em Rust para Windows 11.

### Destaques
- **Marca e Identidade**: nome oficial **RGB CtrlDeck** e logo M1 embutida na UI, bandeja e executáveis (`assets/brand/`).
- **Motor ultraleve + UI separada**: workspace Cargo com 9 crates; 5 executáveis release totalizando **~10 MB**; UI em `egui`/`glow` (sem WebView) com **~100 MB** apenas aberta e encerramento completo ao fechar/minimizar.
- **DeepRGB E8 F (`2023:1408`)**: controle dos 8 canais ARGB (RGB888 e comprimido 4-bit), dirty-only, firmware read-only e até 120 Hz configurável.
- **Colorful CVN B650M (`2F4C:1000`)**: controle direto ARGB na interface `2 / 0xFF01` (ignora `if 1 / 0xFF00`) com sync suave.
- **RAM Asgard / ENE DDR5 (SMBus V2)**: helper isolado e oculto (`rgb95-ram-helper.exe`) via PawnIO opcional; bloqueio estrito `0x50..=0x57`, escrita exclusivamente volátil (`0x80A0 = 0x01`, nunca `0xAA`), thread dedicada (`180 ms`, `delta >= 10`, wakeup imediato saindo do preto) e `AverageSmooth` priorizando o Canal 2 (top-35%).
- **Jungle Leopard Pro Flow 240 LCD (`33C3:7788`, `TXW818`, `960×480`)**:
  - YUV 4:2:0 JPEG (`<= 80 KB`) via `jpeg-encoder` puro Rust + keepalive `0x11` e calibração de cor **ST7701S**.
  - **16 temas arquiteturais** com mini-previews, **Auto-Reflow Zero-Hole**, drag-and-drop de módulos, GIF, vídeo pré-processado em MJPEG sem ffmpeg e **Playlist**.
  - Fonte oficial **Faithful 32x** (`Regular` + `Semibold`, SIL OFL 1.1) nos 7 temas retrô e títulos da UI, somada a `Pixelify Sans`, `IBM Plex Sans` e `Share Tech Mono`.
  - Telemetria completa (CPU via PawnIO `rgb95-sensor-helper.exe` somente leitura, GPU via NVML, RAM, disco, rede), clima Open-Meteo e mídia Windows GSMTC com capa.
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
