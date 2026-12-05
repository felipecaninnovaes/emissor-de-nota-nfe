---
title: Emissão NF-e no app (spec 0003): armadilhas da homologação SP e da CSP
author: Felipe
date: 2026-12-05
branch: feat/0003-in-app-minimal-issuance
touches:
  - crates/nfe-xml/src/nfe.rs
  - crates/app/src/servicos/notas.rs
  - crates/app/src/xsd.rs
  - crates/app/ui/js/emitir.js
  - crates/app/ui/js/notas.js
---

## Decided
- Pagamento com cartão (tPag 03, 04) e PIX (17) leva `<card><tpIntegra>2</tpIntegra></card>` no `detPag`; sem ele a SEFAZ-SP rejeita com cStat 391. tPag 90 sai com `vPag` 0,00 e sem `indPag`. Os dois estão no histórico da spec 0003 como exceções ao invariante do XML.
- A 539 aparece em três formatos (lote, `protNFe` com lote 104, `protNFe` da consulta do recibo); a consulta da nota incerta lê a chave do `xMotivo` nos três (`motivo_da_539` em `servicos/notas.rs`) e grava o resultado na tentativa consultada.
- XSD embutidos são extraídos em `<pasta de dados>/xsd/`, nunca no temp compartilhado (symlink/TOCTOU no Linux).

## Tried and ruled out
- `style="..."` em HTML gerado pela UI: a CSP do Tauri (`style-src 'self'`) bloqueia, e num navegador sem CSP parece certo. Use as classes `.c2`..`.c12` do `estilo.css`. Para conferir a UI fora do app, ponha a mesma CSP num `<meta>`.
- `CARGO_TARGET_DIR` alternativo para testar com o app aberto: quebra o build do `openssl-sys` vendorizado.

## Watch out
- O número 1 da série 1 pode já ter sido usado na homologação pela CLI da Fase 0: a primeira nota do app volta 539 e fica "rejeitada sem reenvio" (comportamento certo, ADR 0009). Ajuste o próximo número antes.
- Rejeição de conteúdo (ex.: 391) não consome número; a 539 só aparece no reenvio.
- Com o app aberto (`just app`), `just check` falha ao substituir `target/debug/emissor-nfe.exe`. Feche o app antes.
