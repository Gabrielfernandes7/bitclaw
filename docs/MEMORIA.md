# Arquitetura de Memória e Recuperação de Conhecimento do BrickBot

**Documento de proposta técnica**
**Status:** Fases 0 a 3 implementadas e medidas (ver seção 13); fases 4 a 7 aguardam evidência
**Projeto:** BrickBot
**Direção recomendada:** Agent-first, com arquitetura preparada para módulos de conhecimento

---

## 1. Resumo executivo

Este documento propõe uma evolução incremental da arquitetura do BrickBot para incorporar memória operacional, recuperação documental e, quando houver necessidade comprovada, conhecimento estruturado em grafos.

A recomendação central é **não implementar RAG, KAG ou GraphRAG imediatamente**. Antes disso, o projeto deve consolidar a instrumentação do harness, os contratos das ferramentas e a memória operacional da tarefa. Essas capacidades resolvem problemas diferentes e não devem ser agrupadas sob uma única abstração de memória.

A arquitetura recomendada é **Agent-first**: o BrickBot permanece um agente generalista, com núcleo pequeno em Rust, independente do modelo e capaz de operar sem infraestrutura de recuperação. Recursos de conhecimento entram como módulos opcionais, acessados por ferramentas bem definidas.

A sequência proposta é:

1. Memória operacional da execução.
2. Busca determinística no sistema de arquivos.
3. Índice lexical, como BM25.
4. Busca híbrida, quando a busca lexical for insuficiente.
5. RAG para recuperação e apresentação de contexto documental.
6. Grafo de conhecimento para problemas que realmente dependam de relações entre entidades.
7. KAG ou GraphRAG somente após avaliação de casos de uso que justifiquem sua complexidade.

O objetivo não é tornar o modelo pequeno artificialmente mais inteligente. É **reduzir a quantidade de decisões, contexto e operações que o modelo precisa administrar**, preservando a verificabilidade do resultado.

---

## 2. Objetivos

### 2.1. Objetivos principais

- Reduzir chamadas desnecessárias de ferramentas.
- Evitar releitura de arquivos e repetição de operações.
- Diminuir tokens de entrada e saída.
- Fornecer ao modelo apenas o contexto relevante para a tarefa.
- Manter o núcleo independente de provedor e modelo.
- Permitir que modelos pequenos, como Qwen 0.8B e Nemotron 4B, utilizem as mesmas capacidades fundamentais.
- Manter operações verificáveis e auditáveis.
- Permitir especializações futuras sem transformar o núcleo em um sistema monolítico.

### 2.2. Não objetivos

Nesta etapa, o projeto não pretende:

- Implementar um banco vetorial antes de demonstrar sua necessidade.
- Adotar um grafo de conhecimento como armazenamento universal.
- Treinar ou ajustar modelos antes de estabilizar o harness.
- Substituir ferramentas determinísticas por chamadas ao LLM.
- Tornar toda tarefa dependente de indexação.
- Prometer que um harness fará um modelo de 0,8B alcançar a capacidade geral de um modelo maior.

---

## 3. Princípios arquiteturais

### 3.1. Retirar decisões do modelo quando o código puder tomá-las

O modelo deve interpretar a intenção, resolver ambiguidades que exijam compreensão e produzir conteúdo. O código deve executar operações determinísticas, validar argumentos, impor limites e verificar resultados.

Exemplo: se o usuário pede para encontrar um arquivo pelo nome, o harness pode executar uma busca determinística. O modelo não precisa decidir entre várias ferramentas de navegação se o pedido já define a operação.

### 3.2. Separar estado operacional de conhecimento

Nem tudo que precisa ser lembrado é conhecimento documental.

| Tipo de informação | Exemplo | Mecanismo adequado |
|---|---|---|
| Estado operacional | Arquivos lidos, ações realizadas, próxima etapa | Memória de execução |
| Conhecimento documental | Conteúdo de PDFs, livros e documentação | Recuperação documental |
| Conhecimento relacional | Relação entre normas, conceitos e precedentes | Grafo de conhecimento, quando necessário |

Uma memória vetorial não deve ser usada para substituir o estado explícito de uma execução.

### 3.3. Recuperação não é raciocínio

Um mecanismo de recuperação localiza e seleciona informações. Ele não garante que o modelo as interprete corretamente, nem que a conclusão seja válida.

A arquitetura deve distinguir:
- Recuperação: quais fontes e trechos foram encontrados?
- Interpretação: o que esses trechos significam?
- Inferência: quais conclusões podem ser extraídas?
- Verificação: a conclusão é sustentada pelas fontes e pelas regras aplicáveis?

### 3.4. Recursos opcionais e independentes

O BrickBot deve continuar funcional sem RAG, embeddings ou grafo. Módulos adicionais precisam ter interfaces claras e não podem ser dependências obrigatórias do núcleo.

### 3.5. Medir antes de incorporar complexidade

Uma tecnologia só deve ser adotada quando uma classe de tarefas demonstrar uma limitação que ela possa resolver. A decisão deve ser baseada em avaliação própria, não apenas em benchmarks ou números de terceiros.

---

## 4. Conceitos e abordagens

### 4.1. Memória operacional

A memória operacional mantém o estado necessário para continuar uma tarefa sem reler todo o histórico.

Exemplos de informações:
- Arquivos localizados.
- Arquivos lidos e seus identificadores.
- Trechos relevantes já extraídos.
- Alterações realizadas.
- Resultado de verificações.
- Erros encontrados.
- Próxima operação pendente.

A memória operacional deve ser estruturada e compacta. Ela não precisa de embeddings para registrar que um arquivo já foi lido ou que uma alteração foi aplicada.

**Hipótese:** uma memória operacional explícita reduz repetição de ferramentas e consumo de contexto em tarefas com múltiplas etapas.

### 4.2. Busca determinística

Ferramentas como `find`, `tree`, `rg` e `grep` permitem localizar arquivos e conteúdo sem depender de inferência semântica.

Essa é a primeira camada de recuperação recomendada para repositórios e diretórios.

Exemplos:
- Encontrar arquivo por nome.
- Localizar uma função ou símbolo.
- Procurar uma expressão literal.
- Listar arquivos por extensão.
- Encontrar referências a uma configuração.

A busca determinística deve ser preservada mesmo após a introdução de RAG. Ela é previsível, barata e frequentemente suficiente para tarefas de desenvolvimento.

### 4.3. Índice lexical — BM25

BM25 é uma técnica de recuperação lexical que classifica documentos ou fragmentos de acordo com a correspondência entre os termos da consulta e o conteúdo indexado.

Pode ser útil quando:
- Há muitos arquivos ou documentos.
- A busca literal retorna resultados demais.
- É necessário ranquear resultados.
- O usuário utiliza termos presentes nos documentos.

BM25 não exige geração de embeddings. Pode ser uma etapa intermediária entre ferramentas de busca direta e busca semântica.

### 4.4. Busca semântica e busca híbrida

A busca semântica utiliza representações vetoriais para recuperar conteúdos relacionados por significado, mesmo quando não compartilham os mesmos termos.

A busca híbrida combina sinais lexicais e semânticos.

Possíveis vantagens:
- Encontrar trechos que expressam uma ideia sem repetir as palavras da consulta.
- Melhorar a recuperação em linguagem natural.
- Combinar precisão lexical com aproximação semântica.

Possíveis custos e riscos:
- Modelo de embedding adicional ou dependência de serviço externo.
- Armazenamento e manutenção de vetores.
- Latência de indexação e consulta.
- Resultados semanticamente próximos, mas factualmente irrelevantes.
- Consumo adicional de memória e recursos locais.

**Hipótese:** busca híbrida será útil quando a avaliação demonstrar falhas recorrentes da busca lexical em consultas por significado.

### 4.5. RAG — Retrieval-Augmented Generation

RAG combina recuperação de informações com geração de respostas. O sistema recupera trechos de fontes e os fornece ao modelo como contexto.

Fluxo conceitual:

1. Receber a consulta.
2. Identificar o escopo documental.
3. Recuperar documentos ou fragmentos relevantes.
4. Ranquear e filtrar os resultados.
5. Montar um contexto limitado.
6. Solicitar ao modelo uma resposta fundamentada.
7. Preservar referências às fontes.
8. Verificar se as afirmações estão apoiadas no material recuperado.

RAG é apropriado para tarefas que dependem de conteúdo documental maior do que o contexto disponível ou que exigem localizar evidências em várias fontes.

RAG não resolve automaticamente:
- Contradições entre documentos.
- Desatualização de fontes.
- Interpretação jurídica ou técnica incorreta.
- Ausência de evidência.
- Relações complexas entre entidades.
- Alucinações do modelo.

A qualidade depende da ingestão, fragmentação, recuperação, seleção de contexto e avaliação da resposta.

### 4.6. Knowledge Graph

Um grafo de conhecimento representa entidades e relações de forma explícita.

Exemplo conceitual:

- Entidade: Lei A.
- Relação: altera.
- Entidade: Lei B.
- Relação: regulamentada por.
- Entidade: Decreto C.

Um grafo é útil quando a tarefa exige percorrer relações explícitas, consultar dependências ou conectar informações distribuídas por várias fontes.

Não é necessário criar um grafo para todo documento. A extração de entidades e relações pode introduzir erros que precisam ser rastreados até as fontes originais.

### 4.7. KAG e GraphRAG

As siglas e implementações variam entre projetos e publicações. Neste documento:

- **KAG (Knowledge Augmented Generation):** abordagem que combina conhecimento estruturado, recuperação e geração, podendo incluir relações semânticas e raciocínio sobre conhecimento.
- **GraphRAG:** abordagem de recuperação aumentada por geração que utiliza grafos de conhecimento ou estruturas derivadas de grafos para recuperar contexto e relações.

Essas abordagens podem ser relevantes para perguntas que exigem conectar entidades, conceitos e documentos. Entretanto, não devem ser adotadas apenas por serem mais sofisticadas que RAG convencional.

**Observação sobre GAG:** a sigla GAG não possui um significado único e universal nesse contexto. Se for utilizada no projeto, sua definição operacional deverá ser registrada antes de compará-la com RAG, KAG ou GraphRAG.

---

## 5. Arquitetura proposta

### 5.1. Visão geral

```text
                    Usuário
                       |
                       v
                +--------------+
                |   BrickBot    |
                | Agent Core   |
                +--------------+
                       |
                       v
                +--------------+
                |   Harness    |
                | Orquestração |
                +--------------+
                  /     |      \
                 /      |       \
                v       v        v
        +-----------+ +------+ +----------------+
        | Execution | | Tools| | Knowledge      |
        | Memory    | |      | | Interface      |
        +-----------+ +------+ +----------------+
                             |
                  +----------+----------+
                  |          |          |
                  v          v          v
             +---------+ +--------+ +-----------+
             | Search  | |  RAG   | | Knowledge |
             | Lexical | |        | | Graph     |
             +---------+ +--------+ +-----------+
```

O núcleo conversa com interfaces estáveis. Implementações específicas podem ser substituídas sem exigir mudanças no agente.

### 5.2. Camada 1 — Execution Memory

Responsabilidade: manter o estado operacional de cada tarefa.

Estrutura conceitual:

```json
{
  "task_id": "task-001",
  "goal": "Localizar e alterar uma configuração",
  "artifacts": [
    {
      "path": "config.toml",
      "status": "read",
      "content_hash": "..."
    }
  ],
  "actions": [
    {
      "tool": "read_file",
      "status": "success"
    }
  ],
  "changes": [],
  "verification": {
    "status": "pending"
  },
  "next_step": "edit_config"
}
```

O formato é ilustrativo. O esquema definitivo deve refletir as estruturas existentes no BrickBot.

Requisitos:
- Atualização após cada operação relevante.
- Limite de tamanho.
- Identificação de artefatos por caminho e, quando possível, hash.
- Separação entre estado confirmado e intenção.
- Recuperação após falhas.
- Não registrar como concluída uma ação que não foi verificada.

### 5.3. Camada 2 — Knowledge Retrieval

Responsabilidade: recuperar conteúdo externo ou documental para uma tarefa.

A interface deve permitir diferentes implementações:
- Busca por nome e caminho.
- Busca lexical.
- Busca semântica.
- Busca híbrida.
- Recuperação em grafo.

O agente não deve depender de conhecer os detalhes internos de cada mecanismo.

### 5.4. Camada 3 — Knowledge Graph

Responsabilidade: representar relações que não são adequadamente expressas por uma lista de trechos recuperados.

Requisitos potenciais:
- Entidades com identificadores estáveis.
- Relações tipadas.
- Proveniência de cada afirmação.
- Referência ao documento e trecho de origem.
- Data de extração e versão da fonte.
- Possibilidade de corrigir ou remover relações.
- Distinção entre relação extraída e relação verificada.

Essa camada deve permanecer opcional.

---

## 6. Estratégia incremental de implementação

### Fase 0 — Consolidar o harness

Antes de introduzir recuperação avançada:
- Instrumentar chamadas de ferramentas.
- Medir tokens de entrada e saída.
- Medir latência e memória.
- Separar chamadas do modelo de operações executadas diretamente pelo código.
- Validar argumentos e resultados das ferramentas.
- Manter conjuntos de treino e teste separados.

**Critério de saída:** linha de base reproduzível para Qwen 0.8B e Nemotron 4B.

### Fase 1 — Memória operacional

Implementar estado explícito da tarefa:
- Arquivos encontrados.
- Arquivos lidos.
- Ações realizadas.
- Alterações aplicadas.
- Verificações executadas.
- Próxima etapa.

**Hipótese:** a memória reduz releituras e chamadas repetidas em tarefas de múltiplas etapas.

**Métricas:** chamadas repetidas, tokens por tarefa, taxa de sucesso e latência.

### Fase 2 — Busca determinística melhorada

Consolidar ferramentas de busca:
- `find_files`
- `grep_files` ou integração com `rg`
- `list_dir`
- `read_file`
- Busca por símbolo, quando aplicável.

As ferramentas devem devolver resultados compactos, com caminhos e linhas relevantes.

**Critério de saída:** tarefas de localização e navegação passam a ter resultados reproduzíveis sem depender de busca semântica.

### Fase 3 — Índice lexical

Avaliar BM25 ou mecanismo lexical equivalente.

Começar com um escopo pequeno e explícito, como um projeto ou diretório selecionado.

Medir:
- Precisão dos primeiros resultados.
- Cobertura dos documentos relevantes.
- Latência de indexação e consulta.
- Custo de armazenamento.
- Frequência de atualização necessária.

**Critério de saída:** demonstrar ganho em relação à busca determinística nas tarefas selecionadas.

### Fase 4 — Busca híbrida

Adicionar embeddings somente se houver evidência de que a busca lexical não recupera conteúdos relevantes por diferença de vocabulário ou formulação.

Avaliar separadamente:
- Busca lexical.
- Busca semântica.
- Busca híbrida.

Não assumir que a combinação será melhor em todos os conjuntos de consulta.

### Fase 5 — RAG

Implementar montagem de contexto a partir dos resultados recuperados.

Requisitos:
- Limite de tokens ou caracteres.
- Deduplicação de trechos.
- Identificação da fonte.
- Preservação de caminho, página ou localização.
- Política para fontes conflitantes.
- Resposta que reconheça ausência de evidência.
- Verificação de afirmações contra os trechos recuperados.

O RAG deve ser acionado apenas quando a tarefa exigir conhecimento documental. Tarefas simples de manipulação de arquivos não devem pagar o custo de recuperação.

### Fase 6 — Grafo de conhecimento

Selecionar um caso de uso em que relações explícitas sejam necessárias.

Começar com um domínio limitado. Não construir um grafo universal.

Cada relação deve manter proveniência e permitir inspeção da fonte original.

### Fase 7 — KAG ou GraphRAG

Somente após demonstrar que:
- RAG convencional não responde adequadamente às perguntas selecionadas.
- As tarefas dependem de relações entre múltiplas entidades ou documentos.
- O grafo melhora a recuperação ou a qualidade das respostas.
- O ganho compensa a complexidade de ingestão, atualização e manutenção.

---

## 7. Avaliação experimental

### 7.1. Conjuntos de tarefas

O conjunto de avaliação deve conter tarefas distintas, por exemplo:

| Categoria | Exemplo de tarefa |
|---|---|
| Navegação | Encontrar arquivo por nome |
| Busca lexical | Localizar função por identificador |
| Busca semântica | Encontrar trecho que descreve determinado comportamento |
| Leitura | Extrair informação de arquivo |
| Síntese | Resumir conteúdo de vários documentos |
| Evidência | Responder com referência ao trecho de origem |
| Atualização | Detectar que um documento foi alterado |
| Relações | Identificar conexão entre entidades |
| Execução | Criar script e executá-lo |
| Recuperação | Corrigir caminho inexistente |

O conjunto inicial pode ser pequeno, mas deve crescer gradualmente. Repetições da mesma tarefa medem variabilidade, não diversidade.

### 7.2. Métricas

| Métrica | Objetivo |
|---|---|
| Taxa de sucesso | Verificar se a tarefa foi concluída corretamente |
| Precisão da recuperação | Medir relevância dos resultados recuperados |
| Cobertura da recuperação | Verificar se os documentos relevantes foram encontrados |
| Chamadas de ferramentas | Medir operações solicitadas pelo modelo |
| Operações determinísticas | Medir trabalho executado pelo harness |
| Tokens de entrada | Medir contexto consumido |
| Tokens de saída | Medir geração |
| Latência | Medir tempo total |
| Memória | Medir pico de consumo |
| Repetições | Detectar operações redundantes |
| Fidelidade às fontes | Verificar se as respostas são sustentadas pelos documentos |
| Atualização | Medir comportamento após alteração ou remoção de fontes |

### 7.3. Comparações obrigatórias

Quando aplicável, comparar:

1. Harness sem memória adicional.
2. Harness com memória operacional.
3. Busca determinística.
4. Busca lexical.
5. Busca semântica.
6. Busca híbrida.
7. RAG.
8. Grafo ou GraphRAG em tarefas relacionais.

Utilizar as mesmas tarefas, modelos e condições sempre que possível.

### 7.4. Critério de adoção

Uma camada nova só deve ser incorporada quando:
- Resolver uma falha identificada.
- Melhorar o conjunto de teste.
- Não introduzir regressões inaceitáveis.
- Ter custo operacional conhecido.
- Permitir inspeção e diagnóstico dos resultados.

---

## 8. Restrições do ambiente local

O ambiente de referência é um MacBook com Apple Silicon e 16 GB de memória unificada.

Consequências para o projeto:
- Evitar serviços residentes desnecessários.
- Não manter múltiplos modelos carregados sem necessidade.
- Priorizar busca lexical antes de embeddings.
- Considerar o custo de indexação e atualização.
- Limitar o contexto enviado ao modelo.
- Medir memória real durante inferência e recuperação.
- Permitir que os módulos de conhecimento sejam desativados.

A arquitetura não deve presumir que um banco vetorial ou um modelo de embeddings estará sempre carregado na memória.

---

## 9. Riscos e mitigação

| Risco | Consequência | Mitigação |
|---|---|---|
| Fragmentação inadequada | Trechos perdem contexto | Avaliar estratégias de chunking |
| Recuperação irrelevante | Resposta incorreta | Reranking, filtros e avaliação |
| Fonte desatualizada | Conhecimento obsoleto | Hashes, versões e reindexação |
| Grafo com relações falsas | Inferência incorreta | Proveniência e validação |
| Contexto excessivo | Mais tokens e confusão | Orçamento de contexto |
| Indexação cara | Lentidão e consumo de recursos | Escopo limitado e indexação incremental |
| Dependência de embeddings | Mais infraestrutura | Busca lexical como fallback |
| Memória operacional incorreta | Continuação inconsistente | Estados confirmados e verificação |
| Excesso de abstração | Complexidade no núcleo | Interfaces pequenas e módulos opcionais |

---

## 10. Decisões arquiteturais recomendadas

1. Manter o BrickBot Agent-first.
2. Preservar o núcleo Rust independente de modelo.
3. Implementar memória operacional antes de RAG.
4. Consolidar ferramentas determinísticas de busca.
5. Avaliar BM25 antes de introduzir embeddings.
6. Implementar RAG como módulo opcional.
7. Não adotar banco vetorial sem necessidade medida.
8. Não adotar grafo de conhecimento como armazenamento universal.
9. Exigir proveniência para informações recuperadas e relações extraídas.
10. Manter o modelo responsável pela interpretação, e o código responsável por validação, execução e limites.
11. Avaliar cada nova camada com tarefas de teste independentes.
12. Não confundir redução de chamadas do modelo com redução de trabalho total do sistema.

---

## 11. Questões ainda abertas

Estas decisões dependem de validação e não devem ser tratadas como resolvidas:

- O BrickBot será prioritariamente generalista, de pesquisa, jurídico ou modular?
- A memória operacional será mantida apenas durante a tarefa ou persistirá entre sessões?
- Quais formatos documentais serão suportados inicialmente?
- O índice será por projeto, diretório ou coleção documental?
- Qual estratégia de chunking preserva melhor o contexto dos documentos?
- Haverá modelo de embeddings local? Qual o custo de memória e latência?
- Como serão tratadas fontes conflitantes e versões diferentes?
- Quais tarefas realmente justificam um grafo?
- O que significará operacionalmente GAG no vocabulário do projeto, caso o termo seja adotado?

---

## 12. Conclusão

A evolução recomendada não começa com RAG, KAG ou GraphRAG. Começa com uma separação rigorosa entre execução, estado operacional e conhecimento.

O BrickBot deve reduzir o trabalho que o modelo precisa realizar, sem esconder operações, comprometer a verificabilidade ou criar dependências desnecessárias.

A direção proposta é:

**Agent-first, memória operacional explícita, busca determinística como base e recuperação avançada como capacidade opcional.**

RAG entra quando a busca simples não for suficiente. Grafos entram quando as relações entre entidades forem parte essencial da tarefa. KAG e GraphRAG entram somente quando houver evidência de que resolvem problemas que RAG convencional não resolve satisfatoriamente.

O objetivo final é um agente local eficiente, extensível e independente de modelo, capaz de aproveitar SLMs sem exigir que eles administrem sozinhos toda a complexidade do ambiente.

---

## 13. Implementação e medições

Medições sem modelo (`cargo run --release --example retrieval_eval`), projeto de exemplo (6 com resposta, 4 sem):

| recuperador | top1 | top3 | MRR | indevidas | car./pista |
|---|---|---|---|---|---|
| symbols | 3/6 | 5/6 | 0.67 | 0/4 | 161 |
| bm25 | 5/6 | 6/6 | 0.89 | 0/4 | 180 |
| symbols+bm25 | 4/6 | 6/6 | 0.83 | 0/4 | 317 |

Código do próprio BrickBot (`src/`, 16 com resposta, 3 sem):

| recuperador | top1 | top3 | MRR | indevidas | car./pista |
|---|---|---|---|---|---|
| symbols | 10/16 | 15/16 | 0.75 | 0/3 | 643 |
| bm25 | 12/16 | 15/16 | 0.85 | 0/3 | 455 |
| symbols+bm25 | 10/16 | 15/16 | 0.76 | 0/3 | 1101 |

Com modelo real, `teste` (3 repetições por tarefa), nemotron-3-nano:4b-mlx: **21/27**. Configuração: working tree atual (`retrieval = ["symbols"]`, `note` e `dedup` desligados). Igual, tarefa a tarefa, à base em `dreams/base-teste.tsv`: `apagar_vago` 0/3 e `calculo_teste` 0/3 nos dois; o resto 3/3. Arquivo: `dreams/new-teste-rerun.tsv`.

Ainda não medido com modelo: `retrieval = ["bm25"]`, `note = true` e `dedup = true`. Os arquivos `dreams/new-teste.tsv` e `dreams/new-treino.tsv` não têm a configuração registrada e não entram nesta tabela até isso ser confirmado.

Com modelo real, nemotron-3-nano:4b-mlx, REPEATS=3, `bm25` contra `symbols`:

| conjunto | symbols | bm25 |
|---|---|---|
| treino | 42/45 | 42/45 |
| teste | 21/27 | 21/27 |

Por tarefa, os resultados são idênticos nos dois conjuntos. Arquivos: `dreams/{symbols,bm25}-{treino,teste}-nemotron.tsv`.

Depois de três regras novas no prompt (pedido vago de apagar vira pergunta; contar arquivos usa `find_files` com `ext`; as pistas do índice não são resultado de busca) e de o `eval.sh` passar a aprovar o `run_python` do `calculo_teste`, o mesmo modelo, REPEATS=3, com a recuperação desligada (`retrieval = []`):

| conjunto | symbols | bm25 | desligada |
|---|---|---|---|
| treino | 38/45 | não medido | **43/45** |
| teste | 23/27 | 19/27 | **26/27** |

Diferenças por tarefa, `symbols` contra desligada: `achar_nome_teste` 0/3 contra 3/3, `achar_arquivo` 0/3 contra 3/3, `navegar_real` 0/3 contra 2/3, `navegar_cor` 2/3 contra 3/3 e `achar_funcao` 3/3 contra 2/3. Em `achar_nome_teste` com `symbols`, o modelo respondeu "a busca não achou nada" sem chamar ferramenta alguma, com 160 caracteres de pistas anexadas. Os logs das outras tarefas que falharam não foram lidos. Com `bm25`, `achar_nome_teste` melhora (1/3), mas `busca_conteudo_teste` cai de 3/3 para 0/3.

Decisão: o agente embutido (`agents/brickbot.toml`) passa a `retrieval = []`. O padrão da biblioteca, sem a chave, continua `symbols`. Vale só para nemotron-3-nano:4b-mlx. O qwen3.5:0.8b-mlx só rodou na linha de base, com uma repetição, e não foi remedido com as regras novas. A recuperação sem modelo (tabelas acima) continua válida para comparar recuperadores entre si, mas não prevê o efeito no modelo. Arquivos: `dreams/prompt2-{symbols,off}-{treino,teste}-nemotron.tsv` e `dreams/prompt2-bm25-teste-nemotron.tsv`.

Memória da sessão, conjunto `memoria` (REPEATS=3), com `note = true` e com `dedup = true`, um de cada vez:

| modelo | base | note | dedup |
|---|---|---|---|
| qwen3.5:0.8b-mlx | 6/9 (`memoria_editar_depois` 0/3) | 6/9 (0/3) | 6/9 (0/3) |
| nemotron-3-nano:4b-mlx | 9/9 | 9/9 | 9/9 |

Nenhuma das duas muda o resultado com estes modelos e tarefas. Padrão continua desligado (`note = false`, `dedup = false`). Arquivos: `dreams/note-memoria.tsv`, `dreams/dedup-memoria.tsv`.


---

## Referências conceituais

Este documento é uma proposta arquitetural. As medições próprias estão na seção 13; as definições e hipóteses restantes deverão ser validadas durante a implementação.

- **RAG:** Retrieval-Augmented Generation.
- **BM25:** função de ranqueamento para recuperação lexical.
- **Knowledge Graph:** representação de entidades e relações.
- **KAG:** Knowledge Augmented Generation; termo usado por diferentes trabalhos com variações de implementação.
- **GraphRAG:** recuperação aumentada por geração baseada em grafos.
- **GAG:** sigla ambígua neste contexto; requer definição operacional antes de ser usada como categoria arquitetural.
