# Backlog — RGB95 (`docs/BACKLOG.md`)

Itens identificados na Fase 0 e priorizados por valor:

1. **[Alta — Fase 1]** Criar workspace Cargo (`core`, `devices`, `sensors`, `import`, `engine`, `ui`, `cli`) com drivers `deeprgb_e8` e `jungle_leopard_lcd` em modo simulado (`mock`) primeiro.
2. **[Alta — Fase 1]** Benchmarkar `jpeg-encoder` (Rust puro, sem CMake/NASM) contra `turbojpeg` (exige CMake+NASM) para quadros 960×480 em `release` e registrar em `docs/PERF.md`.
3. **[Alta — Fase 1]** Validar fisicamente os 8 canais da DeepRGB E8 F (`2023:1408`) e uma imagem estática na tela Jungle Leopard (`33C3:7788`, COM4) após fechar SignalRGB e Jungle Leopard Display.
4. **[Média — Fase 1]** Medir o `DRGBmod` isoladamente (com SignalRGB fechado) se o usuário quiser completar a régua de comparação em `docs/PERF.md`.
5. **[Média — Fase 2]** Importar automaticamente os 5 canais ativos (106 LEDs) e recriar nativamente em Rust o efeito `5-FILEIRAS-STRIMER` (preset `branco`).
6. **[Média — Fase 3]** Criar protótipo visual da tela principal neo-brutalista Win95 e submeter ao `revisor-design` antes de implementar `egui`.
7. **[Baixa — Fase 5]** Portar drivers OpenRGB para o teclado ROYUAN (`3151:5029`), placa-mãe Colorful (`2F4C:1000`) e avaliar RAM Asgard DDR5 (com aprovação explícita de PawnIO/admin).
8. **[Baixa — Fase 6]** Avaliar `cargo-deny` e `cargo-audit` em CI local para auditar licenças GPL e vulnerabilidades de crates.
