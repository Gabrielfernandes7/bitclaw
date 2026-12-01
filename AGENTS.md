# BrickBot

Instruções para agentes de código neste projeto. Só fatos verificados no repositório.

> [!NOTE]
> Documento criado pelo BrickBot

## Comandos

```sh
cargo build
cargo test
cargo run
```

Flags do binário: `--config`, `--model`, `--url`, `--dir`, `--yes`, `--no-color`, `--no-mouse`, `--think`, `--plan` (modo Plan: só ferramentas que declaram `read_only`) `--openrouter` (usa o agente gerado por `brickbot openrouter`) e `--fresh` (primeira abertura simulada, com estado global temporário que some ao sair).

Subcomandos `brickbot openrouter [status|logout]`, `brickbot update`, `brickbot uninstall [--yes] [--purge]` e `brickbot soul`, e `--version`. Instalação por `install.sh` (releases do GitHub); o contrato dos arquivos do release está no topo de `src/app/update.rs`, e `install.sh` e `.github/workflows/release.yml` o seguem.

## Estrutura

- `Cargo.lock`
- `Cargo.toml`
- `README.md`
- `agents/`
- `assets/`
- `docs/`
- `examples/`
- `scripts/`
- `site/`
- `skills/`
- `src/`
- `tests/`

## Skills

- `skills/create-skill/SKILL.md`
- `skills/create-tool/SKILL.md` (cria ferramenta como script dentro de uma skill)
- `skills/markdown/SKILL.md`
- `skills/disk-usage/SKILL.md`
- `skills/small-model-optimization/SKILL.md`

## Agentes

- `agents/brickbot.toml` (padrão, embutido no binário)
- `agents/openrouter.toml`

## Notas

<!-- Acrescente o que não é óbvio no código: convenções, limites, o que não mexer. -->

- **Ferramenta nova declara suas anotações.** `Tool::annotations()` tem `read_only`, `destructive` e `idempotent`. Sem declaração, a ferramenta vale como alteradora e destrutiva. Isso vale para `run_script`, que por isso fica fora do modo Plan.
- **Anotação pode depender da chamada.** `Tool::call_annotations(args)` e `per_call_annotations()`: `run_command` é só leitura para `git status` e alteradora para `git commit`. No modo Plan ela continua visível e cada chamada é julgada. O agente usa `Registry::mutates_call`/`idempotent_call`, não os métodos por nome.
- **Prévia tem tipo.** `Preview::new` é uma alteração; `Preview::removal` é uma remoção e nunca entra em aprovação em lote. O tipo não vem do título.
- **Skills instaladas carregam só com digest aprovado.** `/skill install` grava o SHA-256 da pasta em `.brickbot/skills.lock`. Skill cujo conteúdo mudou, ou sem digest, não é carregada, e a lista de ignoradas diz por quê. Skill instalada antes do digest precisa ser apagada e instalada de novo.
- **Medidas do turno.** `TurnReport::stats` (`TurnStats`) conta chamadas ao modelo, tokens, maior entrada, chamadas de ferramenta (repetidas, barradas, reconhecidas no texto, consertadas), erros por tipo (argumento, nome, ferramenta) e o trabalho do harness (recuperação, skills, memória). `BRICKBOT_STATS=1` imprime a linha `[métricas]`, que o `scripts/eval.sh` lê. Medir não muda o turno.
- **Memória da sessão** (`src/core/memory.rs`): só fatos de ações que rodaram (lido, alterado, falhou, recusado) e por que o turno parou, registrados também quando o turno falha no meio. Nunca guarda conteúdo. `[memory] note` anexa à próxima tarefa só o que saiu da conversa; `[memory] dedup` troca uma leitura idêntica a uma do histórico por uma referência. As duas começam desligadas. `/clear` apaga a memória; `/memory` a mostra.
- **Reparo de argumento.** `Tool::repair` conserta, antes de rodar, um argumento de correção única (hoje: `read_file` com caminho inexistente e um só arquivo com esse nome). O agente só repara chamadas que não alteram, e o relatório guarda a chamada consertada. `edit_file` e `delete_file` só sugerem o caminho.
- **Recuperação configurável.** `retrieval = [...]` no TOML (`symbols`, `bm25`, `mentions`; `toolkit::retriever_from_names`). Sem a chave, `symbols`. As palavras vazias de `src/toolkit/fs/index.rs` valem para `symbols` e `bm25`.
- **Recibos de aprovação** ficam em `.brickbot/approvals.jsonl`: tipo, título, decisão e quem decidiu. Aprovação em lote (`a`) aparece como do usuário.
- **`/undo` desfaz o último turno com alterações** a partir de `.brickbot/undo.jsonl`. Só mexe em arquivo que ainda está como o turno deixou. Não desfaz criação de pasta, nem o `/init`. No modo simples (sem terminal) não há `/undo`.
- **SOUL.md** é quem o agente é para a pessoa, não fato do projeto. O de `.brickbot/SOUL.md` vale mais que o de `~/.config/brickbot/SOUL.md`. É montado por molde (sem modelo) e só vale na próxima abertura.
- **Estado global** fica em `~/.config/brickbot/` (ou `$XDG_CONFIG_HOME/brickbot`): o cache do aviso de versão e a marca da tela de boas-vindas. `projects` é o registro dos projetos onde o BrickBot rodou (só caminhos; `src/app/projects.rs`), para `uninstall --purge` achar as pastas `.brickbot/`. O resto continua em `.brickbot/` do projeto. `uninstall` apaga o binário, o estado global e os restos de instalação; `--purge` apaga também as `.brickbot/` dos projetos, e só um diretório de verdade com esse nome, nunca um link.
- **Recibo do turno** (`print::receipt`): conta só o que as ações confirmam (arquivos distintos pelo `path`, pastas, comandos, recusas e falhas), mais tempo e tokens de `TurnStats`. `/undo desfaz` aparece só com arquivo alterado.
- **Avisos fora da janela**: `/notify` ou `BRICKBOT_NOTIFY=1`, desligados por padrão. A TUI liga o relato de foco do terminal; sem foco (ou sem o terminal informar), aprovação pendente e fim de tarefa mandam OSC 9, ou BEL no Terminal.app.
- **Arte de terminal** segue `docs/identidade/ARTE-TERMINAL.md`: uma cor por desenho, olho como buraco, só caracteres de largura 1, a grade num SVG em `assets/`.
- **Mascote.** A arte vem de `assets/brickbot-crab.svg`, a fonte única. Em terminais gráficos (como iTerm2 no macOS), o SVG é rasterizado diretamente em RGBA e exibido via protocolo gráfico nativo; em terminais sem suporte a imagens (como Terminal.app) ou em modo texto, há fallback com meios-blocos.

- **Licença: PolyForm Noncommercial 1.0.0** (`LICENSE`). Uso comercial só com licença à parte do autor. Não adicione dependência ou copie código com licença incompatível, e não troque a licença sem o autor pedir.

## Convenções

- **Commits** em inglês, no imperativo, sem o trailer `Co-Authored-By`. Vários commits pequenos, cada um com os testes verdes.
- **Stage por arquivo.** Nunca `git add -A`, `git add .` nem uma pasta inteira: a árvore costuma ter arquivos pessoais não rastreados (`ENGINEER.md`, `ideas/`, `scripts/arte.py`). Confira com `git diff --cached --stat` antes de commitar.
- **Antes de commitar**, o que o CI roda: `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` e `cargo test --locked --no-default-features --lib`.
- **Sem comentários decorativos** de separação de seção (`// ---- x ----`).
- **Avaliação com modelo real** (`scripts/eval.sh`): rode com `BIN=` apontando para uma cópia do binário (recompilar `target/` no meio mistura versões), não edite o script com uma rodada em andamento (o bash lê o arquivo aos poucos), e use 6 repetições ou mais para decidir: tarefas como `contar_rs` variam entre 1/3 e 3/3 de uma rodada para outra. Os números ficam em `docs/AVALIACAO.md`.
- **Ferramentas que executam código ou usam a internet pedem aprovação sempre**, e `--yes` não a concede (`run_script`, `run_python`, `fetch`, `search`, `run_command` de alteração).
- **O projeto se chama BrickBot** (binário e crate `brickbot`, pasta `.brickbot/`). Não há compatibilidade com o nome antigo.

## Stack

- Rust, edição 2024
- Dependências: crossterm, image, ratatui, ratatui-image, ratatui-textarea, reqwest, resvg, serde, serde_json, sha2, toml

## Código

- `src/main.rs`: binário do BrickBot. Lê a configuração, escolhe o provedor, monta a sessão (`--plan` filtra as ferramentas; o aprovador é embrulhado para registrar recibos) e abre a TUI ou o modo simples.
- `src/lib.rs`: BrickBot como biblioteca. Expõe `core`, `toolkit` e `adapters`.
- `src/core/`: o agente, sem rede, sem terminal e sem provedor.
  - `src/core/agent/`: `turn.rs` (laço modelo → ferramentas → modelo), `guard.rs` (detector de laço), `text_calls.rs` (chamadas escritas como texto), `hook.rs` (gancho pós-turno), `model.rs` (contrato `ChatModel`), `report.rs` (`TurnReport` e `Progress`).
  - `src/core/tool/`: contrato `Tool` com `Annotations`, `Registry` (inclui `read_only()` para o modo Plan) e `Approver` com `Preview` tipada.
  - `src/core/session.rs`: sessão de um agente, a API pública do core. Registra cada ferramenta que rodou na memória (`Recorder`).
  - `src/core/memory.rs`: memória operacional da sessão (`WorkMemory`).
  - `src/core/retrieve.rs`: contrato `Retriever` e `Chain`.
  - `src/core/config.rs`: configuração de um agente, lida de TOML.
  - `src/core/context.rs`: mantém o histórico dentro do orçamento da janela do modelo.
  - `src/core/skill.rs`: skills, instruções em pastas com `SKILL.md`, carregadas sob demanda pela ferramenta `load_skill`.
  - `src/core/sandbox.rs`: resolve caminhos dentro da pasta do projeto (recusa absolutos, `..` e symlinks que saem dela).
  - `src/core/models.rs`, `src/core/options.rs`: modelos e capacidades; opções de geração que a interface muda.
- `src/toolkit/`: ferramentas prontas, opcionais.
  - `src/toolkit/fs/`: `list_dir`, `read_file`, `grep_files`, `find_files`, `edit_file`, `create_file`, `create_dir` e `delete_file`. `backup.rs` guarda o conteúdo anterior em `.brickbot/backup`; `journal.rs` é o diário do `/undo`. Recuperadores: `index.rs` (`SymbolIndex`), `bm25.rs` (`Bm25Index`), `mentions.rs` (`FileMentions`).
  - `src/toolkit/script.rs`: `run_script`, com aprovação, prazo, saída limitada e ambiente reduzido. `run_process` é a execução comum.
  - `src/toolkit/search.rs`: `search`, pesquisa na internet por um provedor com API (SearXNG ou Brave, escolhido pelo ambiente; feature `http`): aprovação sempre, resultados marcados como não confiáveis.
  - `src/toolkit/fetch.rs`: `fetch`, busca de páginas na internet (feature `http`): aprovação sempre, sem endereços locais ou privados, texto sem scripts, limites de tempo e tamanho.
  - `src/toolkit/command.rs`: `run_command`, programas conhecidos sem shell. `classify` põe cada chamada em Leitura, Alteração ou Recusada.
  - `src/toolkit/claims.rs`: confere se o texto final diz que criou, alterou ou removeu algo que as ações não confirmam.
- `src/adapters/`: provedores de modelo. `ollama/` traduz o núcleo para `/api/chat`; `openrouter/` traduz para `/chat/completions`; `lines.rs` lê respostas em streaming.
- `src/app/`: o BrickBot em si.
  - `src/app/provider.rs`: o único lugar que sabe quais adaptadores existem.
  - `src/app/skill_install.rs`: `/skill install` (git, prévia, aprovação, lock com digest) e a carga das skills instaladas.
  - `src/app/soul.rs`: SOUL.md, as cinco perguntas da primeira abertura (`brickbot soul` refaz) e o texto que entra no prompt do sistema (`Session::builder().persona`, teto de 1200 caracteres).
  - `src/app/openrouter_setup.rs`: `brickbot openrouter` (chave sem eco e conferida em `/auth/key`, escolha do modelo, grava `~/.config/brickbot/openrouter.toml` a partir de `agents/openrouter.toml`; chave opcional em `openrouter.key`, 0600, e a variável vale mais). A chave nunca vai para o TOML.
  - `src/app/projects.rs`: o registro de projetos; `src/app/uninstall.rs`: o `uninstall` (binário, estado global, restos e, com `--purge`, as `.brickbot/`).
  - `src/app/soul_art.rs`: a tela do SOUL, o BrickBot feliz segurando um coração que pulsa (meios-blocos, uma thread repinta só a arte enquanto você responde; sem terminal ou com janela pequena não aparece).
  - `src/app/receipts.rs`: `Recorded`, o aprovador que grava os recibos.
  - `src/app/init.rs`: `/init`, que cria o `AGENTS.md` com fatos do próprio repositório.
  - `src/app/header.rs`: texto do cabeçalho.
  - `src/app/plain.rs`: modo simples, uma tarefa por linha, texto puro.
  - `src/app/tui/`: interface de terminal com ratatui.
    - `brand.rs`: mascote (lido do SVG) e os textos de aviso.
    - `commands.rs`: comandos com `/`, o menu que os lista e a busca difusa (`fuzzy_score`) da paleta.
    - `diff.rs`: linhas da prévia de alteração, com o diff por palavra e o início de cada bloco, que a conversa guarda para `ctrl+n`/`ctrl+p`.
    - `input.rs`: teclas, painéis e despacho dos comandos.
    - `worker.rs`: ponte com a sessão, que roda numa thread e conversa por canais. Marca o começo de cada turno no diário.
    - `mod.rs`, `transcript.rs`, `steps.rs`, `print.rs`, `markdown.rs`, `mention.rs`, `history.rs`, `clipboard.rs`, `restart.rs`, `theme.rs`: a conversa, os passos, a saída, o Markdown, a menção `@`, o histórico de entradas, a área de transferência, o `/restart-dev` e as cores.
    - `view/`: desenho dos painéis (inclusive a paleta `ctrl+k`, `palette.rs`) e da barra de estado em zonas (modo, contexto, atalhos).

## Documentação

- `README.md`: seções Pré-requisitos, Como rodar, Configuração do agente, Usar como biblioteca, Uso no prompt, Ferramentas, Contexto, Avaliação com modelos reais, Testes, Segurança, Limites conhecidos, Estrutura
- `docs/ARCHITECTURE.md`: arquitetura alvo do `src/` e o plano de refatoração
- `docs/CHOICE.md`: escolha: política para o histórico que excede o contexto
- `docs/AVALIACAO.md`: os sete critérios de avaliação (escolha e argumentos de ferramenta, chamadas desnecessárias, não chamar, sequência, latência e memória, português) e o que o `eval.sh` cobre
- `docs/MODELOS.md`: modelos para testar e diagnósticos
- `docs/MEMORIA.md`: memória operacional e recuperação de conhecimento: proposta, o que foi feito por fase e as medições
- `docs/MASCOTE.md`: mascote do BrickBot: versões e variações
- `docs/TEST.md`: pilares do teste
- `docs/identidade/`: SVGs da identidade visual e o script que os gera

## Site

- `site/build.py`: gera o site (GitHub Pages) em `_site/` a partir de `site/content/`, `docs/` e dos SVGs de `assets/` e `docs/identidade/`. `pip install -r site/requirements.txt` e `python3 site/build.py`.
- `site/tools/render_png.py`: gera os PNGs (og-image, favicons, ilustrações) a partir dos SVGs; só macOS, e os PNGs ficam commitados.
- `.github/workflows/pages.yml` publica o site a cada push na `main` que mexa em `site/`, `docs/` ou `assets/`.

## Scripts

- `scripts/eval.sh`: avaliação com modelos reais (ver docs/AVALIACAO.md). Conjuntos `treino`, `teste` e `memoria`; `OUT=` grava TSV, `BIN=` usa um binário pronto.
- `scripts/eval_compare.sh`: compara duas rodadas (`antes.tsv depois.tsv`).
- `examples/retrieval_eval.rs`: avaliação da recuperação sem modelo (`cargo run --release --example retrieval_eval`).
