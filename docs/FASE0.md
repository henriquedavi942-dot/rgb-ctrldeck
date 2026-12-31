# Relatório da Fase 0 — Reconhecimento (`docs/FASE0.md`)

**Data:** 2026-12-29
**Status:** Concluída — **zero escritas no hardware**, **nenhum programa/driver instalado**, **nenhum comando elevado executado**.

---

## 1. Regras Globais, Ambiente e Ferramentas
- Regras globais (`<RULE[user_global]>`) lidas e respeitadas integralmente; arquivos soltos `~/.gemini/GEMINI.md`, `~/.gemini/AGENTS.md` e `~/.gemini/config/rules/` não existiam no sistema.
- Prompt inicial salvo em [`docs/PROMPT.md`](PROMPT.md). Regras permanentes condensadas em [`AGENTS.md`](../AGENTS.md) (**5.034 caracteres**, abaixo do limite de 10.000) com a **Seção 7 (Basalt primeiro)** completa, e detalhes em `.agents/rules/`.
- Backup externo do SignalRGB salvo **fora do repositório** em `Documents\RGB CtrlDeck_Backups\signalrgb_fase0\` (`HKCU_SignalRgb.reg` = 842 KB + pasta `WhirlwindFX`). Apps originais mantidos intactos como plano B.
- **Confirmação de subagentes:** subagentes do Antigravity usam modelos em nuvem (`inherit`, `flash_lite`, `flash`, `pro`), **não** o Basalt diretamente. Os 7 subagentes em `.agents/agents/` foram configurados com `flash` nos revisores (fazendo primeira passada no Basalt) e `pro` no Guardião e revisão final.

### Ferramentas Disponíveis vs. Ausentes
| Status | Ferramentas |
|---|---|
| **Instaladas e prontas** | `rustc 1.101.0`, `cargo`, `git`, `node`, `npx`, `cargo-bloat`, `gh` (plugin autenticado como `henriquedavi942-dot`), `Basalt` (`muse-glimmer`, `max-context: 16384`) |
| **Ausentes (não instaladas)** | `rg` (usando `Select-String`), `ffmpeg`, `Wireshark`/`tshark`/`USBPcap`, `PawnIO`, `cargo-deny`, `cargo-audit`, `cmake`, `nasm` |

> **Recomendação sobre instalações:** **NÃO** é necessário instalar Wireshark/USBPcap agora (ambos os protocolos foram decodificados na fonte). Para a Fase 1, `jpeg-encoder` (Rust puro) evita instalar `cmake` e `nasm`. `ffmpeg` só será solicitado na Fase 4 (vídeos). `PawnIO` só será solicitado se você quiser temperatura de CPU / controle SMBus da RAM (Fase 4/5).

---

## 2. Régua de Desempenho (Basalt Descarregado)
Resumo das medições reais em [`docs/PERF.md`](PERF.md):
- **SignalRGB (3 processos):** CPU **2,32%**, Working Set **516,0 MB**, Privada **751,0 MB**, GPU **0,00%**, VRAM **5,7 MB**.
- **Jungle Leopard Display (6 processos Electron):** CPU **4,37%**, Working Set **426,1 MB**, Privada **730,5 MB**, GPU **3,45%**, VRAM **214,4 MB**.
- **DRGBmod:** não estava aberto (não iniciado para evitar conflito HID com o SignalRGB em `2023:1408`).
- **TOTAL combinado hoje:** CPU **6,69%**, Working Set **942,1 MB**, Privada **1.481,5 MB**, GPU **3,45%**, VRAM **220,1 MB**.

---

## 3. Importação Somente Leitura do SignalRGB
- **API local `GET http://localhost:16038/api/v1/lighting`:** retornou `403 Forbidden` (exige Pro / desligada); seguido por registro e logs.
- **Controladora:** `2023:1408` (**DeepRGB E8 F**), `LightingMode = Canvas`, `seek = true`.
- **Layout:** `lk`, brilho **100** (`0x64`), `gridSize = 4`, `autoLayoutEnabled = false`.
- **Canais ativos (5 de 8, total = 106 LEDs):**
  - Canal 1: Componente Genérico — **22 LEDs**
  - Canal 2: DeepCool LS AIO Pump — **12 LEDs**
  - Canal 3: Montech AX140 — **24 LEDs**
  - Canal 4: vazio
  - Canal 5: Montech AX140 — **24 LEDs**
  - Canal 6: Montech AX140 — **24 LEDs**
  - Canal 7 e Canal 8: vazios
- **Efeito ativo:** `5-FILEIRAS-STRIMER` ("5 Fileiras STRIMER final"), preset `"branco"`, `effectLeftBig = Pulse`, `effectRightBig = Shift`, `speed = 20`, `barWidth = 21`, `rainbowStack = true`, `colorCycleEnabled = true`. *(Código do efeito **não** copiado para o repositório.)*

---

## 4. Inventário Completo de Hardware (Somente Leitura)
*(Números de série omitidos por privacidade — Seção 10.)*

| Dispositivo | VID:PID / ID PCI | Interface | Quem controla hoje | Controlável no RGB CtrlDeck? |
|---|---|---|---|---|
| **DeepRGB E8 F** | `2023:1408` | USB HID (if 0/2) | SignalRGB / DRGBmod | **Sim — Fase 1** (8 canais, protocolo confirmado) |
| **Jungle Leopard Pro Flow 240 LCD** | **`33C3:7788`** | USB CDC-ACM (`COM4`, 2 Mbps) | Jungle Leopard Display | **Sim — Fase 1** (960×480 JPEG, protocolo confirmado) |
| **Teclado ROYUAN / Epomaker TH80 Pro** | `3151:5029` | USB HID (MI_00..02) | OpenRGB (detectado) | **Sim — Fase 5** (porte GPL do OpenRGB) |
| **Placa-mãe Colorful CVN B650M** | `2F4C:1000` | USB HID (MI_00..02) | — (onboard ARGB) | **Sim — Fase 5** (driver comunitário OpenRGB `colorful-2f4c`) |
| **RAM DDR5 Asgard Valkyrie RGB (2×16 GB)** | `VAM5UH60C30AG-DVALWM` | AMD SMBus (`1022:790B`) | — (requer admin + PawnIO) | **Possível — Fase 5** (exige aprovação PawnIO/admin + aviso SMBus) |
| **GPU RTX 5070** | `10DE:2F04` (`SUBSYS 10DE:205D`) | NvAPI I2C | — | **Avaliar — Fase 5** (verificar se PCB tem LEDs) |
| Receptor mouse wireless | `1D57:FA65` | USB HID | — | Avaliar (Fase 5) |
| LG Monitor Controls / Hub | `043E:9A39` | USB HID + `COM3` | Monitor LG | Não RGB (DDC/CI opcional) |
| Outros periféricos USB (áudio/captura/BT) | `4C4A:4155` (VK S1), `3142:17A8` (fifine), `1915:1025` (Mic), `345F:2109` (USB Video), `8087:1024` (Lenovo Audio), `8087:0029` (Intel BT), `0300:3002`, `2717:FF08` (Redmi Note 8) | Áudio/Video/BT/WinUSB | OS | Não aplicável |

---

## 5. Protocolos Descobertos (Clean-Room)
- **DeepRGB E8 F (`2023:1408`):** [`docs/protocolos/deeprgb-e8.md`](protocolos/deeprgb-e8.md) — 100% confirmado em `DRGB ELITE.js` e `DRGBmod\app.log` (`FanSupport: True`, fw `0.9.212.42`). Pacotes HID de 65 bytes (`0x46` cabeçalho, `0x47 + i` dados, `+0x5C` no último pacote; modo RGB888 `0xBB` ou comprimido `0xAA`).
- **Jungle Leopard LCD (`33C3:7788`, COM4):** [`docs/protocolos/jungle-leopard-lcd.md`](protocolos/jungle-leopard-lcd.md) — 100% confirmado via extração local temporária de `app.asar` (fora do repo). Baud `2_000_000` bps, comandos `[0x55, 0xAA, len_le, cmd, ...payload, csum_le]`, keepalive `0x11` a cada 1500 ms, quadros JPEG `[len_u32_le, ...jpeg, csum_u16_le]`. **Nota:** sua unidade usa PID **`0x7788`** (variante pública), diferente do `0x7792` citado na referência comunitária.
- **Wireshark + USBPcap:** **não necessário** para iniciar a Fase 1.

---

## 6. Plano Detalhado da Fase 1

### Alternativas e Trade-offs Avaliados
- **Concorrência:** *Recomendado:* **threads simples (`std::thread` + canais `crossbeam`/`std::sync::mpsc`)** — menor binário, menor RAM (< 30 MB meta) e zero overhead de runtime `tokio`.
- **Encoder JPEG:** *Recomendado:* **`jpeg-encoder` (Rust puro)** primeiro — compila sem instalar `cmake`/`nasm`, binário menor; comparar depois contra `turbojpeg` se o tempo de encode em 30 fps passar de ~5 ms/frame.
- **Modo de envio E8 F:** *Recomendado:* **RGB888 puro (`0xBB`)** por padrão (cores suaves sem quantização de 4 bits; apenas 455 bytes/frame para 106 LEDs!).

### Escopo da Fase 1
1. Criar Cargo workspace (`core`, `devices`, `sensors`, `import`, `engine`, `ui` stub, `cli`).
2. Implementar drivers em `devices` **com modo simulado (`mock`) obrigatório**:
   - `deeprgb_e8` (`2023:1408`, 8 canais, firmware query `0x02`, `0xBB`/`0xAA`, `dirty-only`).
   - `jungle_leopard_lcd` (`33C3:7788` e `0x7792`, `2_000_000` baud, `getDeviceInfo 0x06`, `setLight 0x03`, keepalive `0x11`, quadro JPEG `dirty-only`).
3. Implementar `core` (tipos de cor, efeitos básicos: fixo, respiração, ciclo, arco-íris, onda, cometa, cintilar) e `engine` (processo sem janela com ícone na bandeja + named pipe restrito ao usuário + desligar ao bloquear/suspender + reconexão automática).
4. Implementar `cli` mínimo (`rgb-ctrldeck-cli status`, `color`, `effect`, `brightness`, `lcd-image`, `--mock`).
5. **Loop de revisão:** `fmt` + `clippy -D warnings` + `test` + `build --release` + `revisor-codigo` (`flash`) + `auditor-desempenho` (`flash`, Basalt descarregado) + `guardiao` (`pro`).
6. **Rodada única de testes físicos (com seu OK):**
   - Fechar `SignalRGB` e `Jungle Leopard Display`.
   - Testar cores nos **8 canais** da DeepRGB E8 F (1 canal por vez para confirmar ordem e LEDs).
   - Testar envio de imagem estática + brilho + keepalive na tela `COM4` (`33C3:7788`).
   - Sem sua confirmação (ou foto), os itens físicos ficam marcados como **não verificados**.

### Aprovações Necessárias Antes de Começar a Fase 1
- Nenhuma instalação de software/driver é obrigatória para a Fase 1.
- Ao chegar no teste físico, precisarei que você confirme o fechamento de `SignalRGB` e `Jungle Leopard Display` e valide visualmente os LEDs e a tela.
