# Relatório da Fase 5 — Outros Aparelhos RGB (`docs/FASE5.md`)

**Data:** 2026-12-29
**Status:** Concluída no código — placa-mãe Colorful `2F4C:1000` implementada e aguardando confirmação visual do usuário; demais dispositivos justificados com segurança (sem escrita especulativa).

## 1. Varredura Somente Leitura (`rgb-ctrldeck-cli scan-devices`)
Interface real confirmada na máquina sem enviar nenhum pacote durante a varredura:

| Dispositivo | VID:PID | Interface / Usage Page | Status na Fase 5 |
|---|---|---|---|
| **DeepRGB E8 F** | `2023:1408` | HID `if 0` / `0xFF00` | **Resolvido** (Fases 1–4, 8 canais, 172 LEDs ativos) |
| **Jungle Leopard LCD** | `33C3:7788` | Serial `COM4` (2 Mbps) | **Resolvido** (Fases 1–4, 960×480 YUV 4:2:0, 2 Hz) |
| **Placa-mãe Colorful CVN B650M** | `2F4C:1000` | **`if 2` / `0xFF01`** *(ignora `if 1` `0xFF00` `X570-USBHID-LED`)* | **Driver implementado** (`colorful_mb.rs`, `0x88` + `0xAA`, volátil) — **aguarda confirmação visual** |
| **Teclado R85HE (ROYUAN)** | `3151:5029` | HID `if 1/2` / `0xFFFF` | **Justificado (somente leitura):** não consta nos plugins SignalRGB/OpenRGB de modo direto volátil (`4002/4003/4015`, `5026/502d`); relatos comunitários apontam risco de desgaste de flash em `5029`. Seção 9 proíbe inventar/fazer fuzzing de comandos. |
| **RAM DDR5 Asgard Valkyrie RGB** | `VAM5UH60C30AG-DVALWM` | AMD SMBus (`1022:790B`) | **Justificado (aguarda aprovação):** requer **PawnIO** + ajudante elevado mínimo (Seção 9: nunca instalar driver, rodar como admin ou escrever SMBus `0x50..0x57` sem aprovação explícita). |
| **GPU RTX 5070** | `10DE:2F04` (`SUBSYS 10DE:205D`) | NvAPI I2C | **Justificado (somente leitura):** telemetria NVML ativa; sem mapa I2C Blackwell verificado no OpenRGB ainda. |
| **Receptor mouse 2.4G 8K HS (LXDDZ)** | `1D57:FA65` | HID `if 2` / `0xFF00` | **Justificado (sem driver):** receptor genérico sem documentação pública / driver OpenRGB. |
| **Monitor/Hub LG** | `043E:9A39` | Serial `COM3` | **N/A** (não RGB). |

## 2. Driver `colorful_mb` (`2F4C:1000` / `2F4C:1018`)
- Protocolo documentado em [`docs/protocolos/colorful-2f4c.md`](protocolos/colorful-2f4c.md) (referência GPL-2.0: `czw63/colorful-2f4c-openrgb`).
- Match estrito em `interface == 2` e `usage_page == 0xFF01` (nunca abre `0xFF00` decoy).
- Streaming direto volátil (`0x88` × 10 blocos de 20 LEDs + `0x88 0xFF` fim + `0xAA 0x00` commit), `dirty-only`, sincronizado com os LEDs da E8 F.
- Configurável em **Perfis & Sistema → Placa-mãe Colorful (2F4C:1000)** (ativar/desativar e quantidade `1..=200` LEDs).
- **Sem gravação de firmware/flash.**

## 3. Aprovações Solicitadas ao Usuário
1. **Confirmação física:** verificar se o LED onboard da placa-mãe Colorful (`2F4C:1000`) agora acompanha as cores do gabinete.
2. **PawnIO (opcional):** autorizar ou não a instalação do **PawnIO** + ajudante elevado mínimo (só lê sensores/SMBus) para liberar **temperatura da CPU** no LCD e avaliar controle SMBus da **RAM Asgard DDR5 RGB**.
