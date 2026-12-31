# Protocolo ENE SMBus DRAM — Asgard Valkyrie DDR5 (`0x71` / `0x73`)

> Crédito de protocolo: **OpenRGB `ENESMBusController`** (Adam Honse / CalcProgrammer1,
> `SPDX-License-Identifier: GPL-2.0-or-later`), portado de forma clean-room em
> `crates/devices/src/ene_dram.rs` (compatível com `GPL-3.0-or-later`).

## Hardware confirmado nesta máquina (`--probe` somente leitura)
- **Controlador SMBus:** AMD PIIX4 (`1022:790B`, `io_base: 0xB00`) via módulo oficial assinado `SmbusPIIX4.bin` (`namazso/PawnIO.Modules` v0.2.12, LGPL-2.1).
- **Módulos detectados:**
  - `0x71` (`113`): versão `AUDA0-E6K5-0101`, `led_count = 8`, `direct_reg = 0x8100` (V2).
  - `0x73` (`115`): versão `AUDA0-E6K5-0101`, `led_count = 8`, `direct_reg = 0x8100` (V2).
- **Check `"Micron"` (`0x1030..0x1035`):** negativo (não é Micron).

## Regras invioláveis de segurança
- **Faixa SPD `0x50..=0x57`:** bloqueada explicitamente em `ene_dram.rs` (nunca acessada).
- **Somente escrita volátil:** `0x8020 = 0x01` (Direct Mode) e `0x80A0 = 0x01` (Apply). Escrita de flash `0x80A0 = 0xAA` é **bloqueada em código**.
- **Ordem de bytes:** `{ R, B, G }` por LED, registro de 16 bits enviado big-endian via `WORD_DATA(0x00, reg.swap_bytes())` + `BYTE_DATA(0x01, val)`.
- **Isolamento:** `rgb-ctrldeck-sensor-helper.exe` continua 100% somente leitura; escritas voláteis ficam isoladas em `rgb-ctrldeck-ram-helper.exe` (`\\.\pipe\rgb-ctrldeck-ram`, `D:P`, `FILE_FLAG_FIRST_PIPE_INSTANCE`, `PIPE_REJECT_REMOTE_CLIENTS`, limite 2 KB).
