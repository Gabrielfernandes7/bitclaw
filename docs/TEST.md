# Testes

## Testes unitários

`cargo test` roda os testes de cada módulo (blocos `#[cfg(test)]` e arquivos `tests.rs`). Não usam rede nem modelo real: o modelo é um falso com respostas roteirizadas.

## Teste de fronteira

`tests/architecture.rs` lê o código-fonte e verifica a regra de dependência de `docs/ARCHITECTURE.md`: o core não cita adaptadores nem o toolkit. Uma mudança que quebre a regra falha no `cargo test`.

## Agente de prova

`cargo run --example legalclaw` roda um agente construído só com a API pública do core. Se ele deixar de compilar, a API pública mudou.

## Avaliação com modelos reais

`scripts/eval.sh` roda tarefas com um modelo do Ollama e confere o resultado no disco. Não entra no `cargo test`, porque depende do modelo instalado e demora. Critérios e conjuntos de tarefas em `docs/AVALIACAO.md`.

## Teste manual

Mudanças de interface pedem teste manual com `cargo run`. Se mexerem no mascote ou nas cores, teste no Terminal.app e no iTerm2, que tratam as imagens e os blocos de forma diferente.
