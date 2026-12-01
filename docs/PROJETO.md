# BitClaw — documento de projeto

Este documento registra o propósito, as decisões e o plano do BitClaw. Serve para retomar o trabalho sem perder o rumo. Atualize-o quando uma decisão mudar.

## 1. Propósito

BitClaw é um **Agent Core** experimental, modular e extensível: uma fundação para construir agentes de IA sem reimplementar a infraestrutura básica. Ele não é um agente especializado nem um clone do OpenClaw.

Projetos previstos sobre o core: DevClaw, ResearchClaw, BusinessClaw. Outras pessoas também devem poder construir agentes sobre ele.

## 2. Critério de sucesso

> Alguém consegue construir um novo agente usando só a API pública do Core, sem modificar o Core.

Esse critério é a métrica principal. Quantidade de funcionalidades não mede sucesso. Para avaliar uma mudança, pergunte:

1. Isso pertence ao Core ou a um agente específico?
2. Isso facilita construir o próximo agente sem editar o Core?

## 3. Regras de fronteira

- **Código específico de agente nunca entra no Core**, mesmo que seja conveniente.
- **O Core não depende de um modelo específico.** Modelos entram por implementação de uma trait, nunca por código fixo.
- **Ferramentas são extensões.** Adicionar uma ferramenta não deve exigir editar o loop do agente.
- **Não há dependência de Ollama no loop.** O Ollama é um adaptador, como qualquer outro provedor.
- **Cada funcionalidade nova precisa de teste automatizado** que não dependa de rede nem de modelo real.

## 4. Fora do escopo por agora

Cada item só entra quando sua dependência existir.

| Item | Depende de |
|---|---|
| Skills | Trait `Tool`, configuração de agente como dado e um segundo agente para validar o formato |
| Memória persistente | Gestão de contexto funcionando |
| Dreaming (consolidação de conhecimento) | Memória persistente, e uma definição de contrato ainda inexistente |
| Orquestração de modelos heterogêneos | Um único modelo validado no ciclo básico |
| Interface gráfica ou web | Core estável e API pública documentada |

## 5. Estado atual

O repositório tem o core, a biblioteca de ferramentas, os adaptadores de modelo e o aplicativo, nas camadas descritas em `docs/ARCHITECTURE.md`:

- `core/`: laço modelo → ferramentas → modelo, `Tool`, `Registry`, `Approver`, `Session`, configuração em TOML, orçamento de contexto, skills e sandbox de caminhos.
- `toolkit/`: ferramentas prontas (arquivos, buscas, `run_script`, `run_python`, `run_command`) e a conferência do texto final.
- `adapters/`: Ollama e OpenRouter.
- `app/`: interface de terminal, modo simples, SOUL, `/init`, instalação de skills, atualização e desinstalação.

`cargo test` roda sem rede e sem modelo. A avaliação com modelos reais é `scripts/eval.sh` (ver `docs/AVALIACAO.md`).

## 6. Fases

| Fase | Resultado | Estado |
|---|---|---|
| 1. Loop testável | `ChatModel` e modelo falso nos testes | Feita |
| 2. Extensão por contrato | `Tool`, `Registry` e `Approver` injetado | Feita |
| 3. Contexto sob controle | `ContextManager` com a opção A de `docs/CHOICE.md` | Feita |
| 4. Agente como dado e separação lib/bin | TOML, `Session::builder`, binário só monta peças | Feita |
| 5. Avaliação com modelos reais | Conjuntos de treino e teste em `scripts/eval.sh` | Em andamento |
| 6. Segundo agente como prova | `examples/legalclaw.rs` e `tests/architecture.rs` | Feita |
| 7. Interface de terminal | Prévias e progresso fora da biblioteca, `Progress::tool_call` | Feita |

Depois da fase 6, a ordem é avaliar skills com os casos reais, depois memória e, por último, Dreaming.

## 7. Decisões tomadas

- **Modelo padrão:** `nemotron-3-nano:4b-mlx`. Na avaliação de 5 tarefas, passou em 15 de 15 execuções. `qwen2.5-coder:3b` ficou em 3 de 15 e é referência.
- **FunctionGemma reprovado nesta integração.** O modelo gera a chamada certa, mas não para de gerar: os tokens de controle não saem como especiais. Hipótese principal: integração com o Ollama, não verificada. Detalhes em `docs/MODELOS.md`.
- **Histórico que excede o contexto:** opção A de `docs/CHOICE.md`. Descarta turnos antigos inteiros, protege o prompt do sistema e o turno atual.
- **Configuração em TOML**, com `deny_unknown_fields` e validação de valores. O binário embute `agents/bitclaw.toml`.
- **Licença:** PolyForm Noncommercial 1.0.0.
- **Sem orquestração multimodelo** até um único modelo passar no ciclo básico.
- **Números de benchmark de terceiros** não entram na decisão sem medição própria.

## 8. Próximos passos

1. Fechar a fase 5: rodar `scripts/eval.sh` com o conjunto de teste e registrar a tabela.
2. Escolher o tamanho do mascote no Terminal.app e remover o seletor temporário `BITCLAW_MASCOTE`.
3. ~~Medir a memória com `num_ctx` de 16384 e 32768~~ Feito: com `nemotron-3-nano:4b-mlx`, a memória reportada pelo `ollama ps` foi de 3,4 GB nas duas janelas com um prompt de 9.522 tokens. A janela padrão passou a ser 32768 em todo o código.
4. Avaliar skills com os casos reais dos agentes.

## 9. Questões em aberto

- Qual projeto de exemplo fixo servirá de base para as tarefas da fase 5?
- ~~Janela padrão do agente: 32768 ou 16384?~~ Resolvida: 32768, em `DEFAULT_CONTEXT_WINDOW`, que também é o padrão do adaptador do Ollama e das opções. A medição está no item 3 dos próximos passos.
