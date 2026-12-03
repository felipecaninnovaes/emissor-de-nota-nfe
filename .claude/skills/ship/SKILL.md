---
name: ship
description: Finaliza a branch atual — verifica, organiza commits Conventional, faz push e abre o PR com gh. Só roda quando o usuário invoca /ship.
argument-hint: "[--draft]"
disable-model-invocation: true
---

# /ship — commit + PR

Opções: $ARGUMENTS

1. **Pré-condições** (pare e relate se alguma falhar):
   - não está em `main`/`master`;
   - `just check` passa;
   - `just scan-secrets` limpo (se o gitleaks estiver disponível);
   - `git status` sem arquivos inesperados — mostre-o ao usuário.
2. **Commits:** o que estiver pendente vira commits Conventional coerentes: tipo em inglês e assunto em pt-BR, ≤ 72 caracteres (`feat(nfe-xml): monta o grupo IBSCBS`), com `Refs: docs/specs/NNNN-slug` no corpo quando houver spec. Cada commit deixa `just check` verde, porque o merge é por rebase. Nunca `--no-verify`; se um hook falhar, corrija a causa.
3. **CHANGELOG:** garanta a entrada em `[Unreleased]` se houver mudança visível ao usuário.
4. **Push:** se a branch não está sobre o `origin/main` atual, rebaseie antes do primeiro push (depois do push, só com `--force-with-lease` na própria branch). Depois, `git push -u origin <branch>` (pedirá confirmação).
5. **PR:** `gh pr create` com
   - título Conventional com assunto em pt-BR (validado no CI); o merge é por rebase, sem squash, então os commits da branch entram como estão;
   - corpo seguindo [.github/pull_request_template.md](../../../.github/pull_request_template.md): resumo, link da spec, como foi verificado (comandos e resultado), riscos, checklist preenchido;
   - `--draft` se o usuário pediu ou se há pendências.
6. Devolva o link do PR. **Não faça merge**: isso é decisão humana. Lembre a pessoa de fazer o merge por fast-forward da própria máquina (`git push origin <branch>:main` com o CI verde), e não pelo botão "Rebase and merge", que tira a assinatura dos commits ([docs/workflow.md](../../../docs/workflow.md#git)).
