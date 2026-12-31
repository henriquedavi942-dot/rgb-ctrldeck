# RGB CtrlDeck — Regras Permanentes do Projeto

Responda sempre em **português do Brasil (pt-BR)**. Regras globais do usuário (`<RULE[user_global]>`) vencem em caso de conflito; se envolver segurança do hardware ou publicação, pergunte antes.

Detalhes completos estão em `.agents/rules/` (`arquitetura.md`, `design-ui.md`, `seguranca-hardware.md`, `agentes-revisao.md`, `licencas-publicacao.md`) e os subagentes em `.agents/agents/`.

## Objetivo e Arquitetura (resumo)
App único em Rust para Windows 11 que substitui SignalRGB, DRGBmod e Jungle Leopard Display, com mínimo uso de CPU, RAM e GPU.
- Cargo workspace: `core`, `devices`, `sensors`, `import`, `engine`, `ui`, `cli`.
- `engine`: processo sem janela com bandeja do sistema.
- `ui`: executável separado em `egui` (sem WebView); fechar encerra só a UI.
- IPC via named pipe restrito ao usuário atual.
- GPU via NVML; temperatura de CPU via ajudante mínimo elevado com PawnIO (opcional, sem .NET, sem plugins).
- Threads simples se bastarem; evitar runtime assíncrono desnecessário.

## Metas de Desempenho (build release, Basalt descarregado)
| Cenário (UI fechada) | RAM | CPU total | GPU |
|---|---|---|---|
| Cor fixa e tela estática | < 30 MB | < 0,3% | ~0% |
| Efeito animado e tela 30 fps | < 80 MB | < 2% | ~0% |
| Ambiente de tela | < 120 MB | < 3% | mínima |

UI aberta: até +100 MB. Binários somados: até 20 MB. Só redesenhar/reenviar o que mudou. Registrar em `docs/PERF.md`.

## Economia de tokens: Basalt primeiro (regra permanente)

Use o Basalt como você já sabe usar (`basalt_delegate.py` em `http://127.0.0.1:8080`, modelo `muse-glimmer`, `max-context: 16384`). Passe a ele os **caminhos** dos arquivos: se o modelo em nuvem ler o conteúdo antes de repassar, não há economia.

**Obrigatório passar pelo Basalt antes de a nuvem ler**
- Arquivo com mais de 300 linhas ou saída de comando com mais de 100 linhas.
- Dumps, strings, logs, capturas em texto e saída do Ghidra (filtre antes com `Select-String`/`rg`).
- Primeira passada de toda revisão de código.
- Rascunhos de testes, documentação e mensagens de commit.

**Fica na nuvem**
- Arquitetura, decisões de protocolo, `unsafe`/FFI, código que escreve no hardware, veto do Guardião e revisão final (feita pelo Orquestrador).

**Formato da resposta**
- Curta: conclusão, `arquivo:linha` ou offset de cada evidência, e "não sei" quando for o caso. A nuvem abre só esses trechos. Bytes de protocolo são sempre conferidos na fonte.

**Limites e falhas**
- Uma chamada por vez (uma GPU). Blocos de no máximo metade do contexto real (<= 20 KB / ~6k–8k tokens para contexto de 16384).
- Timeout de 30 minutos. Falhou duas vezes: avise o usuário e espere. Nunca troque para a nuvem em silêncio.
- Resposta reprovada duas vezes (evidência inexistente, código que não compila): a nuvem assume aquela tarefa e anota o motivo.
- Descarregue o Basalt para medir desempenho e recarregue depois.

**Controle**
- Registre uma linha por chamada em `docs/BASALT.md`: tarefa, tamanho enviado, tempo, aproveitada ou refeita. Resuma ao fim de cada fase.

## Segurança do Hardware (Invioláveis)
1. Nunca grave firmware ou bootloader.
2. SMBus: nunca escreva nos endereços `0x50`–`0x57` (SPD da RAM). Use detecção/avisos do OpenRGB e peça OK antes da primeira escrita em cada aparelho.
3. Mantenha backups do SignalRGB fora do repositório; nunca desinstale os apps originais.
4. Nunca envie comandos inventados nem faça fuzzing: apenas o observado nos apps originais ou documentado em projeto aberto.
5. Não altere bomba nem ventoinhas antes da fase de extras.
6. Um programa por aparelho (fechar SignalRGB, DRGBmod e Jungle Leopard antes de testar).
7. Peça aprovação antes de: instalar programa/driver, rodar como administrador, gravar no aparelho, alterar inicialização do Windows, tornar o repo público.
8. Todo driver deve ter modo simulado para testes sem hardware.

## Loop de Revisão e Testes Físicos
1. Desenvolvedor implementa.
2. Rodar `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` e build release.
3. Revisores pertinentes respondem `APROVADO` ou `REPROVADO` com evidência. Guardião (`pro`) é obrigatório em tudo que toca hardware ou vai para o GitHub.
4. Quem reprova aponta o erro e corrige; outro agente confere (ninguém aprova o próprio trabalho). Um agente escreve por vez.
5. Máximo 3 rodadas; se travar, pare e chame o usuário.
6. Após aprovação: commit, anotar melhorias em `docs/BACKLOG.md` e puxar a próxima tarefa.
- **Testes físicos**: sem confirmação do usuário (ou foto), o item fica como **não verificado**, nunca pronto.

## GitHub, Licença e Privacidade
- Repo privado no início (`GPL-3.0-or-later`). OpenRGB: GPL-2.0-or-later (manter créditos).
- EOne-Screen (CC BY-NC-SA 4.0) e jungle-leopard-display: apenas referência de protocolo; código escrito do zero e creditado.
- **Proibido commitar**: binários, DLLs, arte dos apps originais, código descompilado, efeitos do SignalRGB, capturas, `.reg`, `.log`, `.asar`, números de série, caminhos com nome de usuário do Windows ou tokens.
