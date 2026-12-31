# Agentes e Loop de Revisão — RGB CtrlDeck

Subagentes do Antigravity usam modelos em nuvem (`inherit`, `flash`, `pro`), **não** o Basalt diretamente. Por isso cada revisor deve delegar a primeira passada ao Basalt (`basalt_delegate.py`) e abrir na nuvem apenas os trechos apontados (`arquivo:linha`), exceto em código crítico (arquitetura, protocolos, `unsafe`/FFI, escrita em hardware, veto do Guardião e revisão final), onde o revisor lê o diff inteiro.

## Modelos por Papel
- Revisores (`revisor-codigo`, `auditor-desempenho`, `revisor-design`): `flash`.
- Guardião (`guardiao`) e revisão final do Orquestrador: `pro`.
- Desenvolvimento e protocolo: `inherit` (ou conforme complexidade).

## Loop de Cada Tarefa
1. Desenvolvedor implementa.
2. Executa `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` e `cargo build --release`.
3. Revisores pertinentes respondem `APROVADO` ou `REPROVADO` com evidência concreta (`arquivo:linha`, saída de comando ou medição). Guardião é obrigatório em tudo que toca hardware ou vai para o GitHub.
4. Quem reprova aponta o erro e corrige. A correção é conferida por outro agente; ninguém aprova o próprio trabalho. Um agente escreve por vez.
5. Para quando todos aprovarem. Máximo de 3 rodadas; depois disso, parar e chamar o usuário com o impasse e opções.
6. Após aprovação: commit pequeno, registrar melhorias em `docs/BACKLOG.md` e puxar a próxima tarefa de maior valor.

## Testes Físicos
O agente não enxerga os LEDs nem a tela do water cooler. Para cada entrega física: fornecer passos curtos, agrupar vários testes numa mesma rodada e pedir confirmação ou foto do usuário. Sem o OK do usuário, o item permanece como **não verificado**, nunca pronto.
