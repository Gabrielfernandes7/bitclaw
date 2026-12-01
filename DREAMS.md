# DREAMS

Lembrança do trabalho de BM25 e memória da sessão (Fases 0 a 3 de `docs/MEMORIA.md`), para continuar depois. Medido em 2026-11-28. As rodadas brutas estão em `dreams/` (TSV do `scripts/eval.sh`).

## O que existe (não commitado ainda)

- `src/core/memory.rs`: `WorkMemory`, memória operacional (lido, alterado, falhou, recusado, por que parou). `[memory] note` e `[memory] dedup`, ambos `false` por padrão.
- `src/toolkit/fs/bm25.rs` (`Bm25Index`, com tradução PT→EN de termos comuns) e `src/toolkit/fs/mentions.rs` (`FileMentions`).
- `retrieval = [...]` em `agents/brickbot.toml`, padrão `["symbols"]`.
- `examples/retrieval_eval.rs` (avaliação sem modelo), `scripts/eval_compare.sh`, conjunto `TASK_SET=memoria` no `eval.sh`.
- `docs/MEMORIA.md` seção 13 ainda é `<!-- PREENCHER COM OS RESULTADOS -->`.

## Testes

`cargo test`: 329 + 205 (2 ignorados) + 4 passam, 0 falhas.

## Recuperação sem modelo (`cargo run --release --example retrieval_eval`)

Projeto de exemplo (6 com resposta, 4 sem):

| recuperador | top1 | top3 | MRR | indevidas | car./pista |
|---|---|---|---|---|---|
| symbols | 3/6 | 5/6 | 0.67 | 0/4 | 161 |
| bm25 | 5/6 | 6/6 | 0.89 | 0/4 | 180 |
| symbols+bm25 | 4/6 | 6/6 | 0.83 | 0/4 | 317 |

`src/` do BrickBot (16 com resposta, 3 sem):

| recuperador | top1 | top3 | MRR | indevidas | car./pista | montar ms |
|---|---|---|---|---|---|---|
| symbols | 10/16 | 15/16 | 0.75 | 0/3 | 643 | 19.0 |
| bm25 | 12/16 | 15/16 | 0.85 | 0/3 | 455 | 24.1 |
| symbols+bm25 | 10/16 | 15/16 | 0.76 | 0/3 | 1101 | 26.2 |

Leitura: BM25 sozinho é o melhor nos dois conjuntos, com pista menor que a soma. Juntar os dois piora o top1.

## Com modelos reais (`REPEATS=3`, `base` → `new`)

Não ficou registrado qual configuração exata é o `new` (a comparação foi da sessão apagada). Conferir antes de citar.

| modelo | treino | teste | chamadas (treino) | tok_in (treino) |
|---|---|---|---|---|
| qwen3.5:0.8b-mlx | 21/45 → 24/45 | 19/27 → 18/27 | 2,13 → 1,78 | 11341 → 10118 |
| nemotron-3-nano:4b-mlx | 41/45 → 42/45 | 21/27 → **incompleto** (só 3/3) | 1,58 → 1,64 | 10452 → 10847 |

Destaques do qwen 0.8B: `criar_py` 2/3→3/3, `ler_responder` 1/3→3/3, `pedir_comando` com 3→1 chamadas; `apagar_vago` 2/3→1/3 e `persona_teste` 0→4 chamadas pioraram. Sempre 0/3: `corrigir_py`, `git_status`, `navegar_cor`, `navegar_real`, `renomear`, `contar_rs`. Nemotron: `achar_funcao` 2,33→4 chamadas; `navegar_real` 0/3 nos dois.

Conjunto `memoria`, só a base:

| modelo | memoria_reler | memoria_editar_depois | memoria_continuar |
|---|---|---|---|
| qwen3.5:0.8b-mlx | 3/3 | 0/3 | 3/3 |
| nemotron-3-nano:4b-mlx | 3/3 | 3/3 | 3/3 |

## Próximos passos

1. Rodar de novo o `new-teste` do nemotron (ficou pela metade).
2. Rodar `TASK_SET=memoria` com `note = true` e com `dedup = true`, um de cada vez, e comparar com `dreams/base-memoria.tsv`. Alvo: `memoria_editar_depois` no 0.8B.
3. Rodar treino/teste com `retrieval = ["bm25"]` contra `["symbols"]`; trocar o padrão só se o conjunto `teste` não piorar.
4. Preencher a seção 13 de `docs/MEMORIA.md` com estes números.
5. Commits pequenos e verdes (inglês, sem co-autor).

## Log (2026-11-29)

- `cargo test`: 329 + 205 (2 ignorados) + 4 passam, 0 falhas.
- `retrieval_eval` reexecutado: números idênticos aos da tabela acima.
- Nemotron (`nemotron-3-nano:4b-mlx`), `TASK_SET=teste`, `REPEATS=3`, rodada nova em `dreams/new-teste-rerun.tsv`: **21/27**. Por tarefa, bate exatamente com a base em `dreams/base-teste.tsv` (mesmas 3 execuções por tarefa): `apagar_vago` 0/3 e `calculo_teste` 0/3 nos dois, o resto 3/3. Logo, para o nemotron esta rodada **não mostra mudança** em relação à base.
- Ainda aberto: qual configuração é o `new` da seção 13 de `docs/MEMORIA.md`. Até confirmar, a seção segue com o marcador.

## Parecer

1. Não trocar o padrão de recuperação. O BM25 ganha do `symbols` sem modelo (top1 12/16 contra 10/16), mas ainda não foi medido com modelo real; trocar o padrão sem isso é aposta.
2. Medir `retrieval = ["bm25"]` contra `["symbols"]` com modelo, nos conjuntos `treino` e `teste`, antes de decidir.
3. Rodar `TASK_SET=memoria` com `note = true` e com `dedup = true`, um de cada vez, alvo `memoria_editar_depois` no qwen 0.8B (base: 0/3).
4. Só depois preencher a seção 13 de `docs/MEMORIA.md`, citando a configuração exata de cada rodada.
5. Commits pequenos, em inglês e sem co-autor: primeiro o log e a rodada do nemotron, depois o BM25 se passar nas medições.

## Recuperação com modelo: bm25 × symbols (nemotron-3-nano:4b-mlx, REPEATS=3)

- `treino`: symbols 42/45, bm25 42/45. Idênticos por tarefa (`navegar_real` 0/3 nos dois).
- `teste`: symbols 21/27, bm25 21/27. Idênticos por tarefa (`apagar_vago` e `calculo_teste` 0/3 nos dois).
- Arquivos: `dreams/{symbols,bm25}-{treino,teste}-nemotron.tsv`.
- Leitura: com este modelo, trocar a recuperação não muda o resultado da tarefa. A diferença do BM25 aparece na localização sem modelo (top1 12/16 contra 10/16), não no passe/falha final. Não trocar o padrão só por isso; manter `symbols` até haver medida de custo de contexto que justifique.

## Memória da sessão: note e dedup (conjunto `memoria`, REPEATS=3)

- `note = true`: qwen 0.8B 6/9 (`memoria_editar_depois` 0/3 igual à base); nemotron 9/9. Idêntico por tarefa à base.
- `dedup = true`: qwen 0.8B 6/9 (`memoria_editar_depois` 0/3); nemotron 9/9. Idêntico por tarefa à base.
- Arquivos: `dreams/note-memoria.tsv`, `dreams/dedup-memoria.tsv`.
- Leitura: nenhuma das duas muda o resultado com estes modelos e estas tarefas. O alvo `memoria_editar_depois` no qwen continua 0/3. Mantém `note = false` e `dedup = false` por padrão. Não há ganho medido que justifique ligar.
- Próximo passo, se quiser insistir no alvo: olhar o log de uma falha do qwen em `memoria_editar_depois` para ver onde o turno quebra, antes de mudar código.

## Diagnóstico: qwen 0.8B em memoria_editar_depois (0/3, igual com note e dedup)

Logs em `/var/folders/tv/23lgfh851p7ft5dt6ntwmtk40000gn/T//brickbot-eval.hjlteC/qwen3.5:0.8b-mlx/memoria_editar_depois/run{1,2,3}.log`.

- O arquivo é `valores.py`. O modelo lê `./values.py` (nome em inglês), que não existe. O `list_dir` mostra `valores.py`, e mesmo assim ele não usa esse nome.
- Turno 1: responde "O valor de x é 10" (certo seria 5) sem ter lido o arquivo. A resposta está errada e é inventada.
- Turno 2: `edit_file ./values.py` falha, depois `create_file ./values.py` cria um arquivo novo com o nome errado. Em nenhuma das três rodadas o `valores.py` é editado.
- Em uma rodada (run2) o modelo inventa também `./src/values.py`.
- `note` e `dedup` não atuam: a falha está antes de qualquer resultado ser lembrado.
- `Tool::repair` não conserta: só cobre arquivo com o mesmo nome (`read_file` com um só candidato). Aqui o nome é diferente (valores → values).
- Não verificado: a causa (tradução do nome pelo modelo, não pelo harness). Para confirmar: repetir a tarefa com o arquivo chamado `values.py` (controle). Se passar, o problema é o nome em português.
