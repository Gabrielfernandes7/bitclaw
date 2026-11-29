# DREAMS

Lembrança do trabalho de BM25 e memória da sessão (Fases 0 a 3 de `docs/MEMORIA.md`), para continuar depois. Medido em 2026-11-28. As rodadas brutas estão em `dreams/` (TSV do `scripts/eval.sh`).

## O que existe (não commitado ainda)

- `src/core/memory.rs`: `WorkMemory`, memória operacional (lido, alterado, falhou, recusado, por que parou). `[memory] note` e `[memory] dedup`, ambos `false` por padrão.
- `src/toolkit/fs/bm25.rs` (`Bm25Index`, com tradução PT→EN de termos comuns) e `src/toolkit/fs/mentions.rs` (`FileMentions`).
- `retrieval = [...]` em `agents/bitclaw.toml`, padrão `["symbols"]`.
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

`src/` do BitClaw (16 com resposta, 3 sem):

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
