# Prompt inicial: RGB95 (nome provisório)

## 0. Antes de tudo
- Responda sempre em português do Brasil.
- Leia e siga todas as minhas regras globais (`~/.gemini/GEMINI.md`, `~/.gemini/AGENTS.md`, `~/.gemini/config/rules/*.md`). Se algo aqui conflitar com elas, elas vencem. Se o conflito envolver segurança do hardware ou publicação, pergunte antes.
- Salve este prompt em `docs/PROMPT.md`. Condense as regras permanentes em um `AGENTS.md` curto (menos de 10 mil caracteres) e o restante em `.agents/rules/`.

## 1. Objetivo
Criar em Rust um único app para Windows 11 que substitua o SignalRGB, o DRGBmod e o app da Jungle Leopard no meu PC, com tudo o que eles oferecem para o meu hardware e mais, gastando o mínimo de CPU, RAM e GPU.

## 2. Meu hardware
- Ryzen 5 7500F, RTX 5070, 32 GB de RAM, tela 2560x1440.
- Controladora DeepRGB E8, 8 canais ARGB (confirme se é E8 ou E8 F).
- Water cooler Jungle Leopard Pro Flow 240 com LCD (referência da comunidade: TXW818, 960x480, porta serial, quadros JPEG, VID:PID 33C3:7792. Confirme na minha máquina).
- Outros aparelhos RGB: descobrir por varredura.

## 3. Arquitetura
Cargo workspace com módulos separados: `core` (cor, efeitos, layout, configuração), `devices` (um driver por aparelho), `sensors`, `import` (SignalRGB), `engine`, `ui`, `cli`.

- **engine**: processo leve, sem janela, com ícone na bandeja. Controla os aparelhos.
- **ui**: executável separado em `egui` (interface nativa, sem WebView). Abre pela bandeja; minimizar ou fechar encerra esse processo e o motor continua na bandeja.
- Comunicação por named pipe restrito ao meu usuário.
- Temperatura da CPU exige PawnIO e administrador. Isole isso em um ajudante mínimo elevado, que só lê sensores e não executa comandos nem carrega plugins. Leia o PawnIO direto, sem carregar .NET. GPU via NVML. PawnIO é opcional (alguns anti-cheats o bloqueiam).
- Candidatos: `windows`, `hidapi`, `serialport`, `nvml-wrapper`, `sysinfo`, `tiny-skia`, `rustfft`. Para JPEG, meça `jpeg-encoder` contra `turbojpeg`. Evite runtime assíncrono se threads simples bastarem.

## 4. Metas de desempenho
Meça em build release, com o Basalt descarregado, e registre em `docs/PERF.md`.

| Cenário (interface fechada) | RAM | CPU total | GPU |
|---|---|---|---|
| Cor fixa e tela estática | < 30 MB | < 0,3% | ~0% |
| Efeito animado e tela a 30 fps | < 80 MB | < 2% | ~0% |
| Ambiente de tela | < 120 MB | < 3% | mínima |

Interface aberta: até 100 MB a mais. Binários somados: até 20 MB. Só redesenhe e reenvie o que mudou. Se uma meta for inviável, mostre a medição e me consulte.

## 5. Funcionalidades

**Importação do SignalRGB (prioridade)**
- Somente leitura: `HKCU\Software\WhirlwindFX\SignalRgb`, `Documentos\WhirlwindFX`, `%LOCALAPPDATA%\VortxEngine`, `%LOCALAPPDATA%\WhirlwindFX\SignalRgb\Logs`.
- Tente também `GET http://localhost:16038/api/v1/lighting` (a API pode exigir o Pro e estar desligada; siga sem ela).
- Traga dispositivos, canais, LEDs, layout, brilho e o **efeito ativo com seus parâmetros**.
- Recrie o efeito ativo nativamente em Rust. Não embuta navegador nem copie o código do efeito para o repositório.

**Iluminação**
- Fixo, respiração, ciclo, arco-íris, onda, cometa, cintilar, gradiente próprio, cor por temperatura ou carga.
- Visualizadores de áudio (WASAPI loopback) e ambiente de tela (escolha de monitor, desfoque, suavização).
- Integrações de jogos (ex.: Game State Integration).
- Por aparelho e canal: LEDs, direção, brilho, correção de cor.
- Editor de layout com modelos de ventoinhas e fitas.
- Perfis, troca automática por programa aberto, horários, modo noturno, apagar ao bloquear ou suspender.

**Tela do water cooler**
- Imagem, GIF, vídeo e playlist. O vídeo é pré-processado uma vez (ffmpeg) e depois toca sem ffmpeg.
- Editor de camadas: texto, relógio, medidores, gráficos e barras.
- CPU, GPU, RAM, disco, rede, clima (Open-Meteo), música tocando com capa (sessão de mídia do Windows), temas de dia e noite.
- Brilho, rotação, keepalive, perfis de tela ligados aos perfis de luz.

**Controladora**
- 8 canais, LEDs por canal, modos suportados pelo aparelho.
- Efeito de inicialização gravado na controladora, somente com minha aprovação.
- Atualização de firmware fica de fora: para isso uso o app DRGBmod oficial.

**Outros aparelhos**
- Varra USB/HID, serial, SMBus (RAM, placa-mãe) e GPU. Gere uma lista com o que dá para controlar e como.
- Para cada um, porte o driver do OpenRGB para Rust. Não dependa de outro app rodando.

**Sistema**
- Bandeja (perfis, brilho, desligar luzes, abrir, sair), iniciar com o Windows, reconexão após suspensão ou desconexão, atalhos globais, CLI, backup da configuração, logs rotativos, interface em pt-BR.

**Mais tarde, opcionais**
- Curvas de ventoinha com proteção contra falha, macros, API local (só localhost, com token), controle pelo celular.

Na Fase 0, pesquise a fundo o que mais os três apps e os concorrentes (OpenRGB, Artemis) oferecem e complete `docs/FUNCIONALIDADES.md`, marcando viabilidade, custo de desempenho e fase de cada item.

## 6. Design: neo-brutalismo com Windows 95/98
Referências: Nielsen Norman Group sobre neobrutalism, as 10 heurísticas de Nielsen, The Windows Interface Guidelines for Software Design (Microsoft, 1995) e WCAG 2.2 AA.

- **Cores**: cinza `#C0C0C0` (janelas), preto `#000000` (bordas, texto, sombras), branco `#FFFFFF` (conteúdo), marinho `#000080` (barra de título, seleção), amarelo `#FFD400` (ação principal), magenta `#FF3EA5` (alerta).
- **Formas**: cantos retos, borda preta de 3 px, sombra dura deslocada 4 px sem desfoque, bisel 95 em botões (afunda ao clicar), grade de 8 px.
- **Fontes** (licença OFL): Pixelify Sans nos títulos, IBM Plex Sans no texto. Não embuta fontes da Microsoft.
- **Janela**: barra de título, menu, árvore de dispositivos à esquerda, prévia ao centro, propriedades à direita, barra de status mostrando o consumo do próprio app.
- **Elemento marcante**: a prévia ao vivo, com cada aparelho como um bloco grosso acendendo nas cores reais. O resto fica discreto.
- **Uso**: contraste mínimo 4,5:1, alvos de clique de pelo menos 24x24, teclado completo com foco visível, escala de DPI, mensagens de erro que dizem como resolver, o mesmo nome para a mesma ação em todo lugar.

Antes de programar a interface, faça um protótipo da tela principal e revise-o com o agente de design.

## 7. Economia de tokens: Basalt primeiro (regra permanente, vai inteira no `AGENTS.md`)

Use o Basalt como você já sabe usar. Passe a ele os **caminhos** dos arquivos: se o modelo em nuvem ler o conteúdo antes de repassar, não há economia.

**Obrigatório passar pelo Basalt antes de a nuvem ler**
- Arquivo com mais de 300 linhas ou saída de comando com mais de 100 linhas.
- Dumps, strings, logs, capturas em texto e saída do Ghidra (filtre antes com `rg`).
- Primeira passada de toda revisão de código.
- Rascunhos de testes, documentação e mensagens de commit.

**Fica na nuvem**
- Arquitetura, decisões de protocolo, `unsafe`/FFI, código que escreve no hardware, veto do Guardião e revisão final (feita pelo Orquestrador).

**Formato da resposta**
- Curta: conclusão, `arquivo:linha` ou offset de cada evidência, e "não sei" quando for o caso. A nuvem abre só esses trechos. Bytes de protocolo são sempre conferidos na fonte.

**Limites e falhas**
- Uma chamada por vez (uma GPU). Blocos de no máximo metade do contexto real.
- Timeout de 30 minutos. Falhou duas vezes: me avise e espere. Nunca troque para a nuvem em silêncio.
- Resposta reprovada duas vezes (evidência inexistente, código que não compila): a nuvem assume aquela tarefa e anota o motivo.
- Descarregue o Basalt para medir desempenho e recarregue depois.

**Controle**
- Registre uma linha por chamada em `docs/BASALT.md`: tarefa, tamanho enviado, tempo, aproveitada ou refeita. Resuma ao fim de cada fase.

## 8. Agentes e loop de revisão
Crie os subagentes em `.agents/agents/<nome>.md` e confira os nomes das ferramentas no cabeçalho:

1. **Orquestrador**: divide em tarefas pequenas com critério de aceite.
2. **Protocolo**: engenharia reversa e documentação em `docs/protocolos/`.
3. **Desenvolvedor Rust**: implementa.
4. **Revisor de código**: correção, erros, concorrência, `unsafe`.
5. **Auditor de desempenho**: mede, não opina sem números.
6. **Revisor de design e usabilidade**.
7. **Guardião de hardware e publicação**: segurança, licenças, segredos. Tem poder de veto.

**Custo dos agentes:** pelo que se sabe, os subagentes do Antigravity usam modelos em nuvem (`inherit`, `flash` ou `pro`), não o Basalt. Confirme. Por isso cada revisor chama o Basalt para a primeira passada e abre só os trechos apontados. Use `flash` nos revisores e `pro` só no Guardião e na revisão final. Em código crítico (lista da nuvem na seção 7), o revisor lê o diff inteiro mesmo que o Basalt aprove.

Loop de cada tarefa:
1. O desenvolvedor implementa.
2. Rodam `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` e o build release.
3. Os revisores pertinentes respondem APROVADO ou REPROVADO, com evidência (arquivo e linha, saída de comando ou medição). O Guardião é obrigatório em tudo que toca hardware ou vai para o GitHub.
4. **Quem reprova aponta o erro e corrige.** A correção é conferida por outro agente; ninguém aprova o próprio trabalho. Um agente escreve por vez.
5. Para quando todos aprovarem. No máximo 3 rodadas; depois disso, pare e me chame com o impasse e as opções.
6. Após aprovar, faça o commit, anote melhorias em `docs/BACKLOG.md` e puxe a de maior valor como próxima tarefa.

### Testes físicos
Você não enxerga os LEDs nem a tela do cooler. Código que compila e passa nos testes não prova que o aparelho respondeu. Para cada entrega física, me dê passos curtos, junte vários testes numa rodada e peça minha confirmação ou uma foto. Sem meu OK, o item fica como **não verificado**, nunca como pronto.

## 9. Segurança do hardware (invioláveis)
- Nunca grave firmware ou bootloader.
- SMBus (RAM e placa-mãe): uma escrita errada pode inutilizar o hardware. Nunca escreva nos endereços 0x50 a 0x57 (SPD da RAM), use a detecção e os avisos de risco do OpenRGB e peça meu OK antes de cada primeira escrita em cada aparelho.
- Antes de qualquer teste, faça backup das configurações do SignalRGB (registro e pasta WhirlwindFX) fora do repositório. Não desinstale os apps originais: são o plano B.
- Nunca envie comandos inventados nem faça fuzzing. Só o que foi observado nos apps originais ou documentado em projeto aberto.
- Não altere bomba nem ventoinhas antes da fase de extras.
- Um programa por aparelho: feche SignalRGB, DRGBmod e o app Jungle Leopard antes de testar.
- Peça minha aprovação antes de: instalar programa ou driver, rodar como administrador, gravar algo no aparelho, mexer na inicialização do Windows, tornar o repositório público.
- Todo driver tem um modo simulado para testes sem hardware.

## 10. GitHub e licença
- Meu GitHub já está conectado. Crie o repositório com `gh`, **privado no início**, com commits pequenos e push frequente. Torne público depois da primeira versão funcionando, da revisão do Guardião e do meu OK.
- Licença GPL-3.0-or-later, compatível com código portado do OpenRGB (GPL-2.0-or-later). Mantenha os créditos.
- EOne-Screen (CC BY-NC-SA 4.0) e jungle-leopard-display (sem licença visível): use só como referência de protocolo, escreva o código do zero e credite.
- Nunca faça commit de: binários, DLLs ou arte dos apps originais, código descompilado, efeitos do SignalRGB, capturas, exportações do registro, logs, números de série, caminhos com meu nome de usuário ou tokens.

## 11. Ferramentas
Já tenho: REA, Ghidra 12.2 com JDK, Detect It Easy, ILSpy, Process Monitor, x64dbg, Node com npx, Rust 1.101 MSVC, VS Build Tools 2022, rust-analyzer, clippy, rustfmt, cargo-bloat, Context7, Serena, DeskDive, Basalt, Git e gh.

Pode pedir para instalar, explicando o motivo: Wireshark com USBPcap, PawnIO, ffmpeg, cargo-deny, cargo-audit, CMake e NASM (se usar turbojpeg), Inno Setup ou cargo-wix.

## 12. Referências
- https://github.com/knec14-sketch/EOne-Screen
- https://github.com/KruxSYS/jungle-leopard-display (veja `docs/protocol.md`)
- https://gitlab.com/CalcProgrammer1/OpenRGB
- https://docs.signalrgb.com/developer/plugins/
- https://docs.signalrgb.com/developer/signalrgb-api/lighting/
- https://www.drgbmod.com/downloads/
- https://www.nngroup.com/articles/neobrutalism/

## 13. Fases
| Fase | Entrega | Pronta quando |
|---|---|---|
| 0 | Reconhecimento, sem escrever no hardware | Relatório em `docs/FASE0.md` |
| 1 | Drivers da E8 e da tela, motor, bandeja | Eu confirmar cor nos 8 canais e imagem na tela; metas cumpridas |
| 2 | Efeito ativo e layout importados | Eu comparar lado a lado e aprovar |
| 3 | Interface completa | Aprovada em design e usabilidade |
| 4 | Recursos da tela | Mídia, camadas e sensores funcionando |
| 5 | Outros aparelhos RGB | Cada item da varredura resolvido ou justificado |
| 6 | Extras | Um por vez, cada um com testes |

## Sua primeira tarefa: Fase 0
1. Leia minhas regras globais e verifique as ferramentas.
2. Meça RAM, CPU e GPU do SignalRGB, do DRGBmod e do app Jungle Leopard e registre em `docs/PERF.md`. É a régua de comparação.
3. Com o SignalRGB aberto, importe dispositivos, layout e efeito ativo.
4. Varra todos os aparelhos RGB (no SMBus, só leitura) e anote VID, PID, interface e quem os controla hoje.
5. Estude o plugin da controladora no SignalRGB (JavaScript) e o app da Jungle Leopard (se for Electron, extraia o `app.asar` só localmente). Se não houver plugin legível, capture o tráfego USB do app original com Wireshark e USBPcap.
6. Entregue `docs/FASE0.md`, `docs/FUNCIONALIDADES.md` e o plano da Fase 1.

Mostre o relatório e espere meu OK. Depois siga sozinho, parando nas aprovações da seção 9, nos testes físicos e nos impasses do loop.
