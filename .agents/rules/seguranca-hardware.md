# Segurança do Hardware — RGB CtrlDeck

Regras invioláveis:
1. Nunca grave firmware ou bootloader.
2. **SMBus (RAM e placa-mãe)**: uma escrita errada pode inutilizar o hardware. **Nunca** escreva nos endereços `0x50` a `0x57` (SPD da RAM). Use a detecção e os avisos de risco do OpenRGB e peça OK explícito do usuário antes da primeira escrita em cada aparelho.
3. Antes de qualquer teste, faça backup das configurações do SignalRGB (registro e pasta `WhirlwindFX`) fora do repositório. Não desinstale os apps originais (plano B).
4. Nunca envie comandos inventados nem faça fuzzing. Só use o que foi observado nos apps originais ou documentado em projeto aberto.
5. Não altere bomba nem ventoinhas antes da fase de extras (Fase 6).
6. Um programa por aparelho: feche SignalRGB, DRGBmod e Jungle Leopard Display antes de testar.
7. Peça aprovação explícita do usuário antes de:
   - instalar programa ou driver (Wireshark, USBPcap, PawnIO, ffmpeg, etc.);
   - executar como administrador;
   - gravar algo no aparelho (ex.: efeito de inicialização persistente);
   - alterar a inicialização do Windows;
   - tornar o repositório público.
8. Todo driver deve implementar modo simulado para testes sem hardware.
