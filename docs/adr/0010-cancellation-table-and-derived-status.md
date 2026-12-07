# 0010 — Cancelamento em tabela própria e situação "cancelada" derivada

- **Status:** aceito
- **Data:** 2026-12-05
- **Decisores:** Felipe CN

## Contexto
A [spec 0005](../specs/0005-in-app-cancellation/spec.md) leva o cancelamento (evento 110111) para o app. As exigências que pesam nesta decisão:
- o evento assinado é gravado antes do envio (R4), e o retorno e o `procEventoNFe` ficam no banco cifrado (R5);
- um cancelamento sem resposta fica incerto e é resolvido por uma consulta pela chave, nunca por reenvio (R6, [ADR 0005](0005-idempotencia-pela-chave-de-acesso.md));
- esse cancelamento incerto não impede emitir notas novas (R7);
- a nota cancelada aparece como uma situação nova, "cancelada" (R8);
- um pedido rejeitado fica no histórico, e o usuário pode pedir de novo.

A [ADR 0009](0009-notes-in-db-and-app-idempotency.md) fixou os estados de `nota.situacao` com um `CHECK` sem "cancelada" (`0006_notas.sql`). O SQLite não altera um `CHECK` no lugar, então incluir "cancelada" exigiria recriar a tabela `nota`, e esbarra em três obstáculos:
- `tentativa` aponta para `nota`, e o app abre o banco com `foreign_keys = ON`;
- o sqlx roda cada migração numa transação, onde `PRAGMA foreign_keys = OFF` não tem efeito;
- nenhuma migração do projeto recriou tabela até agora.

`nota_xml.tipo` também tem `CHECK`, e o evento não pertence a uma tentativa.

## Opções consideradas
1. **Tabela própria e situação derivada.**
   - Como funciona: a migração 0008 só cria `cancelamento` (pedido, `nSeqEvento`, justificativa, situação `enviando`/`registrado`/`rejeitado`/`incerto`, `cStat`, `xMotivo`, protocolo) e `cancelamento_xml`. `nota.situacao` continua `autorizada`, e o `nfe-db` devolve `Situacao::Cancelada` quando existe um cancelamento `registrado`.
   - Prós:
     - a migração é só aditiva;
     - a verdade fica num lugar só;
     - a pendência de emissão (`exigir_sem_pendente`) não muda, o que cumpre o R7 sem código extra;
     - o histórico de pedidos sai naturalmente.
   - Contras: a coluna `situacao` sozinha não diz que a nota foi cancelada. Toda leitura de situação precisa passar pela derivação do `nfe-db`.
2. **Tabela própria e recriação de `nota` com "cancelada" no `CHECK`.**
   - Prós: a situação fica explícita na coluna.
   - Contras:
     - seria a primeira recriação de tabela do projeto, com chaves estrangeiras ligadas, apoiada em `legacy_alter_table` ou `defer_foreign_keys` dentro da transação;
     - há duas fontes da verdade (a coluna e o evento) que precisam andar juntas;
     - o risco de corromper o banco do usuário numa migração é maior.
3. **Ampliar `nota_xml` e `tentativa` para guardar o evento.**
   - Prós: reaproveita as tabelas existentes.
   - Contras: também exige recriar tabelas por causa do `CHECK`, e mistura o evento com as tentativas de autorização, que têm outra chave de idempotência.

## Decisão
Escolhemos a **opção 1**.

**Esquema (migração 0008)**
- `cancelamento(nota_id → nota, n_seq_evento, justificativa, situacao CHECK IN ('enviando','registrado','rejeitado','incerto'), c_stat, x_motivo, protocolo, dh_reg_evento, falha, …)`.
- Índice único parcial `ON cancelamento(nota_id) WHERE situacao <> 'rejeitado'`: no máximo um pedido vivo por nota.
- `cancelamento_xml(cancelamento_id → cancelamento, tipo CHECK IN ('evento','envio-ret','consulta-ret','procEventoNFe'), xml)`.

**Situação derivada.** `Situacao::Cancelada` é devolvida pelo `nfe-db` quando a nota tem um cancelamento `registrado`. A coluna `nota.situacao` nunca é alterada pelo cancelamento.

**Gravar antes de enviar.** O pedido entra em `enviando`, com o evento assinado, numa transação `BEGIN IMMEDIATE` (`synchronous = FULL`). Só depois do commit o evento vai à SEFAZ. O desfecho, os retornos e a auditoria são gravados numa só transação.

**Desfecho**

| Retorno | Situação do pedido |
|---|---|
| 135, 136 ou 155 | `registrado` |
| Outro `cStat`, ou `SemConexao` | `rejeitado`; o usuário pode pedir de novo, num novo registro com `nSeqEvento` 1 |
| Falha depois de começar o envio, retorno ilegível ou 573 | `incerto` |

**Resolução do incerto.** É uma única consulta pela chave (`NFeConsultaProtocolo4`), e o app nunca reenvia sozinho.

| Retorno da consulta | Resultado |
|---|---|
| 101 ou 151 com o evento casado (chave, 110111, `nSeqEvento` 1) | `registrado`, com o `procEventoNFe` montado sobre os bytes do `evento` devolvido pela consulta (o registrado na SEFAZ); sem ele no retorno, sobre o evento guardado |
| 100 sem o evento | `rejeitado` ("não registrado na SEFAZ") |
| Qualquer outra coisa | continua `incerto` |

**Cancelamento órfão.** Um pedido encontrado em `enviando` na abertura do cofre vira `incerto`, como a nota órfã da ADR 0009.

**Emissão não bloqueia.** O cancelamento incerto restringe só a própria nota. A emissão de notas novas segue a ADR 0009, que considera apenas `nota.situacao`.

Esta ADR complementa a ADR 0009 sem substituí-la. A CLI continua regida pela ADR 0005.

## Consequências
- ✅ A migração 0008 é só aditiva e as 0001 a 0007 ficam intactas, então não há risco de recriar tabela no banco do usuário.
- ✅ O histórico completo de pedidos fica guardado: rejeitados, incertos e registrados.
- ✅ Nenhum evento sai sem estar gravado, e o app nunca reenvia um cancelamento sozinho.
- ⚠️ Quem ler o banco direto vê `nota.situacao = 'autorizada'` numa nota cancelada. A regra fica documentada aqui e na derivação do `nfe-db`, e consultas SQL novas sobre situação precisam considerar `cancelamento`.
- ⚠️ Outros eventos (carta de correção, cancelamento por substituição) vão precisar de tabela própria ou de generalizar esta. Isso fica para quando chegarem.
