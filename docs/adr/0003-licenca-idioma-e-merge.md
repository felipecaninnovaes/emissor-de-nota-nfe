# 0003 — Licença AGPL-3.0-only, pt-BR no código e merge por rebase

- **Status:** aceito
- **Data:** 2026-12-01
- **Decisores:** Felipe CN
- **Substitui:** itens **Git** (squash), **Idioma** e **Público** do [ADR 0002](0002-ai-development-foundation.md)

## Contexto
O emissor de NF-e nasce do repositório-modelo (MIT, código em inglês, squash), mas vai copiar crates do Emissor de NFS-e (`D:\PROJECTS\emissor-de-nota`), que é AGPL-3.0-only, escreve código e mensagens em pt-BR e faz merge por rebase. A [análise de requisitos](../analise-de-requisitos.md) §2.4 apontou os quatro conflitos; a spec [0001](../specs/0001-nfe-proof-of-concept/spec.md) (R2) pede resolvê-los antes de copiar código.

## Opções consideradas
1. **Manter o modelo (MIT, inglês, squash)** — exigiria reescrever o código copiado e relicenciá-lo; o titular pode, mas perde a coerência entre os dois produtos e a proteção da AGPL.
2. **Seguir o Emissor de NFS-e (AGPL, pt-BR, rebase)** — o código copiado entra sem tradução nem relicenciamento; os dois produtos podem voltar a compartilhar crates.

## Decisão
Escolhemos a **opção 2**:
- Licença **AGPL-3.0-only** (`LICENSE`, `license.workspace` em todos os crates); `deny.toml` só aceita licenças compatíveis.
- **pt-BR** em código, identificadores, comentários, mensagens ao usuário, docs, specs e ADRs. Termos do leiaute (`cStat`, `infNFe`, `tpAmb`…) ficam como no Manual de Orientação do Contribuinte.
- **Conventional Commits** com tipo em inglês (`feat`, `fix`…, exigido pelo hook) e assunto em pt-BR, inclusive no título do PR.
- **Merge por rebase, sem squash**: cada commit de tarefa chega à `main` e precisa deixar `just check` verde.
- ADRs continuam em `docs/adr/` (o projeto de NFS-e usa `docs/decisoes/`).

## Consequências
- ✅ Crates copiados entram sem mudança de comportamento (spec 0001, R3), e uma extração futura para crates compartilhados não exige tradução.
- ✅ Histórico da `main` mantém um commit por tarefa, rastreável a `tasks.md`.
- ⚠️ Quem distribui o software (inclusive como serviço) precisa oferecer o código-fonte; uma licença comercial alternativa, como a do projeto de NFS-e, não foi decidida aqui.
- ⚠️ Divergência com o modelo: atualizações vindas do repositório-modelo precisam respeitar estes três pontos.
