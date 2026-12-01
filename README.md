# BrickBot

<p align="center"><img src="assets/brickbot-bricks.svg" alt="O mascote do BrickBot encaixando peças coloridas" width="560"></p>

Núcleo experimental de agente de IA, local e enxuto, escrito em Rust. Hoje ele funciona como um agente de linha de comando que lê e edita arquivos de um projeto, usando um modelo servido pelo [Ollama](https://ollama.com) (ou hospedado no [OpenRouter](https://openrouter.ai)).

O objetivo do projeto é um **core** reutilizável para construir agentes, não um produto. A documentação completa está no site: <https://gabrielfernandes7.github.io/brickbot/> (fonte em [`site/`](site/)). Arquitetura em [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) e avaliação em [`docs/AVALIACAO.md`](docs/AVALIACAO.md).

## Instalação

macOS (Apple Silicon e Intel) e Linux (x86_64 e arm64):

```sh
curl -fsSL https://raw.githubusercontent.com/Gabrielfernandes7/brickbot/main/install.sh | sh
```

O script baixa o binário do último release, confere o SHA-256 e o instala em `~/.local/bin`, sem `sudo`. Outra pasta: `BRICKBOT_INSTALL_DIR`. Outra versão: `BRICKBOT_VERSION=v0.2.0`. Com Rust: `cargo install --git https://github.com/Gabrielfernandes7/brickbot`.

- `brickbot update` troca o binário pelo do último release (`BRICKBOT_NO_UPDATE_CHECK=1` desliga o aviso de versão).
- `brickbot uninstall` apaga o binário e o resíduo (`~/.config/brickbot`). `--purge` apaga também as pastas `.brickbot/` dos projetos; `--yes` não pergunta. O `AGENTS.md` e o código nunca são tocados.

## Pré-requisitos

- Rust e Cargo, só para compilar.
- Ollama em `http://localhost:11434` com um modelo que suporte ferramentas. O padrão é `nemotron-3-nano:4b-mlx` (`ollama pull nemotron-3-nano:4b-mlx`).

## Como rodar

```sh
cargo run -- --dir /caminho/do/projeto
```

| Opção | Função |
|---|---|
| `--dir D` | Projeto que o agente pode ler e alterar (padrão: diretório atual). |
| `--model M`, `--url U` | Modelo e endereço do Ollama. |
| `--config F` | Agente em TOML (padrão: [`agents/brickbot.toml`](agents/brickbot.toml), embutido). |
| `--yes` | Aplica edições, criações e remoções sem perguntar. Não vale para execução de código nem internet. |
| `--plan` | Modo Plan: só ferramentas de leitura. |
| `--think` | Liga o raciocínio do modelo (gasta mais tokens). |
| `--openrouter` | Usa o agente gerado por `brickbot openrouter`. |
| `--fresh` | Abre como na primeira vez, com estado global temporário. |
| `--no-color`, `--no-mouse` | Sem cores; mouse devolvido ao terminal. |

Subcomandos: `brickbot openrouter [status|logout]` (chave sem eco, escolha do modelo e agente gerado), `brickbot soul` (as cinco perguntas do `SOUL.md`), `update` e `uninstall`.

## Configuração do agente

```toml
name = "BrickBot"
system_prompt = "Você é ..."
tools = ["list_dir", "read_file", "edit_file", "create_file", "delete_file"]
retrieval = []           # opcional: symbols, bm25, mentions

[model]
name = "nemotron-3-nano:4b-mlx"
context_window = 16384   # opcional

[ollama]                 # opcional
url = "http://localhost:11434"
temperature = 0.1

[limits]                 # opcional
max_steps = 8

[memory]                 # opcional, desligada por padrão
note = false
dedup = false
```

Campos desconhecidos e valores incoerentes são erros com mensagem clara. Para o OpenRouter, use `provider = "openrouter"` em `[model]` e `[openrouter]` com `api_key_env` (o **nome** da variável, nunca a chave). Com um provedor remoto, o conteúdo lido dos arquivos e o histórico saem da sua máquina. Detalhes de recuperação e memória: [`docs/MEMORIA.md`](docs/MEMORIA.md).

## Usar como biblioteca

```rust
use brickbot::{agent::Silent, config::AgentConfig, session::Session, toolkit, tools::AutoApprover};

let cfg = AgentConfig::from_toml(include_str!("agente.toml"))?;
let tools = toolkit::registry_from_names(&cfg.tools)?.with_tool(Box::new(MinhaFerramenta));
let mut sessao = Session::builder(&cfg)
    .model(modelo)
    .approver(Box::new(AutoApprover))
    .tools(tools)
    .root(".")
    .build()?;
let relatorio = sessao.submit("liste os arquivos", &Silent)?;
```

`modelo` é qualquer `brickbot::agent::ChatModel`; uma ferramenta nova implementa `brickbot::tools::Tool`. Com `default-features = false` ficam só o núcleo e o toolkit; a feature `http` traz os adaptadores de provedor e `app` (padrão) o terminal. Exemplo completo: `cargo run --example legalclaw`.

## Uso no prompt

Digite a tarefa em linguagem natural e pressione Enter. A interface ocupa o terminal inteiro (conversa em cima, editor e rodapé embaixo). Sem terminal (pipes, scripts), o BrickBot usa um modo simples: uma tarefa por linha.

| Tecla | Efeito |
|---|---|
| Enter / Shift+Enter | Envia a tarefa / nova linha. |
| Esc ou Ctrl+C num turno | Interrompe. |
| `s` / `n` numa aprovação | Aplica ou recusa a alteração. |
| Ctrl+K | Paleta com busca difusa de comandos e ações. |
| Ctrl+N / Ctrl+P | Navegam pelos blocos de alteração das prévias. |
| `@` no editor | Lista arquivos do projeto para citar. |

Comandos com `/` (o menu abre ao digitar `/`; `/help` lista todos): `/model`, `/effort`, `/think`, `/context`, `/temp`, `/status`, `/memory`, `/skills`, `/skill install`, `/soul`, `/notify`, `/undo`, `/init`, `/openrouter`, `/clear` e `/exit`.

- Cada turno termina com um recibo do que as ferramentas fizeram de fato (arquivos alterados, recusas, tempo, tokens). `/undo` desfaz o último turno com alterações.
- `/init` cria o `AGENTS.md` com fatos do próprio repositório, sem usar modelo.
- `/skill install` baixa uma skill de um repositório git, mostra a prévia e só instala após aprovação; o conteúdo é conferido por SHA-256 a cada abertura.

## Ferramentas

| Ferramenta | O que faz | Aprovação |
|---|---|---|
| `list_dir`, `read_file`, `grep_files`, `find_files` | Leitura e busca no projeto. | Não pede. |
| `edit_file`, `create_file`, `create_dir`, `delete_file` | Alteram o projeto, com diff e backup em `.brickbot/backup/`. | Pede (exceto com `--yes`). |
| `run_command` | Programas conhecidos, sem shell. Leitura (`ls`, `git status`…) roda direto; alteração (`git commit`, `cargo test`…) pede. | Sempre, nas alterações. |
| `run_script`, `run_python` | Executam script ou código, num sandbox no macOS. | Sempre. |
| `search`, `fetch` | Pesquisa e páginas na internet (feature `http`). Resultado vem marcado como não confiável. | Sempre. |

"Sempre" quer dizer que nem `--yes` concede. As ferramentas declaram se são só leitura, e é isso que o modo Plan usa.

## Segurança

- Caminhos absolutos, `..` e symlinks que saiam do projeto são recusados.
- Edições, criações e remoções pedem confirmação, a menos que `--yes` seja usado. Execução de código e acesso à internet pedem sempre.
- O processo filho tem prazo de 60 s, saída limitada a 6 KB e ambiente reduzido: chaves de API do seu ambiente não chegam ao script.
- No macOS, `run_script` e `run_python` rodam em `sandbox-exec`, sem rede e com escrita só no projeto. Fora do macOS não há isolamento, e a prévia avisa.
- A chave do OpenRouter nunca vai para o TOML nem aparece em mensagens ou logs.

## Contexto, avaliação e testes

O histórico tem orçamento: ao exceder a janela, resultados antigos de ferramenta viram marcadores curtos e, se preciso, os turnos mais antigos saem. `BRICKBOT_STATS=1` imprime métricas por turno.

```sh
cargo test                       # sem rede nem modelo: usa um modelo roteirizado
scripts/eval.sh [modelo...]      # avaliação com modelos reais (REPEATS, TASK_SET, OUT, BIN)
scripts/eval_compare.sh a.tsv b.tsv
```

Critérios e regras de treino e teste: [`docs/AVALIACAO.md`](docs/AVALIACAO.md). A CI roda os testes em Linux e macOS.

## Publicar uma versão

Suba `version` no `Cargo.toml`, faça o commit e envie a tag com o mesmo número (`git tag v0.2.0 && git push origin v0.2.0`). O workflow `release.yml` compila, testa e publica `brickbot-<alvo>.tar.gz` e `SHA256SUMS`, que o `install.sh` e o `brickbot update` leem (contrato no topo de `src/app/update.rs`).

## Limites conhecidos

- Modelos pequenos às vezes escrevem a chamada de ferramenta como texto; um fallback reconhece JSON, tokens especiais e estilo Python.
- O modelo pode dizer que concluiu algo sem ter feito. O programa confere o texto final com as ações e avisa, mas não é garantia: confira o arquivo.
- Só há as ferramentas embutidas; não há carregamento de ferramentas externas.

## Estrutura

| Caminho | Papel |
|---|---|
| `src/core/` | O agente, sem rede, sem terminal e sem provedor. |
| `src/toolkit/` | Ferramentas prontas e opcionais. |
| `src/adapters/` | Provedores de modelo: `ollama/` e `openrouter/`. |
| `src/app/` | O BrickBot em si: provedor, SOUL, `/init`, skills, atualização e interface de terminal (`tui/`). |
| `agents/`, `skills/` | Configuração do agente e skills de exemplo. |
| `examples/`, `tests/`, `scripts/` | Exemplos, testes de fronteira e avaliação. |
| `docs/`, `site/` | Documentação e site (GitHub Pages). |

## Licença

BrickBot é distribuído sob a [PolyForm Noncommercial License 1.0.0](LICENSE): você pode usar, estudar, modificar e compartilhar o código para fins não comerciais. **Uso comercial exige licença à parte**, concedida pelo autor: abra uma [issue](https://github.com/Gabrielfernandes7/brickbot/issues). É código com fonte disponível, não software livre no sentido da OSI. O texto em [`LICENSE`](LICENSE) é o que vale.
