# Arquitetura — RGB CtrlDeck

## Workspace Cargo
Módulos planejados:
- `core`: modelos de cor, efeitos nativos em Rust, layout/canvas, configuração serializável e perfis.
- `devices`: um driver isolado por aparelho (DeepRGB E8, Jungle Leopard LCD, futuros portes OpenRGB), todos com modo simulado (`mock`/`dry-run`) obrigatório.
- `sensors`: leitura de GPU (NVML), sistema (CPU/RAM/disco/rede via `sysinfo` / Windows APIs) e cliente IPC para o ajudante opcional de PawnIO.
- `import`: leitura somente-leitura das configurações do SignalRGB (`HKCU`, `Documentos\WhirlwindFX`, logs e tentativa opcional em `localhost:16038/api/v1/lighting`).
- `engine`: daemon leve sem janela, com ícone na bandeja do Windows, servidor de named pipe restrito ao usuário atual (DACL/SID do usuário), loop de renderização dirty-only (só redesenha/reenvia o que mudou).
- `ui`: executável separado em `egui` (nativo, sem WebView). Abre pela bandeja; minimizar/fechar encerra o processo de UI mantendo o `engine` ativo.
- `cli`: interface de linha de comando para automação, perfis, diagnóstico e controle via named pipe.

## Isolamento de Privilégios
- Temperatura de CPU exige PawnIO + administrador: isolar em um ajudante mínimo elevado que **apenas lê sensores**, não executa comandos e não carrega plugins. Ler PawnIO direto (sem .NET).
- PawnIO é estritamente opcional (alguns anti-cheats bloqueiam).

## Bibliotecas Candidatas
- `windows`, `hidapi`, `serialport`, `nvml-wrapper`, `sysinfo`, `tiny-skia`, `rustfft`.
- JPEG: benchmarkar `jpeg-encoder` contra `turbojpeg` antes de decidir (lembrando que `turbojpeg` exige CMake e NASM e pode aumentar tamanho do binário).
- Preferir threads simples a runtime assíncrono (`tokio`) se bastarem.

## Metas de Desempenho (release, Basalt descarregado)
| Cenário (UI fechada) | RAM | CPU total | GPU |
|---|---|---|---|
| Cor fixa e tela estática | < 30 MB | < 0,3% | ~0% |
| Efeito animado e tela 30 fps | < 80 MB | < 2% | ~0% |
| Ambiente de tela | < 120 MB | < 3% | mínima |

UI aberta: até +100 MB. Binários somados: até 20 MB.
