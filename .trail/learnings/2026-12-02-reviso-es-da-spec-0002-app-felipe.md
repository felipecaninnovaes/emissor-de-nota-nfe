---
title: Revisões da spec 0002 (app desktop) antes do PR
author: Felipe
date: 2026-12-02
branch: feat/0002-desktop-app-foundation
cost: { minutes: 99, tokens: 1142327 }
touches:
  - crates/app/src/estado.rs
  - crates/app/src/servicos/cofre.rs
  - crates/app/src/servicos/status.rs
  - crates/app/tests/cofre.rs
  - crates/app/tests/status.rs
  - crates/nfe-db/src/certificados.rs
  - docs/architecture.md
  - docs/roteiro-app-homologacao-sp.md
  - docs/specs/0002-desktop-app-foundation/spec.md
  - docs/specs/README.md
---

## Decided
- Bloquear o cofre é recusado enquanto há "Status da SEFAZ" em andamento (a consulta não perde a auditoria); falha ao auditar o bloqueio só vai para o log.
- Senhas mestras erradas são contadas em `emissor-nfe.senhas-erradas` (só o número, ignorado no git) e auditadas na próxima abertura.
- Emitente desativado não importa nem ativa certificado; dias para vencer arredondados para cima.
- Correções no commit 82c5926; `just check` verde.

## Tried and ruled out
- Hooks `.claude/hooks/*.sh` com CRLF no Windows continuam funcionando (guard-git bloqueou um teste de force push).

## Watch out
- Há alterações não commitadas em `.claude/` que parecem copiadas do projeto de NFS-e: deny list sem `saida/` e `nfe-poc.toml`, hook SessionStart para `.trail/hook.cjs` inexistente, skills apontando para `docs/decisoes/` e `## Não publicado`. Aguardando o usuário decidir se corrige.
- Pendências menores: contagem antiga de senhas erradas entra num cofre recém-criado; janela de corrida entre Bloquear e o início do status.
- Nada foi enviado ao GitHub; o build do CI Linux ainda não foi verificado.
