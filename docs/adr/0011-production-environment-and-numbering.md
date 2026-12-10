# 0011 — Ambiente por emitente, numeração por ambiente e recriação de `nota`

- **Status:** proposto
- **Data:** 2026-12-10
- **Decisores:** Felipe CN

## Contexto
A [spec 0008](../specs/0008-production-environment/spec.md) liga a Produção da SEFAZ-SP no app. As exigências que pesam nesta decisão são:
- cada emitente está em Homologação ou em Produção e pode trocar (R1, R3, R5);
- a série e o próximo número são guardados por emitente e ambiente, e o mesmo (série, número) pode existir nos dois ambientes (R2, CA2);
- a consulta, o cancelamento e a CC-e de uma nota usam o ambiente **da nota**, não o atual do emitente (R6);
- os dados de quem já usa o app precisam passar intactos pela migração (CA1).

O esquema de hoje impede isso:
- `empresa.ambiente` tem `CHECK (ambiente = 'homologacao')` (`0002_empresas.sql`).
- A série e o próximo número são colunas de `empresa` (`0004`).
- `nota` tem `UNIQUE (empresa_id, serie, numero)` como restrição de tabela (`0006`) e não registra o ambiente.

O SQLite não altera um `CHECK` nem remove um `UNIQUE` de tabela no lugar. A [ADR 0010](0010-cancellation-table-and-derived-status.md) evitou recriar `nota` pelos mesmos obstáculos: `tentativa`, `cancelamento` e `carta_correcao` apontam para ela; o app abre o banco com `foreign_keys = ON`; e o sqlx roda cada migração numa transação, onde `PRAGMA foreign_keys = OFF` não tem efeito. Para `empresa`, há quatro tabelas filhas.

O padrão de negócio vem do Emissor de NFS-e (ADR 0006 daquele projeto): ambiente por emitente, trocável, com numeração separada por ambiente e série.

## Opções consideradas
1. **Recriar `nota` com o ambiente na unicidade, trocar a coluna de `empresa` e criar `numeracao`, tudo numa migração transacional com `defer_foreign_keys`.**
   - Prós:
     - cumpre o R2 como está na spec;
     - a nota carrega o próprio ambiente, então o roteamento (R6) e o filtro da lista (R11) leem uma coluna;
     - a numeração fica num lugar só, por emitente e ambiente;
     - a migração é atômica: se sobrar violação de chave estrangeira, o commit falha e nada muda.
   - Contras: é a primeira recriação de tabela do projeto, e depende de como o SQLite conta violações adiadas no `DROP TABLE`. Pede teste de migração com dados reais de todas as tabelas filhas.
2. **Só migrações aditivas, proibindo o mesmo (série, número) nos dois ambientes.**
   - Prós: nenhuma tabela é recriada.
   - Contras:
     - muda o R2 e o CA2 da spec aprovada;
     - quem continua a numeração de outro emissor em Produção na série 1 esbarra nas notas de teste;
     - o `UNIQUE` antigo continuaria valendo sobre os dois ambientes.
3. **Recriar com `-- no-transaction` e `PRAGMA foreign_keys = OFF`** (os 12 passos da documentação do SQLite).
   - Prós: é o procedimento oficial, sem depender das violações adiadas.
   - Contras:
     - uma falha no meio deixa o banco do usuário pela metade;
     - o pragma muda o estado de uma conexão do pool;
     - o `foreign_key_check` só informa, não desfaz.
4. **Derivar o ambiente da nota do `tpAmb` do XML guardado.**
   - Prós: nenhuma coluna nova em `nota`.
   - Contras:
     - não resolve a unicidade;
     - obriga a ler XML em toda listagem e filtro.

## Decisão
Escolhemos a **opção 1**. O usuário a escolheu em 2026-12-10 para manter o R2 da spec.

**Esquema (migração `0010_ambiente_producao.sql`, numa só transação do sqlx).** Começa com `PRAGMA defer_foreign_keys = ON`, para que as chaves estrangeiras sejam conferidas só no commit, e segue:
- **`empresa`:** `DROP COLUMN ambiente`, depois `ADD COLUMN ambiente TEXT NOT NULL DEFAULT 'homologacao' CHECK (ambiente IN ('homologacao','producao'))`. O SQLite aceita `DROP COLUMN` quando o `CHECK` é da própria coluna. `empresa` não é recriada.
- **`numeracao`:** `numeracao(empresa_id → empresa, ambiente, serie, proximo_numero, PRIMARY KEY (empresa_id, ambiente))`, com os mesmos `CHECK` de faixa. É preenchida com a numeração atual como `homologacao`. Em seguida, `empresa.serie` e `empresa.proximo_numero` saem com `DROP COLUMN`. Linha ausente vale série 1, próximo número 1.
- **`nota`**, recriada:
  1. copia para `nota_copia`;
  2. `DROP TABLE nota`;
  3. `CREATE TABLE nota` com o nome final, `ambiente TEXT NOT NULL CHECK (…)` e `UNIQUE (empresa_id, ambiente, serie, numero)`;
  4. reinsere as linhas com os mesmos `id` e `ambiente = 'homologacao'`;
  5. `DROP TABLE nota_copia`;
  6. recria o índice por situação.

  O `DELETE` implícito do `DROP TABLE` soma as violações adiadas, e a reinserção na tabela de nome `nota` as desconta. As filhas referenciam `nota` pelo nome e continuam válidas.

**Ambiente das notas antigas.** É `homologacao`. Isso é exato, porque o `CHECK` antigo garantia que todo emitente estava em homologação.

**Roteamento.** A emissão e o status usam `empresa.ambiente`. A consulta, o cancelamento e a CC-e usam `nota.ambiente`, que dá tanto o `tpAmb` quanto o endereço.

**Troca de ambiente.** É gravada numa transação `BEGIN IMMEDIATE` com a auditoria, e é recusada se o emitente tem envio sem resposta em qualquer ambiente (nota, cancelamento ou CC-e).

Esta ADR complementa as ADRs [0009](0009-notes-in-db-and-app-idempotency.md) e [0010](0010-cancellation-table-and-derived-status.md) sem substituí-las:
- a reserva do número continua um compare-and-swap, agora sobre a linha de `numeracao` do ambiente;
- a idempotência e a situação derivada do cancelamento não mudam.

**Plano B.** Se o teste de migração mostrar que o SQLCipher não desconta as violações adiadas, a implementação para e a opção 3 volta à mesa, com nova decisão do usuário.

## Consequências
- ✅ O mesmo número pode existir nos dois ambientes, e a numeração de cada ambiente é preservada nas trocas.
- ✅ Toda nota diz em que ambiente foi emitida. Consultas, eventos e filtros não dependem do ambiente atual do emitente.
- ✅ A migração é atômica: com violação de chave estrangeira, o commit falha e o banco fica na 0009.
- ⚠️ É a primeira recriação de tabela do projeto. O teste de migração precisa cobrir notas, tentativas, XMLs, cancelamentos e CC-e com chaves estrangeiras ligadas, e conferir `PRAGMA foreign_key_check`.
- ⚠️ Um banco na 0010 não abre com um binário anterior. Reverter exige a cópia do cofre feita antes de atualizar.
- ⚠️ Consultas SQL novas sobre notas precisam considerar o ambiente, e as de numeração precisam ler `numeracao`, não `empresa`.
