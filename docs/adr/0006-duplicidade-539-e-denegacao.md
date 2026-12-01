# 0006 — Duplicidade 539, retorno ilegível e denegação na emissão

- **Status:** aceito
- **Data:** 2026-12-01
- **Decisores:** Felipe CN

Complementa o [ADR 0005](0005-idempotencia-pela-chave-de-acesso.md) sem substituí-lo.

## Contexto
A revisão da spec [0001](../specs/0001-nfe-proof-of-concept/spec.md) encontrou três casos em que a regra do ADR 0005 dava resultado errado:
- **Retorno ilegível depois do envio.** O lote pode ter sido processado, mas a CLI parava com erro sem consultar a chave.
- **539** (mesmo número com outra chave). A consulta pela chave local sempre devolve 217, e a CLI dizia que o número continuava livre. Na verdade o número já está em uso.
- **Denegação** (110, 301, 302, 303). Era tratada como rejeição comum: a CLI mandava emitir de novo com `--forcar` e não gravava o `procNFe`. A denegação consome o número.

## Opções consideradas
1. **Manter a consulta pela chave local na 539** e só corrigir a mensagem. A pessoa continuaria sem saber qual chave usou o número.
2. **Na 539, consultar a chave que a SEFAZ informa no `xMotivo`** (`[chNFe:...]`) e, na falta dela, a chave local. Continua sendo uma única consulta, e ela é útil.

## Decisão
Escolhemos a **opção 2** e as regras abaixo:
- **Retorno ilegível da autorização:** conta como incerto e leva a **uma** consulta pela chave. Retorno ilegível da consulta do recibo: a CLI orienta a consultar pela chave e não reenvia.
- **539:** **uma** consulta pela chave informada no `xMotivo` (ou pela chave local, se ela não vier). O resultado é rejeição definitiva desta chave. O número não está livre, e a CLI manda usar o próximo.
- **Denegação (110, 301–303):** grava o `procNFe` da denegada e informa que o número foi consumido. A CLI não sugere `--forcar`, e o DANFE recusa a nota denegada.

## Consequências
- ✅ Nenhum caminho manda reutilizar um número já consumido (testes em `crates/nfe-poc/tests/reconciliacao.rs`).
- ✅ A denegada fica guardada, como exige a legislação.
- ⚠️ Se a SEFAZ não informar a chave no `xMotivo` da 539, a pessoa precisa achar a chave autorizada por outro meio, como já previa o ADR 0005.
