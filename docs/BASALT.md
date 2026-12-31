# Registro de Uso do Basalt (`docs/BASALT.md`)

> Regra permanente: toda chamada ao Basalt (`http://127.0.0.1:8080`, modelo `muse-glimmer`, `max-context: 16384`) deve ser registrada com uma linha aqui.

| Data/Hora | Tarefa | Tamanho enviado (bytes) | Tempo (s) | Resultado | Observação |
|---|---|---:|---:|---|---|
| 2026-12-29 | Fase 0 — Análise `srgb_reg_part1.txt` (registro SignalRGB) | 17.984 | 24,3 | Aproveitada | Extraiu 5 canais ativos (106 LEDs), efeito `5-FILEIRAS-STRIMER`, layout `lk`, brilho 100 |
| 2026-12-29 | Fase 0 — Análise `srgb_log_part1.txt` (log SignalRGB parte 1) | 17.914 | 22,7 | Aproveitada | Confirmou SMBus `1022:790b`, GPU `2f04:205d`, efeito ativo e erros ADLX/RTSS |
| 2026-12-29 | Fase 0 — Análise `srgb_log_part2.txt` (log SignalRGB parte 2) | 18.001 | 24,0 | Aproveitada | Confirmou 13 dispositivos USB pais e `2023:1408` = DRGBmod.com; falhas SMBus |
| 2026-12-29 | Fase 2 — Análise `5-FILEIRAS-STRIMER.html` (canvas e meta tags) | 18.738 | 33,1 | Aproveitada | Mapeou canvas 320×200, 5 fileiras (40 px cada) e meta parameters |
| 2026-12-29 | Fase 2 — Extração matemática F1/F2 (`strimer_script_only.txt`) | 14.781 | 41,3 | Aproveitada | Extraiu divisão F1/F2, espelhamento horizontal e `Alternate` |
| 2026-12-29 | Fase 2 — Extração matemática F3–F5 (`strimer_part2.txt`) | 8.049 | 61,2 | Aproveitada | Extraiu `Shift`, blocos F3, barra F4 (bounce/loop) |
| 2026-12-29 | Fase 4 — Mapeamento `crates/engine/src/worker.rs` (870 linhas) | ~26.000 | 38,0 | Aproveitada | Localizou `SharedInner`, `handle_request`, `run_lcd_worker` e loop de FPS |
| 2026-12-29 | Fase 4 — Mapeamento `crates/ui/src/main.rs` (604 linhas) | ~18.500 | 35,0 | Aproveitada | Localizou `RgbCtrlDeckApp`, `menubar`, `props_panel` e `statusbar` |
| 2026-12-30 | Fase 6.1 — Resumo `crates/ui/src/theme.rs` (304 linhas) | ~9.500 | 42,0 | Aproveitada | Extraiu paletas hex exatas `SoftDark` e `Classic95` para paridade 1:1 com o LCD |
| 2026-12-30 | Fase 6.1 — Resumo `crates/core/src/lcd_scene.rs` (625 linhas) | ~18.000 | 37,0 | Aproveitada | Mapeou structs/enums e faixas de linhas dos presets |
| 2026-12-30 | Fase 6.1 — Resumo `crates/devices/src/lcd_compositor.rs` (984 linhas) | ~28.000 | 47,0 | Aproveitada | Mapeou `Palette` antiga e helpers de desenho antes do redesign Win95 |
| 2026-12-30 | Fase 8 — Auditoria `crates/devices/src/ene_dram.rs` (338 linhas) | ~10.800 | 13,0 | Aproveitada | Confirmou `led_count` (`0x1C02`), `R,B,G` e ausência de `ENE_REG_MODE` |
| 2026-12-30 | Fase 8 — Mapeamento `crates/core/src/lcd_scene.rs` (998 linhas) | ~28.000 | 16,9 | Aproveitada | Listou `LcdStyle`, `LcdLayerKind`, `LcdSceneConfig` |
| 2026-12-30 | Fase 8 — Resumo `crates/ui/src/tabs_lcd.rs` (488 linhas) | ~18.000 | 13,1 | Aproveitada | Mapeou seções atuais antes do redesign com mini-previews e drag-and-drop |
| 2026-12-30 | Fase 8 — Resumo `crates/ui/src/tabs_lighting.rs` (578 linhas) | ~19.000 | 14,4 | Aproveitada | Mapeou quickbar, canais e textos obsoletos antes da simplificação |

## Resumo — Fase 0
- **Total de chamadas:** 3
- **Volume enviado ao Basalt:** 53.899 bytes (~52,6 KB)
- **Tempo total de GPU local:** 71,0 s (média: 23,7 s/chamada)
- **Aproveitadas / Refeitas:** 3 aproveitadas, 0 refeitas
- **Economia:** dumps longos do registro e logs do SignalRGB não foram carregados crus no contexto em nuvem; apenas os resumos curtos (~900–1000 chars cada) foram lidos. Bytes de protocolo foram conferidos diretamente nas fontes curtas (`DRGB ELITE.js`, `serialport.js`, `device.js`).

## Resumo — Fase 2
- **Total de chamadas:** 3
- **Volume enviado ao Basalt:** 41.568 bytes (~40,6 KB)
- **Tempo total de GPU local:** 135,6 s (média: 45,2 s/chamada)
- **Aproveitadas / Refeitas:** 3 aproveitadas, 0 refeitas
- **Observação:** fórmulas faltantes de `Wave`, `Swirl`, `Pulse` e `F5` foram conferidas diretamente nos trechos curtos apontados (clean-room, zero código JS copiado para o repositório).

## Resumo — Fase 4
- **Total de chamadas:** 2
- **Volume enviado ao Basalt:** ~44.500 bytes (~43,5 KB)
- **Tempo total de GPU local:** 73,0 s (média: 36,5 s/chamada)
- **Aproveitadas / Refeitas:** 2 aproveitadas, 0 refeitas
- **Observação:** arquivos > 300 linhas (`worker.rs`, `ui/src/main.rs`) foram mapeados pelo Basalt antes da leitura direcionada dos trechos necessários.

## Resumo — Fase 6.1 (LCD Win95 + PawnIO)
- **Total de chamadas:** 3
- **Volume enviado ao Basalt:** ~55.500 bytes (~54,2 KB)
- **Tempo total de GPU local:** 126,0 s (média: 42,0 s/chamada)
- **Aproveitadas / Refeitas:** 3 aproveitadas, 0 refeitas
- **Observação:** mapeamento de `theme.rs`, `lcd_scene.rs` e `lcd_compositor.rs` antes do redesign neo-brutalista Win95.
