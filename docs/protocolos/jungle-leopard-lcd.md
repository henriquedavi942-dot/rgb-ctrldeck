# Protocolo — Water Cooler Jungle Leopard Pro Flow 240 LCD (`33C3:7788`)

> **Status:** Confirmado na fonte local (clean-room). Nenhum código JS/binário proprietário foi copiado.
> **Referências creditadas:**
> - Análise local do pacote oficial *Jungle Leopard Display* (`serialport.js`, `device.js`, `deviceList.js`, `appConstant.js`, extraídos temporariamente fora do repositório).
> - Referências abertas da comunidade: [KruxSYS/jungle-leopard-display](https://github.com/KruxSYS/jungle-leopard-display) e [knec14-sketch/EOne-Screen](https://github.com/knec14-sketch/EOne-Screen) (somente referência de protocolo; código Rust será escrito do zero).

## 1. Identificação do Dispositivo
- **Vendor ID (VID):** `0x33C3`
- **Product ID (PID) nesta máquina:** **`0x7788`** (variante pública/genérica listada em `appConstant.js` como `'7788'`, diferente da referência comunitária `'7792'`, que também está na whitelist de `33C3`)
- **Transporte:** USB CDC-ACM (porta serial virtual `COM4`)
- **Baud rate:** **`2_000_000` bps** (`0x1E8480`)
- **Resolução confirmada para `33C3:7788`:** `480×960` / `960×480` (depende da rotação informada por `getDeviceInfo`)
- **Controlador:** família TXW818 (ST7701S)

## 2. Framing de Comandos de Controle
Todos os comandos de controle seguem o envelope binário:

```text
[0x55, 0xAA, len_lo, len_hi, cmd, ...payload, csum_lo, csum_hi]
```

| Campo | Tamanho | Descrição |
|---|---|---|
| Header | 2 bytes | Magic fixo `0x55`, `0xAA` |
| `len` | 2 bytes (u16 LE) | `payload.len() + 7` (tamanho total do pacote) |
| `cmd` | 1 byte | Código do comando |
| `payload` | `N` bytes | Opcional (`N = 0` se vazio) |
| `csum` | 2 bytes (u16 LE) | Soma aditiva de todos os bytes anteriores `& 0xFFFF` |

### 2.1 Tabela de Comandos Seguros (Permitidos no RGB CtrlDeck)
| `cmd` | Nome | Payload | Espera resposta? | Notas |
|---|---|---|---|---|
| `0x06` | `getDeviceInfo` | vazio | Sim | Resposta: envelope com JSON UTF-8 entre offset `5` e `len - 2` (contém `uid`, `width`, `height`, `angle`, `version`, `model`, `region`). |
| `0x03` | `setLight` | `[brightness: u8]` | Não | Define brilho da tela (ex.: 0..100). |
| `0x11` | `keepalive` | vazio | Não | Enviado a cada **1500 ms** (após atraso inicial de 2000 ms) para manter o modo live ativo. |
| `0x14` | `setMotionBeforeOffScreen` | `[enabled: u8, seconds: u8]` | Sim | Apenas firmware `>= 4.1`. |
| `0x15` | `setMotionTimeout` | `[enabled: u8, seconds: u8]` | Sim | Apenas firmware `>= 2.8`. |
| `0x20` | `setRegion` | UTF-8 | Sim | Região/idioma. |
| `0x21` | `close` | vazio | Sim | Fecha modo ativo (firmware `>= 3.1`). |
| *(raw)* | `stop` | `[0xFF, 0xD9, 0xFF, 0xD9]` | Não | Marcador bruto de parada (firmware `>= 2.8`), enviado antes de comandos de controle. |

> **Comandos PROIBIDOS no RGB CtrlDeck (Seção 9):** `0x23` (`setSerialNum`), `0x01` (`restart` salvo recuperação explícita) e qualquer comando de **OTA/firmware**.

### 2.2 Sequência de Handshake (Confirmada em `device.js` e `main.log`)
1. `deviceClear`: aguarda `500 ms` → envia `[0xFF, 0xD9, 0xFF, 0xD9]` → envia `[0x00, 0x00, 0x00, 0x00]` → aguarda `200 ms`.
2. `getDeviceInfo` (`0x06`) — modelo real nesta máquina: `TXW818-ST7701S-5.5inch-hor`, fw `3.1`, `960×480`.
3. `setMotionTimeout` (`0x15`, payload `[0, 3]`).
4. `setLight` (`0x03`, payload `[brilho]`).
5. `enter_live_mode`: aguarda `100 ms` → `keepalive` (`0x11`) → aguarda `100 ms`.
6. Enviar quadros JPEG (limite **`80 KB`** para fw `3.1`).
7. Para alterar brilho durante o live: `stop` (`0xFF 0xD9 0xFF 0xD9`) → `setLight` → `enter_live_mode` → reenviar último quadro.

## 3. Envio de Quadros JPEG ao Vivo (Live Stream)
Cada quadro renderizado (960×480 ou 480×960) é comprimido em **JPEG** e enviado com cabeçalho de tamanho + checksum:

```text
[len_u32_le (4 bytes), ...jpeg_bytes, csum_u16_le (2 bytes)]
```

- `len_u32_le`: tamanho exato do buffer `jpeg_bytes` em uint32 little-endian.
- `csum_u16_le`: soma aditiva `(sum(len_bytes) + sum(jpeg_bytes)) & 0xFFFF` em uint16 little-endian.
- **Controle adaptativo de qualidade:** se o JPEG ultrapassar o limite `max_size_kb` do modelo, reduzir a qualidade em passos de `2` (mínimo `1`).
- **Otimização dirty-only no RGB CtrlDeck:** só re-encodar e reenviar quando o quadro realmente mudar (em tela estática, manter apenas o keepalive `0x11` a cada 1,5 s).

## 4. Diferenças Observadas vs. Referência Comunitária
| Item | Referência (`KruxSYS/jungle-leopard-display`) | Esta máquina (`app.asar` oficial) |
|---|---|---|
| PID | `0x7792` | **`0x7788`** (ambos suportados pelo mesmo driver) |
| Baud rate | CDC-ACM | `2_000_000` bps (`0x1E8480`) |
| Framing | `0x55 0xAA` + checksum | Confirmado idêntico (soma u16 LE) |
| Keepalive | Live keepalive | Confirmado: `cmd = 0x11` a cada 1500 ms |

## 5. Necessidade de Wireshark / USBPcap
**Não necessário para a Fase 1**, pois o framing completo, baud rate, comandos e checksum foram confirmados diretamente na fonte do app oficial. Wireshark + USBPcap fica como **contingência** apenas se o teste físico da Fase 1 divergir em algum detalhe de firmware.
