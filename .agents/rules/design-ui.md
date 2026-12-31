# Design e Usabilidade — RGB CtrlDeck

Referências: Nielsen Norman Group (neobrutalism), 10 heurísticas de Nielsen, *The Windows Interface Guidelines for Software Design* (Microsoft, 1995) e WCAG 2.2 AA.

## Paleta
- Janelas: cinza `#C0C0C0`
- Bordas, texto e sombras: preto `#000000`
- Conteúdo: branco `#FFFFFF`
- Barra de título e seleção: marinho `#000080`
- Ação principal: amarelo `#FFD400`
- Alerta: magenta `#FF3EA5`

## Formas e Tipografia
- Cantos retos (0 px radius), borda preta de 3 px, sombra dura deslocada 4 px sem desfoque.
- Bisel estilo Windows 95 em botões (afunda ao clicar).
- Grade de 8 px.
- Fontes OFL: **Pixelify Sans** (títulos) e **IBM Plex Sans** (texto). Nunca embutir fontes da Microsoft.

## Estrutura da Janela
- Barra de título, menu, árvore de dispositivos à esquerda, prévia ao centro, propriedades à direita, barra de status exibindo consumo de CPU/RAM do próprio app.
- Elemento marcante: **prévia ao vivo**, com cada aparelho como bloco grosso acendendo nas cores reais. O restante fica discreto.

## Acessibilidade e Usabilidade
- Contraste mínimo 4,5:1 (WCAG 2.2 AA).
- Alvos de clique ≥ 24×24 px.
- Navegação completa por teclado com foco visível.
- Suporte a escala de DPI (tela 2560×1440).
- Mensagens de erro claras explicando **como resolver**.
- Mesma terminologia para a mesma ação em toda a UI.
- **Obrigatório**: criar e revisar um protótipo da tela principal com o agente de design antes de programar a interface final.
