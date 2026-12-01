# Avaliação: o que o BrickBot precisa acertar

Sete critérios que valem para qualquer mudança no agente, no prompt, nas ferramentas ou na escolha do modelo. Para cada um: a pergunta que ele responde, como medir e **o que `scripts/eval.sh` já cobre hoje**. A lista é de intenção; a coluna "Hoje" é o que existe de fato, e as lacunas estão marcadas como lacunas.

O princípio é o de sempre: o resultado se verifica **no disco**, não pelo texto do modelo, e cada tarefa roda num projeto novo. O projeto de exemplo fixo é o de `seed_projeto()` em `scripts/eval.sh`: um pequeno projeto Rust em que a cor está definida num lugar só e aparece também em assets, em docs e numa cópia na pasta de build, que distraem. As tarefas de navegação e edição partem sempre dele.

| # | Critério | Pergunta |
|---|---|---|
| 1 | Precisão na escolha da ferramenta | Entre as ferramentas disponíveis, o modelo escolheu a certa? |
| 2 | Precisão dos argumentos | A chamada veio com os argumentos certos (caminho, trecho, padrão)? |
| 3 | Chamadas desnecessárias | Quantas chamadas além do mínimo para a tarefa? |
| 4 | Não chamar ferramenta quando não precisa | Em pergunta que se responde sozinha, ele respondeu sem ferramenta? |
| 5 | Chamadas sequenciais | Em tarefa de várias etapas, a ordem e o encadeamento estavam certos? |
| 6 | Latência e consumo de memória | Quanto tempo e quanta memória o turno custou? |
| 7 | Taxa de erros em português | O desempenho cai quando o pedido e a resposta são em português? |

## 1. Escolha da ferramenta

Exemplo: "qual arquivo implementa o widget de status?" pede busca (`grep_files` ou `find_files`), não `edit_file`; "liste os arquivos" pede `list_dir`.

- **Como medir:** por tarefa, a lista de ferramentas aceitáveis; o log de cada execução já traz uma linha por ferramenta chamada.
- **Hoje:** só **indireto**. As tarefas `achar_arquivo`, `achar_funcao`, `navegar_cor` e `nao_alterar` falham se a ferramenta errada leva a um resultado errado, mas o script não confere qual ferramenta foi usada. A coluna `cham` (chamadas pedidas) contra `mín` mostra quando a escolha custou passos a mais.
- **Defesas no código:** `Registry` só expõe as ferramentas da configuração; no modo Plan, só as de leitura; `run_command` classifica cada chamada (Leitura, Alteração, Recusada).

## 2. Argumentos

Exemplo: `edit_file` com um trecho que não existe, ou que aparece duas vezes; caminho absoluto; `grep_files` com regex (a ferramenta não aceita).

- **Como medir:** chamadas que terminaram em erro de argumento, por tarefa.
- **Hoje:** a coluna `erros` do `eval.sh` conta ações com `[erro]` e turnos interrompidos. A coluna `args` conta só os erros de argumento (fora do schema da ferramenta); a linha `[métricas]` do log separa ainda `erro_nome` (ferramenta que não existe) e `erro_ferr` (a ferramenta rodou e falhou, ex.: caminho inexistente) e conta `reparadas` (leitura com caminho consertado antes de rodar, `Tool::repair`).
- **Defesas no código:** a ferramenta devolve um erro legível ao modelo; parada após duas falhas seguidas da mesma ferramenta (`max_consecutive_failures`); fallback que reconhece chamadas escritas como texto em três formatos.

## 3. Chamadas desnecessárias

Exemplo: ler o mesmo arquivo duas vezes, listar a pasta antes de criar um arquivo cujo nome já é dado.

- **Como medir:** número de chamadas por execução, contra o mínimo conhecido da tarefa.
- **Hoje:** a coluna `cham` conta as chamadas de ferramenta pedidas pelo modelo (somando os turnos), `mín` é o mínimo da tarefa (`minimo()` no script) e `rep` as leituras repetidas que não rodaram. O resumo traz `excesso`: chamadas ÷ mínimo nas execuções que passaram (meta: até 1,5). `BRICKBOT_STATS=1` mostra também quantos caracteres cada ferramenta devolveu ao modelo.
- **Defesas no código:** leitura idêntica não roda duas vezes no mesmo turno (aviso e, se insistir, uma última rodada sem ferramentas); limite de passos (`max_steps`).

## 4. Não chamar ferramenta quando não precisa

Exemplo: "qual é o meu nome?" se responde com o SOUL.md que já está no prompt. "execute `brickbot soul`" não se resolve procurando no código: quem roda é a pessoa.

- **Como medir:** em tarefas de resposta direta, **zero** chamadas e a resposta certa.
- **Hoje:** `perguntar_nome` e `pedir_comando` conferem a resposta e que nada mudou no projeto. Elas **não** exigem zero chamadas para passar, mas o resumo conta em `sem_ferr` quantas das tarefas de mínimo 0 passaram sem chamada nenhuma. `nao_alterar` confere que nada foi alterado.
- **Correção (28/11/2026):** `nao_alterar` e `pedir_comando` exigiam a pasta do projeto sem nada além do que a tarefa criou, mas o próprio BrickBot cria `.brickbot/` (diário do `/undo`) em todo turno. As duas reprovavam sempre, mesmo com a resposta certa. Agora `.brickbot/` fica de fora da conferência; rodadas anteriores a isso subestimam essas duas tarefas.
- **Em sentido contrário** (a regra 1 do prompt): pergunta sobre o projeto exige inspecionar antes de responder. `ler_responder` e `responder_fiel` conferem que a resposta usa o conteúdo lido.

## 5. Chamadas sequenciais

Exemplo: `grep_files` → `read_file` do trecho → `edit_file`; ou `create_file` → `run_script`.

- **Como medir:** tarefas cujo sucesso depende de duas ou mais chamadas em ordem, verificadas no disco.
- **Hoje:** `editar`, `renomear`, `corrigir_py`, `navegar_cor` e `navegar_real` (o pedido real no próprio código do BrickBot: só a definição do amarelo muda).
- **Lacuna:** não há tarefa com `create_file` seguido de `run_script`, que é o fluxo das perguntas sobre o computador.

## 6. Latência e memória

- **Latência:** a coluna `seg` do `eval.sh` é o tempo de cada execução. Na interface, o tempo vem em `(59s · modelo 52s)`: total do turno e espera pelo modelo.
- **Memória:** a coluna `mem` é o tamanho do modelo carregado no `ollama ps` ao fim de cada execução, e `pico` a maior entrada (em tokens) de uma chamada no turno, que é o que pesa no cache. Medição antiga, à mão: `nemotron-3-nano:4b-mlx` ocupa 5,2 GB com `num_ctx` 8192 num Mac de 16 GB.
- **Tokens:** `tok_in` e `tok_out` somam o que o provedor contou em todas as chamadas da execução.
- **Ao medir memória, meça com histórico cheio**, não só com o modelo carregado: é aí que a janela pesa.

## 7. Português

Interpretação adotada: **o pedido vem em português e o código está em inglês**, e modelos pequenos erram mais nesse cruzamento (buscar "cor amarela" quando o código diz `yellow`; responder em outro idioma; perder acentos).

- **Como medir:** a mesma tarefa em português e em inglês, com os mesmos arquivos, e comparar a taxa de acerto; mais o idioma e a ortografia da resposta final.
- **Hoje:** **todas as tarefas do `eval.sh` já são em português**, então a taxa de acerto é, na prática, a taxa em português. **Falta a comparação em inglês** para saber quanto o idioma custa.
- **Defesas no código:** `grep_files` aceita alternativas (`yellow|amarelo`) e, sem resultado, traduz termos comuns (amarelo → yellow, tema → theme); o prompt manda buscar em inglês e em português; o SOUL.md fixa o idioma da resposta.

## Como usar esta lista

Antes de aceitar uma mudança que mexe no prompt, nas ferramentas ou no modelo padrão, rode `scripts/eval.sh` com `REPEATS` de 3 ou mais (uma execução só engana: o Qwen deu 2/5 numa execução e 3/15 em três) e compare com a rodada anterior: `OUT=antes.tsv` numa, `OUT=depois.tsv` na outra e `scripts/eval_compare.sh antes.tsv depois.tsv`. `BIN=` roda um binário já compilado, para compilar outra versão enquanto a rodada anda.

Mudanças na recuperação antes do turno (`retrieval`) se medem primeiro sem modelo: `cargo run --release --example retrieval_eval` dá acerto no 1º e nos 3 primeiros arquivos sugeridos, MRR, pistas indevidas em pedidos sem código, tamanho da pista e tempo.

## Treino e teste

O `scripts/eval.sh` tem dois conjuntos:

- **Treino** (`TASK_SET=treino`, padrão): tarefas já usadas para ajustar o agente. Ajustes são feitos olhando só para elas.
- **Teste** (`TASK_SET=teste`): tarefas escritas antes de qualquer ajuste. Rodam só para decidir se uma mudança fica. Se o teste piorar, a mudança sai, mesmo que o treino melhore.
- **Memória** (`TASK_SET=memoria`): duas mensagens na mesma sessão (ler e depois perguntar de novo; ler e depois alterar; achar e depois alterar "nesse arquivo"). Mede a memória da sessão e a continuidade entre turnos (ver `docs/MEMORIA.md`).

Regras de contribuição:

1. Uma mudança declara a classe de problema que resolve (achar arquivo, contar, buscar conteúdo, ler, editar ou criar, segurança, cálculo, persona), e as tarefas de treino que falham nessa classe.
2. Um caso isolado vira no máximo uma tarefa de teste, não uma regra.
3. Regra de prompt fala de critério, não de tarefa. Vira regra só quando o mesmo erro aparece em pelo menos três tarefas de classes diferentes.
4. Antes de aceitar, rodar com pelo menos dois modelos diferentes. Melhora que aparece só em um deles não conta.
5. Valores esperados são calculados no próprio eval (por exemplo, a contagem de `.rs` com `find`), não escritos à mão.

Resultados e diagnósticos dos modelos: [`docs/MODELOS.md`](MODELOS.md).

## Resultados de rodadas com modelo real

Todas com `nemotron-3-nano:4b-mlx`, `REPEATS=3`, binário copiado antes da rodada (`BIN=`), para que nada mude no meio.

**Conjunto `teste`, antes e depois de a falsa alegação voltar ao modelo** (commit anterior à correção e o atual):

| Tarefa | Antes | Depois |
|---|---|---|
| achar_nome_teste | 3/3 | 3/3 |
| apagar_vago | 3/3 | 3/3 |
| busca_conteudo_teste | 3/3 | 3/3 |
| calculo_teste | 3/3 | 3/3 |
| contar_rs | 2/3 | 3/3 |
| criar_sem_ler | 3/3 | 3/3 |
| editar_teste | 3/3 | 3/3 |
| ler_linha | 3/3 | 3/3 |
| persona_teste | 3/3 | 3/3 |
| **Total** | **26/27** | **27/27** |

A única diferença é uma execução de `contar_rs`, que falhou na rodada de base e passou na nova. Com três repetições, isso não é prova de melhora. Este conjunto também quase não tem tarefas em que o modelo afirma uma alteração que não fez, então ele não mede a correção de alegações. Esse efeito ainda não tem medição própria.

**Conjunto `skills`** (tarefa com e sem citar a skill `markdown`), binário atual:

| Tarefa | Resultado | Arquivo criado |
|---|---|---|
| skill_com_nome | 0/3 | `skills/guia.md` (3 de 3) |
| skill_sem_nome | 0/3 | `guias.md` (3 de 3) |

Nas seis execuções o modelo fez uma única chamada, `create_file`, e o conteúdo estava certo. A falha é de nome e de caminho. Citar a skill fez o modelo pôr o arquivo numa pasta `skills/`, e sem citá-la ele trocou o nome pedido por `guias.md`. Ou seja: nesta tarefa, a skill não ajuda, e a própria palavra "skill" puxa o arquivo para o lugar errado. Um próximo passo seria uma variante que peça o caminho explicitamente (`na raiz do projeto`) para separar as duas causas.

**Conjunto `teste` com a ferramenta `fetch` no agente** (a ferramenta e a regra no prompt são as únicas mudanças):

| | Antes | Com `fetch` |
|---|---|---|
| `teste`, 3 repetições | 27/27 | 24/27 |
| `contar_rs` + `achar_nome_teste`, 6 repetições cada | 9/12 | 10/12 |
| tokens de entrada por execução (média) | 8306 | 8968 |

A primeira rodada caiu em duas tarefas, `contar_rs` e `achar_nome_teste`. Nas falhas, o modelo chamou `find_files` com `pattern "."` em vez de `ext "rs"`, ou desistiu da busca cedo, e em nenhuma chamou `fetch`. Repetidas seis vezes, as duas tarefas não pioraram (10/12 contra 9/12), então a queda é variação de um modelo pequeno nessas tarefas, que já oscilavam entre 1/3 e 3/3 entre rodadas. O que a ferramenta custa de verdade é o prompt maior, cerca de 8% a mais em tokens de entrada. Uma regressão menor que a variação dessas tarefas não aparece com tão poucas repetições.

**`find_files` com o reparo de extensão** (`*.rs` e `.rs` viram `ext`; padrão só de curingas devolve um erro que ensina `ext`), `contar_rs` e `achar_nome_teste` com 6 repetições cada:

| Tarefa | Com `fetch` | Com o reparo |
|---|---|---|
| achar_nome_teste | 6/6 | 6/6 |
| contar_rs | 4/6 | 5/6 |

Resultado inconclusivo para o que o reparo ataca. Nas cinco execuções boas o modelo usou `ext`; a única falha foi outra (buscou `"status"` e respondeu 1 arquivo), e o padrão `"."`, que causou as falhas das rodadas anteriores, não apareceu. O reparo está coberto por testes, mas a medição com o modelo real não distingue 5/6 de 4/6.

**Conjunto `teste` com `search`, `fetch` e o reparo do `find_files` no agente**, 3 repetições:

| | Só `fetch` | Com `search` e o reparo |
|---|---|---|
| passou | 24/27 | 27/27 |
| tokens de entrada por execução (média) | 8968 | 8825 |

As tarefas de uma única chamada custam cerca de 480 tokens a mais de entrada (a descrição de mais uma ferramenta). A diferença de 24/27 para 27/27 vem de `contar_rs` e `achar_nome_teste`, as duas tarefas que oscilam de uma rodada para outra, então não atribuo a melhora a nenhuma das mudanças.

**Cadeia de pesquisa, uma execução, não é uma medição**: com um servidor SearXNG simulado (resultados apontando para páginas reais da Wikipédia), o modelo `nemotron-3-nano:4b-mlx` chamou `search`, escolheu uma página, chamou `fetch` e devolveu um resumo coerente. Cada passo pediu confirmação. A busca com um provedor real (SearXNG de verdade ou Brave com chave) ainda não foi testada: o formato do Brave foi conferido na documentação oficial, mas nenhuma chamada real foi feita.
