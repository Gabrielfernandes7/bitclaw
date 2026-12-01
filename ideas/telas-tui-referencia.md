# Telas de referência da TUI (ideias de design)

Cinco telas em SVG sugeridas pelo DeepSeek, guardadas para aplicar depois. Nada aqui está implementado.

## Antes de aplicar

- **O mascote destas telas é o do projeto.** Os SVGs 1, 3 e 5 desenham a grade de `assets/brickbot-crab.svg` (10 × 6 pixels, 3 linhas de texto com meios-blocos, uma cor, olhos como buraco). A fonte única continua sendo o arquivo em `assets/`; se ele mudar, refazer o desenho aqui.
- **Técnicas de caractere já avaliadas.** Quadrantes, braille e sextantes foram comparados em `docs/identidade/ARTE-TERMINAL.md` (seção 1): ficam pequenos demais, pontilhados ou ausentes no Menlo. Meios-blocos `▀ ▄ █` continuam sendo a escolha.
- **Cabeçalho responsivo.** Terminal com 80 colunas ou mais: mascote (10 colunas) ao lado dos metadados, com a altura exata de 3 linhas. Menos que isso: o mascote some inteiro, nunca cortado, e o cabeçalho vira uma linha só (tela 6).
- **Várias coisas das telas não existem no BrickBot hoje.** Conferir antes de copiar. Pelo `AGENTS.md`, já existem o modo Plan (`--plan`, `/plan`), `/undo`, `/memory`, a paleta `ctrl+k`, a prévia de diff por palavra (`ctrl+n`/`ctrl+p` entre blocos) e `run_script`/`run_command`. Parecem novos, e nenhum está no `AGENTS.md`: lista de etapas com aprovação do plano (tela 1), diff lado a lado (tela 2), saída de comando em tempo real com `ctrl+b` para segundo plano (tela 3), `/compact`, `/sandbox`, `/thinking` e `BRICKBOT.md` (tela 4), sub-agentes e workers (tela 5).
- **Os números das telas são inventados**: contagem de tokens, tempos, `142 tok/s`, `v0.4.2`, "economiza ~65%" e a lista de modelos. Usar dados reais.
- **Regras de arte de terminal** do projeto: `docs/identidade/ARTE-TERMINAL.md` (uma cor por desenho, só caracteres de largura 1).
- **Identidade**: fundo `#181818` e amarelo `#FFCC00`.

## Resumo do que cada tela propõe

| # | Tela | Ideia central |
| :--- | :--- | :--- |
| 1 | Planejamento e lista de tarefas | O agente mostra um plano em etapas verificáveis e só executa depois de `Enter`. Badge `PLAN` em azul. |
| 2 | Diff lado a lado | `[d]` antes de aprovar uma edição abre original e proposta em duas colunas. Teclas `a`, `A`, `r`, `u` e `n`/`p`. |
| 3 | Execução de comando | Caixa isolada com a saída em tempo real, tempo decorrido, `Ctrl+B` para segundo plano e raciocínio do modelo recolhido. |
| 4 | Paleta e troca de modelo | Modal central com os modelos locais e os comandos do agente. |
| 5 | Sub-agentes e tarefas em paralelo | Painel lateral com o status de cada worker e uma síntese parcial do orquestrador. |
| 6 | Cabeçalho em terminal estreito | Menos de 80 colunas: sem mascote, nome, projeto e modelo em linhas curtas. |

Cores por modo no badge inferior: `NORMAL` cinza claro, `PLAN` azul `#38bdf8`, `EXECUTANDO` e `DIFF VIEW` amarelo `#FFCC00`, `ORCHESTRATOR` lilás `#c084fc`.

Mapeamento sugerido para `ratatui`: `Layout` horizontal e vertical, `Block` com bordas simples, `Paragraph`, `List` (na paleta) e `Clear` para os modais.

---

## 1. Planejamento e lista de tarefas

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 800" width="1280" height="800" font-family="&#39;SF Mono&#39;, Menlo, Monaco, monospace">
  <title>BrickBot TUI — 01. Modo Planejamento (Plan &amp; Tasks)</title>
  <rect width="1280" height="800" rx="10" fill="#181818" />
  <rect x="0" y="0" width="1280" height="28" rx="10" fill="#262626" />
  <rect x="0" y="18" width="1280" height="10" fill="#262626" />
  <circle cx="18" cy="14" r="5.5" fill="#ff5f57" /><circle cx="36" cy="14" r="5.5" fill="#febc2e" /><circle cx="54" cy="14" r="5.5" fill="#28c840" />
  <text x="640" y="18" fill="#8e8e8e" font-size="12" text-anchor="middle">brickbot — ClawBit — Plan Mode</text>

  <g transform="translate(18 42)" fill="#FFCC00">
    <rect x="0" y="0" width="10" height="9" /><rect x="10" y="0" width="10" height="9" /><rect x="30" y="0" width="10" height="9" /><rect x="60" y="0" width="10" height="9" /><rect x="80" y="0" width="10" height="9" /><rect x="90" y="0" width="10" height="9" /><rect x="0" y="9" width="10" height="9" /><rect x="10" y="9" width="10" height="9" /><rect x="20" y="9" width="10" height="9" /><rect x="30" y="9" width="10" height="9" /><rect x="40" y="9" width="10" height="9" /><rect x="50" y="9" width="10" height="9" /><rect x="60" y="9" width="10" height="9" /><rect x="70" y="9" width="10" height="9" /><rect x="80" y="9" width="10" height="9" /><rect x="90" y="9" width="10" height="9" /><rect x="0" y="18" width="10" height="9" /><rect x="10" y="18" width="10" height="9" /><rect x="30" y="18" width="10" height="9" /><rect x="40" y="18" width="10" height="9" /><rect x="50" y="18" width="10" height="9" /><rect x="60" y="18" width="10" height="9" /><rect x="80" y="18" width="10" height="9" /><rect x="90" y="18" width="10" height="9" /><rect x="0" y="27" width="10" height="9" /><rect x="10" y="27" width="10" height="9" /><rect x="20" y="27" width="10" height="9" /><rect x="30" y="27" width="10" height="9" /><rect x="40" y="27" width="10" height="9" /><rect x="50" y="27" width="10" height="9" /><rect x="60" y="27" width="10" height="9" /><rect x="70" y="27" width="10" height="9" /><rect x="80" y="27" width="10" height="9" /><rect x="90" y="27" width="10" height="9" /><rect x="20" y="36" width="10" height="9" /><rect x="30" y="36" width="10" height="9" /><rect x="40" y="36" width="10" height="9" /><rect x="50" y="36" width="10" height="9" /><rect x="60" y="36" width="10" height="9" /><rect x="70" y="36" width="10" height="9" /><rect x="10" y="45" width="10" height="9" /><rect x="30" y="45" width="10" height="9" /><rect x="60" y="45" width="10" height="9" /><rect x="80" y="45" width="10" height="9" />
  </g>
  <text x="134" y="56" fill="#FFCC00" font-size="14" font-weight="700">BrickBot <tspan fill="#38bdf8" font-size="11.5">[PLAN MODE]</tspan></text>
  <text x="134" y="74" fill="#e5e5e5" font-size="12.5">Projeto (ClawBit) <tspan fill="#7a7a7a">~/Documents/Pessoal/ClawBit</tspan></text>
  <text x="134" y="92" fill="#8e8e8e" font-size="12">nemotron-3-nano:4b-mlx · Ollama · sandbox: read-only</text>
  <line x1="18" y1="110" x2="1262" y2="110" stroke="#282828" />

  <text x="18" y="138" fill="#FFCC00" font-size="13" font-weight="700">❯ <tspan fill="#e5e5e5" font-weight="400">Implemente suporte a histórico persistente em Markdown (.brickbot/history.md) com busca fuzzy.</tspan></text>

  <text x="18" y="170" fill="#4ade80" font-size="12.5">✓ <tspan fill="#a3a3a3">find_files</tspan> <tspan fill="#7a7a7a">src/**/*.rs (14 arquivos mapeados)</tspan></text>
  <text x="18" y="192" fill="#4ade80" font-size="12.5">✓ <tspan fill="#a3a3a3">read_file</tspan> <tspan fill="#7a7a7a">src/memory/mod.rs, src/app/state.rs</tspan></text>

  <rect x="18" y="212" width="1244" height="330" rx="6" fill="#1e2229" stroke="#38bdf8" stroke-width="1" />
  <rect x="18" y="212" width="1244" height="32" rx="6" fill="#232a34" />
  <text x="34" y="233" fill="#38bdf8" font-size="12.5" font-weight="700">◈ PLANO DE EXECUÇÃO · 4 ETAPAS PROPOSTAS</text>
  <text x="1246" y="233" fill="#8e8e8e" font-size="11.5" text-anchor="end">nenhum arquivo alterado ainda</text>

  <text x="34" y="268" fill="#e5e5e5" font-size="12.5" font-weight="700">1. [Criar] src/memory/markdown_store.rs</text>
  <text x="56" y="288" fill="#a3a3a3" font-size="12">Serializar turnos (timestamp, role, tool_calls) em blocos YAML/Markdown append-only.</text>

  <text x="34" y="320" fill="#e5e5e5" font-size="12.5" font-weight="700">2. [Editar] src/app/state.rs <tspan fill="#4ade80">+28</tspan> <tspan fill="#f87171">−4</tspan></text>
  <text x="56" y="340" fill="#a3a3a3" font-size="12">Carregar sessões anteriores no boot e expor índice em memória para o comando /history.</text>

  <text x="34" y="372" fill="#e5e5e5" font-size="12.5" font-weight="700">3. [Editar] src/app/tui/palette.rs <tspan fill="#4ade80">+42</tspan> <tspan fill="#f87171">−0</tspan></text>
  <text x="56" y="392" fill="#a3a3a3" font-size="12">Adicionar filtro incremental (fuzzy match) no modal Ctrl+R para restaurar prompts passados.</text>

  <text x="34" y="424" fill="#e5e5e5" font-size="12.5" font-weight="700">4. [Verificar] cargo test memory::tests</text>
  <text x="56" y="444" fill="#a3a3a3" font-size="12">Rodar testes unitários de parsing de Markdown e truncamento de contexto.</text>

  <line x1="34" y1="472" x2="1246" y2="472" stroke="#2f3846" />
  <text x="34" y="502" fill="#FFCC00" font-size="12.5" font-weight="700">[Enter] <tspan fill="#e5e5e5" font-weight="400">Aprovar plano e executar</tspan>    <tspan fill="#38bdf8">[e]</tspan> <tspan fill="#e5e5e5" font-weight="400">Editar etapas</tspan>    <tspan fill="#f87171">[Esc]</tspan> <tspan fill="#e5e5e5" font-weight="400">Voltar ao chat</tspan></text>
  <text x="34" y="524" fill="#7a7a7a" font-size="11.5">Dica: Você também pode digitar instruções abaixo para refinar apenas a etapa 2 ou 3.</text>

  <line x1="0" y1="730" x2="1280" y2="730" stroke="#303030" />
  <rect x="0" y="731" width="1280" height="36" fill="#1c1c1c" />
  <text x="14" y="753" fill="#38bdf8" font-size="13.5" font-weight="700">❯</text>
  <text x="34" y="753" fill="#7a7a7a" font-size="13">Refinar plano (ex: "use serde_yaml no frontmatter") ou pressione Enter…</text>

  <line x1="0" y1="767" x2="1280" y2="767" stroke="#303030" />
  <rect x="0" y="768" width="1280" height="32" rx="10" fill="#141414" />
  <rect x="8" y="774" width="68" height="20" rx="3" fill="#38bdf8" />
  <text x="42" y="788" fill="#141414" font-size="11.5" font-weight="700" text-anchor="middle">PLAN</text>
  <text x="88" y="788" fill="#a3a3a3" font-size="12">nemotron-3-nano:4b-mlx · ctx <tspan fill="#4ade80">▰▰</tspan><tspan fill="#3a3a3a">▱▱▱▱▱▱</tspan> <tspan fill="#4ade80">22%</tspan> <tspan fill="#7a7a7a">(7210/32768)</tspan></text>
  <text x="1268" y="788" fill="#7a7a7a" font-size="12" text-anchor="end"><tspan fill="#b8b8b8">shift+tab</tspan> alternar modo (Normal / Plan / Auto-Accept)</text>
</svg>
```

---

## 2. Inspeção de diff lado a lado

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 800" width="1280" height="800" font-family="&#39;SF Mono&#39;, Menlo, Monaco, monospace">
  <title>BrickBot TUI — 02. Inspeção de Diff (edit_file)</title>
  <rect width="1280" height="800" rx="10" fill="#181818" />
  <rect x="0" y="0" width="1280" height="28" rx="10" fill="#262626" />
  <rect x="0" y="18" width="1280" height="10" fill="#262626" />
  <circle cx="18" cy="14" r="5.5" fill="#ff5f57" /><circle cx="36" cy="14" r="5.5" fill="#febc2e" /><circle cx="54" cy="14" r="5.5" fill="#28c840" />
  <text x="640" y="18" fill="#8e8e8e" font-size="12" text-anchor="middle">brickbot — Diff Review — src/app/tui/brand.rs</text>

  <rect x="18" y="42" width="1244" height="36" rx="5" fill="#222018" stroke="#42391d" />
  <text x="32" y="64" fill="#FFCC00" font-size="13" font-weight="700">● REVISÃO DE DIFF <tspan fill="#e5e5e5" font-weight="400">src/app/tui/brand.rs</tspan> <tspan fill="#4ade80">+7</tspan> <tspan fill="#f87171">−5</tspan></text>
  <text x="1246" y="64" fill="#8e8e8e" font-size="12" text-anchor="end">Hunk 1/1 · linhas 42–58</text>

  <rect x="18" y="88" width="618" height="26" fill="#241b1b" />
  <text x="30" y="105" fill="#f87171" font-size="11.5" font-weight="700">− ORIGINAL (src/app/tui/brand.rs)</text>
  <rect x="644" y="88" width="618" height="26" fill="#19261d" />
  <text x="656" y="105" fill="#4ade80" font-size="11.5" font-weight="700">+ PROPOSTO (BrickBot)</text>

  <rect x="18" y="114" width="618" height="540" fill="#1c1c1c" stroke="#2c2c2c" />
  <text x="28" y="140" fill="#666666" font-size="12">42 │ <tspan fill="#a3a3a3">pub fn render_mascot(area: Rect) -&gt; Vec&lt;Line&lt;'static&gt;&gt; {</tspan></text>
  <text x="28" y="164" fill="#666666" font-size="12">43 │ <tspan fill="#a3a3a3">    let style = Style::default().fg(Color::Rgb(255, 204, 0));</tspan></text>
  <rect x="19" y="174" width="616" height="24" fill="#331c1c" />
  <text x="28" y="190" fill="#f87171" font-size="12">44 −     MASCOT_RAW</text>
  <rect x="19" y="198" width="616" height="24" fill="#331c1c" />
  <text x="28" y="214" fill="#f87171" font-size="12">45 −         .lines()</text>
  <rect x="19" y="222" width="616" height="24" fill="#331c1c" />
  <text x="28" y="238" fill="#f87171" font-size="12">46 −         .map(|l| Line::from(Span::styled(l, style)))</text>
  <rect x="19" y="246" width="616" height="24" fill="#331c1c" />
  <text x="28" y="262" fill="#f87171" font-size="12">47 −         .collect()</text>
  <text x="28" y="286" fill="#666666" font-size="12">48 │ <tspan fill="#a3a3a3">}</tspan></text>

  <rect x="644" y="114" width="618" height="540" fill="#1c1c1c" stroke="#2c2c2c" />
  <text x="654" y="140" fill="#666666" font-size="12">42 │ <tspan fill="#a3a3a3">pub fn render_mascot(area: Rect) -&gt; Vec&lt;Line&lt;'static&gt;&gt; {</tspan></text>
  <text x="654" y="164" fill="#666666" font-size="12">43 │ <tspan fill="#a3a3a3">    let style = Style::default().fg(Color::Rgb(255, 204, 0));</tspan></text>
  <rect x="645" y="174" width="616" height="24" fill="#193322" />
  <text x="654" y="190" fill="#4ade80" font-size="12">44 +     if area.width &lt; 10 {</text>
  <rect x="645" y="198" width="616" height="24" fill="#193322" />
  <text x="654" y="214" fill="#4ade80" font-size="12">45 +         return Vec::new(); // evita soft-wrap no macOS</text>
  <rect x="645" y="222" width="616" height="24" fill="#193322" />
  <text x="654" y="238" fill="#4ade80" font-size="12">46 +     }</text>
  <rect x="645" y="246" width="616" height="24" fill="#193322" />
  <text x="654" y="262" fill="#4ade80" font-size="12">47 +     render_half_blocks(&amp;MASCOT_GRID, area.width)</text>
  <rect x="645" y="270" width="616" height="24" fill="#193322" />
  <text x="654" y="286" fill="#4ade80" font-size="12">48 +         .into_iter()</text>
  <rect x="645" y="294" width="616" height="24" fill="#193322" />
  <text x="654" y="310" fill="#4ade80" font-size="12">49 +         .map(|row| Line::from(Span::styled(row, style)))</text>
  <rect x="645" y="318" width="616" height="24" fill="#193322" />
  <text x="654" y="334" fill="#4ade80" font-size="12">50 +         .collect()</text>
  <text x="654" y="358" fill="#666666" font-size="12">51 │ <tspan fill="#a3a3a3">}</tspan></text>

  <rect x="18" y="668" width="1244" height="44" rx="5" fill="#222222" stroke="#333333" />
  <text x="34" y="695" fill="#e5e5e5" font-size="12.5">
    <tspan fill="#4ade80" font-weight="700">[a]</tspan> Aplicar edição   
    <tspan fill="#FFCC00" font-weight="700">[A]</tspan> Aprovar todas desta sessão   
    <tspan fill="#f87171" font-weight="700">[r]</tspan> Recusar   
    <tspan fill="#38bdf8" font-weight="700">[u]</tspan> Alternar Diff Unificado   
    <tspan fill="#a3a3a3" font-weight="700">[Esc]</tspan> Voltar
  </text>

  <line x1="0" y1="767" x2="1280" y2="767" stroke="#303030" />
  <rect x="0" y="768" width="1280" height="32" rx="10" fill="#141414" />
  <rect x="8" y="774" width="88" height="20" rx="3" fill="#FFCC00" />
  <text x="52" y="788" fill="#141414" font-size="11.5" font-weight="700" text-anchor="middle">DIFF VIEW</text>
  <text x="108" y="788" fill="#a3a3a3" font-size="12">↑/↓ rolar · n/p próximo hunk · sandbox: workspace-write</text>
</svg>
```

---

## 3. Execução de comando com saída em tempo real

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 800" width="1280" height="800" font-family="&#39;SF Mono&#39;, Menlo, Monaco, monospace">
  <title>BrickBot TUI — 03. Execução de Comando (run_script streaming)</title>
  <rect width="1280" height="800" rx="10" fill="#181818" />
  <rect x="0" y="0" width="1280" height="28" rx="10" fill="#262626" />
  <rect x="0" y="18" width="1280" height="10" fill="#262626" />
  <circle cx="18" cy="14" r="5.5" fill="#ff5f57" /><circle cx="36" cy="14" r="5.5" fill="#febc2e" /><circle cx="54" cy="14" r="5.5" fill="#28c840" />
  <text x="640" y="18" fill="#8e8e8e" font-size="12" text-anchor="middle">brickbot — ClawBit — Running cargo test</text>

  <g transform="translate(18 42)" fill="#FFCC00">
    <rect x="0" y="0" width="10" height="9" /><rect x="10" y="0" width="10" height="9" /><rect x="30" y="0" width="10" height="9" /><rect x="60" y="0" width="10" height="9" /><rect x="80" y="0" width="10" height="9" /><rect x="90" y="0" width="10" height="9" /><rect x="0" y="9" width="10" height="9" /><rect x="10" y="9" width="10" height="9" /><rect x="20" y="9" width="10" height="9" /><rect x="30" y="9" width="10" height="9" /><rect x="40" y="9" width="10" height="9" /><rect x="50" y="9" width="10" height="9" /><rect x="60" y="9" width="10" height="9" /><rect x="70" y="9" width="10" height="9" /><rect x="80" y="9" width="10" height="9" /><rect x="90" y="9" width="10" height="9" /><rect x="0" y="18" width="10" height="9" /><rect x="10" y="18" width="10" height="9" /><rect x="30" y="18" width="10" height="9" /><rect x="40" y="18" width="10" height="9" /><rect x="50" y="18" width="10" height="9" /><rect x="60" y="18" width="10" height="9" /><rect x="80" y="18" width="10" height="9" /><rect x="90" y="18" width="10" height="9" /><rect x="0" y="27" width="10" height="9" /><rect x="10" y="27" width="10" height="9" /><rect x="20" y="27" width="10" height="9" /><rect x="30" y="27" width="10" height="9" /><rect x="40" y="27" width="10" height="9" /><rect x="50" y="27" width="10" height="9" /><rect x="60" y="27" width="10" height="9" /><rect x="70" y="27" width="10" height="9" /><rect x="80" y="27" width="10" height="9" /><rect x="90" y="27" width="10" height="9" /><rect x="20" y="36" width="10" height="9" /><rect x="30" y="36" width="10" height="9" /><rect x="40" y="36" width="10" height="9" /><rect x="50" y="36" width="10" height="9" /><rect x="60" y="36" width="10" height="9" /><rect x="70" y="36" width="10" height="9" /><rect x="10" y="45" width="10" height="9" /><rect x="30" y="45" width="10" height="9" /><rect x="60" y="45" width="10" height="9" /><rect x="80" y="45" width="10" height="9" />
  </g>
  <text x="134" y="56" fill="#FFCC00" font-size="14" font-weight="700">BrickBot</text>
  <text x="134" y="74" fill="#e5e5e5" font-size="12.5">Projeto (ClawBit) <tspan fill="#7a7a7a">~/Documents/Pessoal/ClawBit</tspan></text>
  <text x="134" y="92" fill="#8e8e8e" font-size="12">qwen2.5-coder:3b · Ollama · 142 tok/s</text>
  <line x1="18" y1="110" x2="1262" y2="110" stroke="#282828" />

  <text x="18" y="140" fill="#4ade80" font-size="12.5">✓ <tspan fill="#a3a3a3">edit_file</tspan> <tspan fill="#7a7a7a">src/app/tui/brand.rs (+7 −5)</tspan></text>

  <rect x="18" y="158" width="1244" height="340" rx="6" fill="#121212" stroke="#333333" />
  <rect x="18" y="158" width="1244" height="32" rx="6" fill="#1e1e1e" />
  <text x="34" y="179" fill="#FFCC00" font-size="12.5" font-weight="700">⟳ run_script <tspan fill="#e5e5e5" font-weight="400">$ cargo test --lib tui::brand</tspan></text>
  <text x="1246" y="179" fill="#4ade80" font-size="11.5" text-anchor="end">executando · 1.8s · [Ctrl+B] background</text>

  <text x="34" y="214" fill="#8e8e8e" font-size="12">   Compiling brickbot v0.4.2 (/Users/gabrielfernandes/Documents/Pessoal/ClawBit)</text>
  <text x="34" y="236" fill="#8e8e8e" font-size="12">    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.24s</text>
  <text x="34" y="258" fill="#a3a3a3" font-size="12">     Running unittests src/lib.rs (target/debug/deps/brickbot-9a81f2c)</text>
  <text x="34" y="288" fill="#d4d4d4" font-size="12">running 4 tests</text>
  <text x="34" y="310" fill="#d4d4d4" font-size="12">test app::tui::brand::tests::mascot_half_blocks_dimensions ... <tspan fill="#4ade80" font-weight="700">ok</tspan></text>
  <text x="34" y="332" fill="#d4d4d4" font-size="12">test app::tui::brand::tests::hides_mascot_on_narrow_terminal ... <tspan fill="#4ade80" font-weight="700">ok</tspan></text>
  <text x="34" y="354" fill="#d4d4d4" font-size="12">test app::tui::brand::tests::no_trailing_spaces_prevent_wrap ... <tspan fill="#4ade80" font-weight="700">ok</tspan></text>
  <text x="34" y="376" fill="#d4d4d4" font-size="12">test app::tui::brand::tests::rgb_ffcc00_preserved ... <tspan fill="#4ade80" font-weight="700">ok</tspan></text>
  <text x="34" y="406" fill="#d4d4d4" font-size="12">test result: <tspan fill="#4ade80" font-weight="700">ok</tspan>. 4 passed; 0 failed; 0 ignored; 0 measured; 28 filtered out</text>

  <rect x="18" y="514" width="1244" height="32" rx="4" fill="#1e1e1e" stroke="#2a2a2a" />
  <text x="32" y="534" fill="#8e8e8e" font-size="12">▸ <tspan fill="#b8b8b8">Raciocínio do modelo</tspan> (0.9s · 184 tokens) <tspan fill="#666666">— pressione [t] para expandir</tspan></text>

  <line x1="0" y1="730" x2="1280" y2="730" stroke="#303030" />
  <rect x="0" y="731" width="1280" height="36" fill="#1c1c1c" />
  <text x="14" y="753" fill="#FFCC00" font-size="13.5" font-weight="700">❯</text>
  <text x="34" y="753" fill="#7a7a7a" font-size="13">Digite para enfileirar próxima instrução enquanto o agente termina…</text>

  <line x1="0" y1="767" x2="1280" y2="767" stroke="#303030" />
  <rect x="0" y="768" width="1280" height="32" rx="10" fill="#141414" />
  <rect x="8" y="774" width="96" height="20" rx="3" fill="#FFCC00" />
  <text x="56" y="788" fill="#141414" font-size="11.5" font-weight="700" text-anchor="middle">EXECUTANDO</text>
  <text x="116" y="788" fill="#a3a3a3" font-size="12">qwen2.5-coder:3b · ctx <tspan fill="#4ade80">▰▰▰</tspan><tspan fill="#3a3a3a">▱▱▱▱▱</tspan> <tspan fill="#4ade80">34%</tspan> <tspan fill="#7a7a7a">(11140/32768)</tspan></text>
  <text x="1268" y="788" fill="#7a7a7a" font-size="12" text-anchor="end"><tspan fill="#f87171">esc</tspan> interromper · <tspan fill="#b8b8b8">ctrl+b</tspan> segundo plano</text>
</svg>
```

---

## 4. Paleta de comandos e troca de modelo

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 800" width="1280" height="800" font-family="&#39;SF Mono&#39;, Menlo, Monaco, monospace">
  <title>BrickBot TUI — 04. Paleta de Comandos &amp; Modelos Locais (Ctrl+K)</title>
  <rect width="1280" height="800" rx="10" fill="#181818" />
  <rect x="0" y="0" width="1280" height="28" rx="10" fill="#262626" />
  <rect x="0" y="18" width="1280" height="10" fill="#262626" />
  <circle cx="18" cy="14" r="5.5" fill="#ff5f57" /><circle cx="36" cy="14" r="5.5" fill="#febc2e" /><circle cx="54" cy="14" r="5.5" fill="#28c840" />
  <text x="640" y="18" fill="#8e8e8e" font-size="12" text-anchor="middle">brickbot — ClawBit</text>

  <text x="134" y="56" fill="#8a7218" font-size="14" font-weight="700">BrickBot</text>
  <text x="134" y="74" fill="#666666" font-size="12.5">Projeto (ClawBit) ~/Documents/Pessoal/ClawBit</text>
  <line x1="18" y1="110" x2="1262" y2="110" stroke="#222222" />

  <rect x="260" y="140" width="760" height="460" rx="8" fill="#1e1e1e" stroke="#FFCC00" stroke-width="1.5" />

  <rect x="276" y="156" width="728" height="36" rx="5" fill="#141414" stroke="#383838" />
  <text x="292" y="179" fill="#FFCC00" font-size="13" font-weight="700">/ <tspan fill="#e5e5e5" font-weight="400">model</tspan><tspan fill="#FFCC00">▏</tspan></text>
  <text x="988" y="179" fill="#666666" font-size="11.5" text-anchor="end">Esc fecha</text>

  <text x="280" y="218" fill="#8e8e8e" font-size="11.5" font-weight="700">MODELOS LOCAIS (OLLAMA · APPLE M4 16GB)</text>

  <rect x="276" y="228" width="728" height="38" rx="4" fill="#2b2616" />
  <text x="292" y="252" fill="#FFCC00" font-size="13" font-weight="700">❯ nemotron-3-nano:4b-mlx <tspan fill="#4ade80" font-size="11.5">[ativo]</tspan></text>
  <text x="988" y="252" fill="#b8b8b8" font-size="11.5" text-anchor="end">4.0B · nvfp4 · 32k ctx · thinking</text>

  <text x="292" y="288" fill="#e5e5e5" font-size="13">  qwen2.5-coder:3b</text>
  <text x="988" y="288" fill="#7a7a7a" font-size="11.5" text-anchor="end">3.1B · Q4_K_M · 32k ctx · ultra-rápido</text>

  <line x1="276" y1="312" x2="1004" y2="312" stroke="#2d2d2d" />
  <text x="280" y="336" fill="#8e8e8e" font-size="11.5" font-weight="700">COMANDOS DO AGENTE &amp; MEMÓRIA</text>

  <text x="292" y="366" fill="#e5e5e5" font-size="12.5"><tspan fill="#FFCC00">/compact</tspan>   Resumir histórico atual e liberar tokens de contexto</text>
  <text x="988" y="366" fill="#666666" font-size="11.5" text-anchor="end">economiza ~65%</text>

  <text x="292" y="396" fill="#e5e5e5" font-size="12.5"><tspan fill="#FFCC00">/undo</tspan>      Reverter último edit_file (checkpoint #3)</text>
  <text x="988" y="396" fill="#666666" font-size="11.5" text-anchor="end">Ctrl+Z</text>

  <text x="292" y="426" fill="#e5e5e5" font-size="12.5"><tspan fill="#FFCC00">/sandbox</tspan>   Alternar permissão (read-only / workspace-write / full)</text>
  <text x="988" y="426" fill="#666666" font-size="11.5" text-anchor="end">workspace-write</text>

  <text x="292" y="456" fill="#e5e5e5" font-size="12.5"><tspan fill="#FFCC00">/memory</tspan>    Editar BRICKBOT.md e regras persistentes do projeto</text>
  <text x="988" y="456" fill="#666666" font-size="11.5" text-anchor="end">.brickbot/BRICKBOT.md</text>

  <text x="292" y="486" fill="#e5e5e5" font-size="12.5"><tspan fill="#FFCC00">/thinking</tspan>  Alternar raciocínio estendido (on / off)</text>
  <text x="988" y="486" fill="#666666" font-size="11.5" text-anchor="end">off</text>

  <line x1="276" y1="556" x2="1004" y2="556" stroke="#2d2d2d" />
  <text x="292" y="582" fill="#8e8e8e" font-size="11.5">↑/↓ navegar · Enter selecionar · Tab completar comando</text>

  <line x1="0" y1="767" x2="1280" y2="767" stroke="#303030" />
  <rect x="0" y="768" width="1280" height="32" rx="10" fill="#141414" />
  <rect x="8" y="774" width="88" height="20" rx="3" fill="#d4d4d4" />
  <text x="52" y="788" fill="#141414" font-size="11.5" font-weight="700" text-anchor="middle">COMMAND</text>
  <text x="108" y="788" fill="#7a7a7a" font-size="12">nemotron-3-nano:4b-mlx · ctx 14% (4427/32768)</text>
</svg>
```

---

## 5. Sub-agentes e tarefas em paralelo

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 800" width="1280" height="800" font-family="&#39;SF Mono&#39;, Menlo, Monaco, monospace">
  <title>BrickBot TUI — 05. Sub-Agentes &amp; Tarefas Paralelas</title>
  <rect width="1280" height="800" rx="10" fill="#181818" />
  <rect x="0" y="0" width="1280" height="28" rx="10" fill="#262626" />
  <rect x="0" y="18" width="1280" height="10" fill="#262626" />
  <circle cx="18" cy="14" r="5.5" fill="#ff5f57" /><circle cx="36" cy="14" r="5.5" fill="#febc2e" /><circle cx="54" cy="14" r="5.5" fill="#28c840" />
  <text x="640" y="18" fill="#8e8e8e" font-size="12" text-anchor="middle">brickbot — ClawBit — Multi-Agent Workspace</text>

  <g transform="translate(18 42)" fill="#FFCC00">
    <rect x="0" y="0" width="10" height="9" /><rect x="10" y="0" width="10" height="9" /><rect x="30" y="0" width="10" height="9" /><rect x="60" y="0" width="10" height="9" /><rect x="80" y="0" width="10" height="9" /><rect x="90" y="0" width="10" height="9" /><rect x="0" y="9" width="10" height="9" /><rect x="10" y="9" width="10" height="9" /><rect x="20" y="9" width="10" height="9" /><rect x="30" y="9" width="10" height="9" /><rect x="40" y="9" width="10" height="9" /><rect x="50" y="9" width="10" height="9" /><rect x="60" y="9" width="10" height="9" /><rect x="70" y="9" width="10" height="9" /><rect x="80" y="9" width="10" height="9" /><rect x="90" y="9" width="10" height="9" /><rect x="0" y="18" width="10" height="9" /><rect x="10" y="18" width="10" height="9" /><rect x="30" y="18" width="10" height="9" /><rect x="40" y="18" width="10" height="9" /><rect x="50" y="18" width="10" height="9" /><rect x="60" y="18" width="10" height="9" /><rect x="80" y="18" width="10" height="9" /><rect x="90" y="18" width="10" height="9" /><rect x="0" y="27" width="10" height="9" /><rect x="10" y="27" width="10" height="9" /><rect x="20" y="27" width="10" height="9" /><rect x="30" y="27" width="10" height="9" /><rect x="40" y="27" width="10" height="9" /><rect x="50" y="27" width="10" height="9" /><rect x="60" y="27" width="10" height="9" /><rect x="70" y="27" width="10" height="9" /><rect x="80" y="27" width="10" height="9" /><rect x="90" y="27" width="10" height="9" /><rect x="20" y="36" width="10" height="9" /><rect x="30" y="36" width="10" height="9" /><rect x="40" y="36" width="10" height="9" /><rect x="50" y="36" width="10" height="9" /><rect x="60" y="36" width="10" height="9" /><rect x="70" y="36" width="10" height="9" /><rect x="10" y="45" width="10" height="9" /><rect x="30" y="45" width="10" height="9" /><rect x="60" y="45" width="10" height="9" /><rect x="80" y="45" width="10" height="9" />
  </g>
  <text x="134" y="56" fill="#FFCC00" font-size="14" font-weight="700">BrickBot <tspan fill="#c084fc" font-size="11.5">[3 WORKERS ATIVOS]</tspan></text>
  <text x="134" y="74" fill="#e5e5e5" font-size="12.5">Projeto (ClawBit) <tspan fill="#7a7a7a">~/Documents/Pessoal/ClawBit</tspan></text>
  <text x="134" y="92" fill="#8e8e8e" font-size="12">orquestrador: nemotron-3-nano:4b-mlx · workers: qwen2.5-coder:3b</text>
  <line x1="18" y1="110" x2="1262" y2="110" stroke="#282828" />

  <text x="18" y="140" fill="#FFCC00" font-size="13" font-weight="700">❯ <tspan fill="#e5e5e5" font-weight="400">Audite o projeto inteiro: rode clippy, verifique vazamentos de contexto e gere o changelog.</tspan></text>

  <text x="18" y="176" fill="#c084fc" font-size="12.5">⚡ <tspan fill="#e5e5e5">Despachando 3 sub-agentes isolados com escopo mínimo de contexto…</tspan></text>

  <rect x="18" y="198" width="780" height="230" rx="6" fill="#1c1c1c" stroke="#2e2e2e" />
  <text x="34" y="224" fill="#FFCC00" font-size="12.5" font-weight="700">SÍNTESE PARCIAL DO ORQUESTRADOR</text>
  <text x="34" y="252" fill="#4ade80" font-size="12.5">✓ [worker-1 · lint] <tspan fill="#d4d4d4">cargo clippy passou com 0 warnings em src/.</tspan></text>
  <text x="34" y="280" fill="#4ade80" font-size="12.5">✓ [worker-2 · memory] <tspan fill="#d4d4d4">Trim automático de mensagens antigas validado em 32k tokens.</tspan></text>
  <text x="34" y="308" fill="#FFCC00" font-size="12.5">⟳ [worker-3 · git] <tspan fill="#a3a3a3">Agrupando últimos 12 commits em CHANGELOG.md…</tspan></text>

  <line x1="34" y1="334" x2="782" y2="334" stroke="#2a2a2a" />
  <text x="34" y="360" fill="#8e8e8e" font-size="12">Checkpoints criados: <tspan fill="#e5e5e5">3 snapshots locais</tspan> (use <tspan fill="#FFCC00">/undo</tspan> para restaurar qualquer etapa).</text>
  <text x="34" y="384" fill="#8e8e8e" font-size="12">Tokens economizados via sub-agentes: <tspan fill="#4ade80">~18.400 tok</tspan> fora da janela principal.</text>

  <rect x="816" y="128" width="446" height="584" rx="6" fill="#151515" stroke="#2d2d2d" />
  <rect x="816" y="128" width="446" height="32" rx="6" fill="#202020" />
  <text x="832" y="149" fill="#c084fc" font-size="12" font-weight="700">SUB-AGENTES &amp; BACKGROUND (3)</text>
  <text x="1246" y="149" fill="#666666" font-size="11" text-anchor="end">[Tab] focar</text>

  <rect x="830" y="174" width="418" height="86" rx="4" fill="#1b241e" stroke="#2c4233" />
  <text x="844" y="196" fill="#4ade80" font-size="12" font-weight="700">✓ worker-1 · clippy-check <tspan fill="#7a7a7a" font-weight="400">(2.1s)</tspan></text>
  <text x="844" y="216" fill="#a3a3a3" font-size="11.5">$ cargo clippy --all-targets</text>
  <text x="844" y="236" fill="#4ade80" font-size="11.5">exit code 0 · 0 warnings</text>

  <rect x="830" y="274" width="418" height="86" rx="4" fill="#1b241e" stroke="#2c4233" />
  <text x="844" y="296" fill="#4ade80" font-size="12" font-weight="700">✓ worker-2 · ctx-audit <tspan fill="#7a7a7a" font-weight="400">(3.4s)</tspan></text>
  <text x="844" y="316" fill="#a3a3a3" font-size="11.5">read_file src/llm/context.rs</text>
  <text x="844" y="336" fill="#4ade80" font-size="11.5">limite 32768 tok respeitado</text>

  <rect x="830" y="374" width="418" height="104" rx="4" fill="#242116" stroke="#52461d" />
  <text x="844" y="396" fill="#FFCC00" font-size="12" font-weight="700">⟳ worker-3 · changelog-gen <tspan fill="#8e8e8e" font-weight="400">(1.2s…)</tspan></text>
  <text x="844" y="416" fill="#d4d4d4" font-size="11.5">git log -n 12 --oneline</text>
  <text x="844" y="436" fill="#8e8e8e" font-size="11.5">gerando prévia de CHANGELOG.md…</text>
  <text x="844" y="458" fill="#FFCC00" font-size="11">[Enter] inspecionar log  [x] cancelar</text>

  <line x1="0" y1="730" x2="1280" y2="730" stroke="#303030" />
  <rect x="0" y="731" width="1280" height="36" fill="#1c1c1c" />
  <text x="14" y="753" fill="#FFCC00" font-size="13.5" font-weight="700">❯</text>
  <rect x="30" y="741" width="7" height="15" fill="#d4d4d4" />
  <text x="42" y="753" fill="#7a7a7a" font-size="13">Enviar instrução para o orquestrador ou @worker-3…</text>

  <line x1="0" y1="767" x2="1280" y2="767" stroke="#303030" />
  <rect x="0" y="768" width="1280" height="32" rx="10" fill="#141414" />
  <rect x="8" y="774" width="104" height="20" rx="3" fill="#c084fc" />
  <text x="60" y="788" fill="#141414" font-size="11.5" font-weight="700" text-anchor="middle">ORCHESTRATOR</text>
  <text x="124" y="788" fill="#a3a3a3" font-size="12">nemotron-3-nano:4b-mlx · ctx <tspan fill="#4ade80">▰▰</tspan><tspan fill="#3a3a3a">▱▱▱▱▱▱</tspan> <tspan fill="#4ade80">26%</tspan> <tspan fill="#7a7a7a">(8519/32768)</tspan></text>
  <text x="1268" y="788" fill="#7a7a7a" font-size="12" text-anchor="end"><tspan fill="#b8b8b8">tab</tspan> painel lateral · <tspan fill="#b8b8b8">shift+tab</tspan> modo · <tspan fill="#b8b8b8">ctrl+k</tspan> comandos</text>
</svg>
```

---

## 6. Cabeçalho em terminal estreito (menos de 80 colunas)

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 400" width="640" height="400" font-family="&#39;SF Mono&#39;, Menlo, Monaco, monospace">
  <title>BrickBot TUI — 06. Cabeçalho estreito (sem mascote)</title>
  <rect width="640" height="400" rx="10" fill="#181818" />
  <rect x="0" y="0" width="640" height="28" rx="10" fill="#262626" />
  <rect x="0" y="18" width="640" height="10" fill="#262626" />
  <circle cx="18" cy="14" r="5.5" fill="#ff5f57" /><circle cx="36" cy="14" r="5.5" fill="#febc2e" /><circle cx="54" cy="14" r="5.5" fill="#28c840" />
  <text x="320" y="18" fill="#8e8e8e" font-size="12" text-anchor="middle">brickbot — 64 colunas</text>

  <text x="18" y="56" fill="#FFCC00" font-size="14" font-weight="700">BrickBot</text>
  <text x="18" y="76" fill="#e5e5e5" font-size="12.5">ClawBit <tspan fill="#7a7a7a">~/Documents/Pessoal/ClawBit</tspan></text>
  <text x="18" y="96" fill="#8e8e8e" font-size="12">nemotron-3-nano:4b-mlx · Ollama · 4.0B</text>
  <line x1="18" y1="110" x2="622" y2="110" stroke="#282828" />

  <text x="18" y="140" fill="#FFCC00" font-size="13" font-weight="700">❯ <tspan fill="#e5e5e5" font-weight="400">qual arquivo define a constante MUTED?</tspan></text>
  <text x="18" y="170" fill="#4ade80" font-size="12.5">✓ <tspan fill="#a3a3a3">grep_files</tspan> <tspan fill="#7a7a7a">MUTED</tspan></text>
  <text x="18" y="200" fill="#d4d4d4" font-size="12.5">Está em src/ui/theme.rs.</text>

  <line x1="0" y1="330" x2="640" y2="330" stroke="#303030" />
  <rect x="0" y="331" width="640" height="36" fill="#1c1c1c" />
  <text x="14" y="353" fill="#FFCC00" font-size="13.5" font-weight="700">❯</text>
  <text x="34" y="353" fill="#7a7a7a" font-size="13">Digite uma tarefa…</text>

  <line x1="0" y1="367" x2="640" y2="367" stroke="#303030" />
  <rect x="0" y="368" width="640" height="32" rx="10" fill="#141414" />
  <rect x="8" y="374" width="68" height="20" rx="3" fill="#d4d4d4" />
  <text x="42" y="388" fill="#141414" font-size="11.5" font-weight="700" text-anchor="middle">NORMAL</text>
  <text x="88" y="388" fill="#a3a3a3" font-size="12">ctx <tspan fill="#4ade80">▰</tspan><tspan fill="#3a3a3a">▱▱▱▱▱▱▱</tspan> <tspan fill="#4ade80">12%</tspan></text>
</svg>
```
