# Registro de Uso do Basalt (`docs/BASALT.md`)

> Regra permanente: toda chamada ao Basalt (`http://127.0.0.1:8080`, modelo `muse-glimmer`, `max-context: 16384`) deve ser registrada com uma linha aqui.

| Data/Hora | Tarefa | Tamanho enviado (bytes) | Tempo (s) | Resultado | Observação |
|---|---|---:|---:|---|---|
| 2026-12-29 | Fase 0 — Análise `srgb_reg_part1.txt` (registro SignalRGB) | 17.984 | 24,3 | Aproveitada | Extraiu 5 canais ativos (106 LEDs), efeito `5-FILEIRAS-STRIMER`, layout `lk`, brilho 100 |
| 2026-12-29 | Fase 0 — Análise `srgb_log_part1.txt` (log SignalRGB parte 1) | 17.914 | 22,7 | Aproveitada | Confirmou SMBus `1022:790b`, GPU `2f04:205d`, efeito ativo e erros ADLX/RTSS |
| 2026-12-29 | Fase 0 — Análise `srgb_log_part2.txt` (log SignalRGB parte 2) | 18.001 | 24,0 | Aproveitada | Confirmou 13 dispositivos USB pais e `2023:1408` = DRGBmod.com; falhas SMBus |

## Resumo — Fase 0
- **Total de chamadas:** 3
- **Volume enviado ao Basalt:** 53.899 bytes (~52,6 KB)
- **Tempo total de GPU local:** 71,0 s (média: 23,7 s/chamada)
- **Aproveitadas / Refeitas:** 3 aproveitadas, 0 refeitas
- **Economia:** dumps longos do registro e logs do SignalRGB não foram carregados crus no contexto em nuvem; apenas os resumos curtos (~900–1000 chars cada) foram lidos. Bytes de protocolo foram conferidos diretamente nas fontes curtas (`DRGB ELITE.js`, `serialport.js`, `device.js`).
