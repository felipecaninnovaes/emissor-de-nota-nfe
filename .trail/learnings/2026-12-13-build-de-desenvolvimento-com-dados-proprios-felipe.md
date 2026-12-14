---
title: Build de desenvolvimento do app com dados próprios (pasta .dev)
author: Felipe
date: 2026-12-13
branch: feat/app-dados-de-desenvolvimento
touches:
  - crates/app/src/pasta_dados.rs
  - crates/app/src/pasta_notas.rs
  - crates/app/src/main.rs
---

## Decided
- O build de debug (`pasta_dados::DESENVOLVIMENTO = cfg!(debug_assertions)`) usa `br.emissor-nfe.dev` ao lado da pasta do instalado, a pasta de notas `Documents\NF-e-dev` e o título "— DESENVOLVIMENTO". Igual ao PR felipecaninnovaes/fcn-emissor-nfse#59.
- A troca para `.dev` vem antes da migração do macOS (`resolver_em`), para o build de debug nunca mover a pasta do instalado.
- O `identifier` do `tauri.conf.json` não muda: ele define o upgradeCode do MSI e a pasta de quem já usa o app.

## Tried and ruled out
- Variável de ambiente ou `tauri.dev.conf.json`: dependem de alguém lembrar, e o `cargo run` não junta o arquivo de configuração extra.

## Watch out
- O `cargo test` roda em debug: `DESENVOLVIMENTO` é sempre verdadeiro nos testes. Função cuja lógica depende dele recebe o modo por parâmetro (`resolver_em`, `pasta_padrao_de`).
- O window-state continua em `app_config_dir()` (a pasta do instalado): tamanho e posição da janela são compartilhados.
- Para testar com dados reais, copie banco e cofre juntos para a `.dev`.
