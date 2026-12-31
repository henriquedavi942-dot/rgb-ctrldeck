# Protocolo — DeepRGB E8 / E8 F (`2023:1408`)

> **Status:** Confirmado na fonte local (clean-room). Nenhum código JS proprietário foi copiado.
> **Referência analisada:** Plugin local do SignalRGB (`DRGB ELITE.js`, 231 linhas) + log do DRGBmod (`Name: DeepRGB E8 F, Version: 0.9.212.42, FanSupport: True`) + log do OpenRGB (`[DRGB ELITE] Registering RGB controller`).

## 1. Identificação do Dispositivo
- **Vendor ID (VID):** `0x2023`
- **Product ID (PID):** `0x1408` → **DeepRGB E8 F** (confirmado nesta máquina; `0x1407` é a variante `DeepRGB E8`)
- **Transporte:** USB HID
- **Interfaces válidas:** `0`, `2` ou `-1` (Windows HID report via `hidapi`)
- **Canais ARGB:** **8 canais** (`Channel 1` a `Channel 8`)
- **Limite por canal:** até **132 LEDs** por canal
- **Limite total do dispositivo:** `1024` LEDs
- **Tamanho fixo de escrita HID:** `65` bytes (`1` byte de Report ID `0x00` + `64` bytes de payload)
- **Taxa de quadros:** `30` FPS padrão ou `60` FPS (modo Turbo)
- **Ordem de cor:** RGB (inline)

## 2. Comandos

### 2.1 Consulta de Versão de Firmware
1. Escrita (65 bytes, padded com `0x00`): `[0x00, 0x02, 0x00, ...]`
2. Leitura (5–6 bytes):
   - Quando `hidapi` no Windows omite o Report ID `0x00`: `resp[0] == 0x02`, versão em `resp[1]..resp[4]`.
   - Quando inclui Report ID: `resp[0] == 0x00 && resp[1] == 0x02`, versão em `resp[2]..resp[5]`.

### 2.1b Keepalive (`0x65`)
- Em modos estáticos (quando nenhum quadro `0x46`/`0x47` é enviado), a controladora retorna ao efeito salvo na memória após ~500 ms.
- Enviar `[0x00, 0x65, 0x00, ...]` (65 bytes) a cada **450 ms** (referência: OpenRGB `Controllers/DRGBController/DRGBController.cpp`, Zhi Yan, GPL-2.0-or-later).

### 2.2 Envio de Quadro (Cores dos 8 Canais)
Cada quadro consiste em **1 pacote de cabeçalho** seguido de **N pacotes de dados**:

#### Pacote de Cabeçalho (`0x46`)
| Offset | Tamanho | Valor / Descrição |
|---|---|---|
| `0` | 1 | Report ID `0x00` |
| `1` | 1 | Tipo `0x46` |
| `2` | 1 | Compressão: `0xAA` (4-bit comprimido, 2 LEDs em 3 bytes) ou `0xBB` (RGB888 puro) |
| `3..18` | 16 | Para cada canal `0..7`: `(led_count >> 8) as u8`, `(led_count & 0xFF) as u8` (uint16 big-endian) |
| `19..64` | 46 | Padding `0x00` |

#### Compressão 4-bit (`0xAA`)
Quando habilitada, cada par de LEDs consecutivos `(R0, G0, B0, R1, G1, B1)` é empacotado em 3 bytes:
- `byte[0] = (R0 >> 4) | ((G0 >> 4) << 4)`
- `byte[1] = (B0 >> 4) | ((R1 >> 4) << 4)`
- `byte[2] = (G1 >> 4) | ((B1 >> 4) << 4)`

Isso dobra a capacidade por pacote (`42` LEDs/pacote em vez de `21`), reduzindo tráfego USB pela metade às custas de 4 bits por canal (16 níveis de intensidade). Para transições suaves em `rgb-ctrldeck`, o modo `0xBB` (RGB888 completo) deve ser o padrão, mantendo `0xAA` como opção configurável.

#### Pacotes de Dados (`0x47 + i`)
- Máximo de bytes de cor por pacote: `63` bytes (`21` LEDs sem compressão, ou `42` LEDs com compressão).
- Total de pacotes de dados: `N = ceil(total_leds / (21 * multiplier))`, onde `multiplier = 2` se `0xAA`, `1` se `0xBB`.
- Para `i` de `0` até `N - 1`:
  - `seq = 0x47 + i`
  - **No último pacote** (`i == N - 1`): somar `92` (`0x5C`) ao `seq` (`seq = 0x47 + i + 0x5C`), sinalizando fim do quadro e commit.
  - Pacote: `[0x00, seq, ...até_63_bytes_de_cor, padding_0x00]` (total 65 bytes).

## 3. Configuração Ativa Encontrada no SignalRGB (nesta máquina)
| Canal | Dispositivo / Modelo configurado | LEDs |
|---|---|---:|
| Canal 1 | Componente Genérico (4×22) | 88 |
| Canal 2 | DeepCool LS AIO Pump | 12 |
| Canal 3 | Montech AX140 | 24 |
| Canal 4 | *(vazio)* | 0 |
| Canal 5 | Montech AX140 | 24 |
| Canal 6 | Montech AX140 | 24 |
| Canal 7 | *(vazio)* | 0 |
| Canal 8 | *(vazio)* | 0 |
| **Total** | **5 canais ativos** | **172** |

> Com 172 LEDs em modo RGB888 (`0xBB`): apenas **1 pacote cabeçalho + 9 pacotes de dados = 10 escritas HID de 65 bytes (650 bytes/frame)**! Em 30 FPS isso dá apenas ~19,5 KB/s de tráfego USB.

## 4. Limitações de Segurança
- **Nunca** gravar firmware ou bootloader (para isso usar o DRGBmod oficial).
- **Não** controlar ventoinhas (FanSupport=True existe no hardware, mas está fora de escopo até a Fase 6 — Extras).
- O driver Rust deve implementar **modo simulado (`mock`)** antes de qualquer envio real.
