<p align="center">
  <img src="assets/brand/logo.svg" alt="RGB CtrlDeck" width="96" height="96" />
</p>

<h1 align="center">RGB CtrlDeck</h1>

<p align="center">
  Controlador unificado ultraleve em Rust para Windows 11 — substitui SignalRGB, DRGBmod e Jungle Leopard Display em um único app nativo sem WebView.
</p>

---

## Por que existe?

Softwares RGB/LCD tradicionais somam facilmente ~1 GB de RAM e 6–7% de CPU em segundo plano por embarcarem Electron/Chromium. O **RGB CtrlDeck v1.0.0** entrega iluminação ARGB, RAM DDR5, tela LCD 960×480 e telemetria com **~10 MB** de binários somados e interface nativa em `egui`/`glow` que encerra totalmente ao minimizar ou fechar (o motor segue na bandeja do sistema).

### Comparativo Real de Desempenho (Ryzen 5 7500F • RTX 5070 • 32 GB DDR5)

| Solução | Processos | CPU média | Working Set | Binários (release) |
|---|---:|---:|---:|---:|
| SignalRGB (v2.5.86) + Jungle Leopard Display | 9 | **6,69%** | **942,1 MB** | > 500 MB |
| **RGB CtrlDeck v1.0.0** *(UI fechada, 4 subsistemas)* | 1 (+2 helpers ~6,4 MB) | **3,24%** *(LCD 13 Hz contínuo; ~0,55% em 2–3 Hz)* | **60,62 MB** *(67,02 MB c/ helpers)* | **10,11 MB** |
| **RGB CtrlDeck v1.0.0** *(UI aberta em `egui`/`glow`)* | +1 (`rgb-ctrldeck-ui.exe`) | **0,00%** *(parada)* | **+98,47 MB** | *(incluído acima)* |

Consulte o histórico completo e metodologia em [`docs/PERF.md`](docs/PERF.md).

---

## Hardware Suportado

| Dispositivo | Interface / ID | Driver | Recursos |
|---|---|---|---|
| **DeepRGB E8 F** | USB HID `2023:1408` (`if 0 / 0xFF00`) | `deeprgb_e8` | 8 canais ARGB (RGB888 `0xBB` e comprimido `0xAA`), firmware read-only |
| **Colorful CVN B650M Onboard ARGB** | USB HID `2F4C:1000` (`if 2 / 0xFF01`) | `colorful_mb` | Controle direto ARGB (ignora `if 1 / 0xFF00`), sync suave |
| **RAM Asgard / ENE DDR5** | AMD PIIX4 SMBus `0x71`/`0x73` (via PawnIO opcional) | `ene_dram` | 8 LEDs/pente em modo volátil (`0x8100`, `R,B,G`), thread dedicada |
| **Jungle Leopard Pro Flow 240 LCD** | Serial USB `33C3:7788` (2 Mbps, `TXW818`, `960×480`) | `jungle_leopard_lcd` | YUV 4:2:0 JPEG (`<= 80 KB`), keepalive `0x11`, calibração ST7701S |

Todos os drivers possuem modo simulado (`--mock`) para testes sem hardware físico.

---

## Principais Funcionalidades

- **Iluminação & Efeitos**: fixo, respiração, ciclo, arco-íris, onda, cometa, cintilar, gradiente, temperatura/carga e **`5-FILEIRAS-STRIMER`** nativo em Rust; controles 1:1 em tempo real por canal, editor visual de layout 2D com arrastar-e-soltar e fundo animado estilo SignalRGB (`80×50`, zero CPU com UI fechada).
- **Importação SignalRGB (somente leitura)**: traz dispositivos, canais, LEDs, brilho, layout e efeito ativo com parâmetros (tenta também `GET http://localhost:16038/api/v1/lighting` como fallback opcional).
- **Áudio & Ambiente de Tela**: visualizador de áudio (WASAPI loopback + `rustfft`) e ambiente de tela (GDI `32×18` + suavização EMA) carregados apenas sob demanda.
- **Tela LCD 960×480 (`TXW818`)**:
  - **16 temas arquiteturais** (incluindo Win95 Bege, Win95 Clássico, Win95 Soft Dark, Classic Mac 84, Válvulas Nixie, Matrix Digital, CyberDeck, Café Lo-Fi, Cockpit F1, OLED Puro, Synthwave 84, Nordic Frost, Tático Militar e Papel Editorial) com **mini-previews** e reordenação drag-and-drop.
  - **Auto-Reflow Zero-Hole** (ao desativar um módulo, os demais preenchem o espaço).
  - Telemetria (CPU, GPU via NVML, RAM, disco, rede), clima (Open-Meteo), mídia tocando com capa (Windows GSMTC), GIF, vídeo pré-processado em MJPEG sem ffmpeg e **Playlist**.
  - **Calibração de cor ST7701S** (LUT 256 entradas: corte de preto, gamma, ganho RGB e saturação Rec.709).
- **Interface Nativa Neo-Brutalista Win95/98**:
  - Construída em `egui` / `glow` (sem WebView), sidebar retrátil, instância única com foco automático, ícones vetoriais e 3 temas (**Retro Bege** padrão, **Escuro Padrão** e **OLED Puro**).
  - Perfis com troca automática por executável em foco (`auto_exe`), modo noturno, desligar ao bloquear/suspender, atalhos globais (`Ctrl+Alt+L`/`N`) e inicialização opt-in com o Windows.
- **API Local & Painel Mobile**: HTTP estritamente em `127.0.0.1` com token Bearer obrigatório, endpoint `POST /gsi` para jogos e painel web mobile inline em `GET /` (zero CDN).
- **CLI Completa (`rgb-ctrldeck-cli`)**: `status`, `color`, `channel`, `effect`, `brightness`, `fps`, `on`, `off`, `lcd-test`, `lcd-dashboard`, `lcd-rotate`, `lcd-gif`, `lcd-mjpeg`, `lcd-image`, `lcd-brightness`, `import-signalrgb`, `scan-devices`, `bench-jpeg`, `shutdown`.

---

## Arquitetura (Cargo Workspace)

9 crates isoladas, sem runtime assíncrono pesado:

- `rgb-ctrldeck-core` — cor, efeitos, layout 2D, cenas LCD, config e protocolo IPC.
- `rgb-ctrldeck-devices` — drivers HID/Serial/SMBus, compositor LCD (`tiny-skia` + `ab_glyph`) e scanner.
- `rgb-ctrldeck-sensors` — GPU (NVML), sistema (`sysinfo`), áudio (WASAPI + `rustfft`), ambiente (GDI), clima (WinHTTP) e mídia (GSMTC).
- `rgb-ctrldeck-sensor-helper` — ajudante mínimo elevado **somente leitura** para temperatura da CPU AMD Zen via PawnIO (opcional, sem .NET).
- `rgb-ctrldeck-ram-helper` — ajudante mínimo isolado para escrita volátil ENE DDR5 via PawnIO (opcional, sem janela de console).
- `rgb-ctrldeck-import` — importador somente leitura do SignalRGB.
- `rgb-ctrldeck-engine` — processo leve em segundo plano com ícone na bandeja, servidor named pipe restrito ao usuário atual, API local e threads dedicadas (RGB, RAM, LCD, watchers).
- `rgb-ctrldeck-ui` — executável `egui`/`glow` separado que encerra ao fechar.
- `rgb-ctrldeck-cli` — cliente de linha de comando.

---

## Build & Instalação

### Requisitos de build
- Windows 11 (x64)
- Rust stable (MSVC, edition 2024) + VS Build Tools 2022

### Compilar em release
```powershell
cargo build --release --workspace
```

### Testes e qualidade
```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Instalação portátil (pacote de release)
Extraia o arquivo `RGB-CtrlDeck-v1.0.0-win64.zip` e execute:
```powershell
.\install.ps1
```
O script instala em `%LOCALAPPDATA%\RGB CtrlDeck\` e cria atalhos no Menu Iniciar (use `-AutoStart` apenas se desejar iniciar automaticamente com o Windows). Para remover:
```powershell
.\uninstall.ps1              # preserva suas configurações em %LOCALAPPDATA%\RGB CtrlDeck
.\uninstall.ps1 -PurgeConfig # remove também as configurações
```

### Uso rápido via CLI
```powershell
.\rgb-ctrldeck-cli.exe status
.\rgb-ctrldeck-cli.exe effect rainbow 50
.\rgb-ctrldeck-cli.exe brightness 80
.\rgb-ctrldeck-cli.exe lcd-dashboard
.\rgb-ctrldeck-cli.exe scan-devices
```

> **PawnIO (opcional):** temperatura da CPU e RGB da RAM DDR5 usam o driver assinado [PawnIO](https://pawnio.eu/). Alguns anti-cheats bloqueiam drivers de acesso a sensores — o restante do app funciona normalmente sem ele.

---

## Segurança de Hardware

- **Zero gravação de firmware ou bootloader** (para atualizações da E8 F, use o app DRGBmod oficial).
- **SMBus protegido:** endereços **`0x50..=0x57` (SPD da RAM) são estritamente bloqueados** no código e verificados por testes unitários.
- **ENE DDR5 exclusivamente volátil:** escreve apenas `0x80A0 = 0x01`, **nunca `0xAA`** (flash/EEPROM).
- **Sem fuzzing nem comandos inventados:** apenas sequências documentadas em projetos abertos ou observadas nos apps originais.
- **Plano B preservado:** não desinstale os apps originais; feche-os antes de rodar o RGB CtrlDeck para evitar conflito de acesso exclusivo (USB/COM/SMBus).
- **Sem controle de bomba/ventoinhas** na v1.0.0 (planejado apenas como recurso opcional futuro com fail-safe).

---

## Licença e Créditos

Distribuído sob **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`) — veja [`LICENSE`](LICENSE).

- **[OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)** (`GPL-2.0-or-later`) — referência e base de protocolos HID/SMBus (incluindo ENE DRAM e Colorful `2F4C:1000`).
- **[EOne-Screen](https://github.com/knec14-sketch/EOne-Screen)** (`CC BY-NC-SA 4.0`) — referência de protocolo para telas `TXW818`. Código reescrito do zero.
- **[jungle-leopard-display](https://github.com/KruxSYS/jungle-leopard-display)** — referência de protocolo para o LCD Jungle Leopard (documentação própria em [`docs/protocolos/jungle-leopard-lcd.md`](docs/protocolos/jungle-leopard-lcd.md)). Código reescrito do zero.
- **Fontes embutidas (todas SIL Open Font License 1.1)** — veja [`crates/ui/assets/fonts/NOTICE.txt`](crates/ui/assets/fonts/NOTICE.txt):
  - **Pixelify Sans** (`OFL-PixelifySans.txt`)
  - **IBM Plex Sans** (`OFL-IBMPlexSans.txt`)
  - **Share Tech Mono** (`OFL-ShareTechMono.txt`)
  - **Faithful 32x Font** — [Faithful Resource Pack](https://github.com/Faithful-Resource-Pack/Branding) / [faithfulpack.net](https://faithfulpack.net) (`OFL-Faithful32x.txt`)

Nenhuma arte, DLL, binário ou fonte proprietária dos apps originais, da Microsoft ou da Mojang é incluída neste repositório.
