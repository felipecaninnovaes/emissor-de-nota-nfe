# 0005 — Idempotência da emissão pela chave de acesso

- **Status:** aceito
- **Data:** 2026-12-01
- **Decisores:** Felipe CN

## Contexto
Depois que o lote sai para a SEFAZ, a resposta pode não chegar (timeout, conexão caída) ou chegar como duplicidade (cStat 204, mesma chave já autorizada; 539, mesmo número com chave diferente). Reenviar às cegas pode autorizar a mesma venda duas vezes ou gastar números; não reenviar pode deixar uma nota autorizada sem `procNFe`. A [análise de requisitos](../analise-de-requisitos.md) §4.6 e a spec [0001](../specs/0001-nfe-proof-of-concept/spec.md) (R12) pedem uma regra única.

## Opções consideradas
1. **Reenviar automaticamente em caso de erro** — simples, mas arrisca duplicidade e consumo indevido (cStat 656).
2. **Consultar pela chave antes de qualquer novo envio e nunca reenviar sozinho** — uma requisição a mais nos casos de dúvida; a decisão final fica com a pessoa.

## Decisão
Escolhemos a **opção 2**. A chave de acesso (CNPJ, série, número, cNF e data) é a chave de idempotência:
- Erro de transporte é classificado como **sem conexão** (a requisição não saiu: pode reenviar) ou **incerto** (pode ter sido processada). Só o primeiro permite novo envio.
- Incerto (inclusive retorno ilegível depois do envio) ou 204 → **uma** consulta `NFeConsultaProtocolo4` pela chave. Autorizada → grava o `procNFe`. Caso contrário, a CLI informa e para; não reenvia.
- 539 (mesmo número com outra chave) → esta chave foi rejeitada e o número **não** está livre. **Uma** consulta pela chave que a SEFAZ informa no `xMotivo` (`[chNFe:...]`), ou pela chave local se ela não vier; a CLI manda usar o próximo número.
- Recibo (103) → **uma** consulta a `NFeRetAutorizacao4`; ainda em processamento → orienta a consultar depois, sem laço.
- Antes de montar o lote, a CLI recusa série e número que já tenham `-nfe.xml` ou `-procNFe.xml` na pasta de saída, salvo `--forcar`.
- Rejeição não consome o número; número abandonado é inutilizado. Denegação (110, 301–303) consome: o `procNFe` da denegada é gravado e o número não é reusado.

## Consequências
- ✅ Nenhum caminho do código reenvia uma NF-e sem consulta prévia (testes em `crates/nfe-poc/tests/reconciliacao.rs`).
- ✅ Uma consulta por dúvida mantém a CLI longe do bloqueio por consumo indevido.
- ⚠️ Com 539 a nota autorizada tem outra chave (outro cNF ou data). Se a SEFAZ não a informar no `xMotivo`, a consulta pela chave local devolve 217 e a pessoa precisa achar a chave autorizada por outro meio. Na Fase 1, com banco de dados, a chave reservada fica gravada antes do envio.
