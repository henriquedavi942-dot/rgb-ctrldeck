# Protocolo — Placa-mãe Colorful ARGB (`2F4C:1000` / `2F4C:1018`)

> **Status:** Referência clean-room baseada em projeto aberto (GPL-2.0): [czw63/colorful-2f4c-openrgb](https://github.com/czw63/colorful-2f4c-openrgb). Nenhum código proprietário foi copiado.
> **Validação física nesta máquina (`2F4C:1000`):** pendente confirmação visual do usuário e conferência de `interface_number`/`usage_page` via `rgb-ctrldeck-cli scan-devices`.

## 1. Identificação do Dispositivo
- **VID:** `0x2F4C` (Colorful Technology)
- **PIDs suportados:** `0x1018` (confirmado no projeto de referência) e `0x1000` (detectado localmente na placa-mãe Colorful CVN B650M)
- **Interface HID alvo:** **`interface = 2`**, **`usage_page = 0xFF01`**
- **Interface ignorada:** `usage_page = 0xFF00` (`X570-USBHID-LED` — não usada para iluminação)
- **Tamanho do report:** **65 bytes** (`[0x00, ...64 bytes de payload]`, Report ID `0x00`)

## 2. Sequência de Envio Direto (Volátil, sem gravar flash)
Capacidade máxima do protocolo: **200 LEDs** (10 pacotes × 20 LEDs RGB).

1. **Pacotes de dados (`n = 0..=9`):**
   ```text
   [0x00, 0x01, 0x00, 0x88, n, r0, g0, b0, ..., r19, g19, b19]
   ```
   - 1 byte Report ID (`0x00`) + 4 bytes cabeçalho (`0x01 0x00 0x88 n`) + 60 bytes RGB (20 LEDs × 3) = **65 bytes**.
2. **Fim de transferência:**
   ```text
   [0x00, 0x01, 0x00, 0x88, 0xFF, 0x00, ...] (65 bytes)
   ```
3. **Commit / aplicar frame:**
   ```text
   [0x00, 0x01, 0x00, 0xAA, 0x00, 0x00, ...] (65 bytes)
   ```

## 3. Segurança
- Apenas streaming direto volátil (`0x88` + `0xAA`).
- Os comandos de animação de hardware (`0x01`, `0x02`, `0x03`) **não** são enviados porque não possuem documentação completa/validada de parâmetros seguros.
- Não grava firmware nem flash.
