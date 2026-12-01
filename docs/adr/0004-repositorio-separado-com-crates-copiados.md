# 0004 — Repositório separado com crates copiados do Emissor de NFS-e

- **Status:** aceito
- **Data:** 2026-12-01
- **Decisores:** Felipe CN

## Contexto
O Emissor de NFS-e (`D:\PROJECTS\emissor-de-nota`) já resolve certificado A1, C14N inclusiva e XMLDSIG, testados contra `xmlsec1` e aceitos pela Sefin Nacional. A NF-e precisa dos mesmos blocos. A [análise de requisitos](../analise-de-requisitos.md) §2.3 comparou três estratégias: repositório separado com cópia, crates compartilhados por dependência git, e monorepo/app único.

## Opções consideradas
1. **Repositório separado, crates copiados** — independência total de versões e releases; custo de manter duas cópias.
2. **Crates compartilhados (`doc-cert`, `doc-xmldsig`) por dependência git** — uma cópia só, mas acopla os dois produtos antes de a NF-e ter MVP e exige extrair e versionar crates agora.
3. **Monorepo / app único** — maior acoplamento; a NF-e herdaria o ciclo de release do app de NFS-e.

## Decisão
Escolhemos a **opção 1**. Na Fase 0 são copiados, **sem mudança de comportamento** e com os testes deles:
- `nfse-cert` → `nfe-cert` (`lib.rs`, `ber.rs`, fixtures `teste-ecnpj-*.pfx`); só o caminho do `Cnpj` muda (`nfe_core`).
- `nfse-core::documento` → `nfe-core::documento` (CNPJ numérico e alfanumérico, CPF).
- `nfse-xml` `c14n.rs`, `assinatura.rs` e `escrita.rs` → `nfe-xml`.

O projeto de NFS-e não é alterado. A opção 2 será reavaliada depois do MVP da NF-e.

## Consequências
- ✅ A Fase 0 começa com código já validado em produção e não depende do ciclo de release do outro projeto.
- ⚠️ Correção de segurança ou de leiaute em um dos blocos precisa ser portada à mão para o outro; os arquivos copiados citam a origem no ADR e a regra "não mude comportamento sem ADR" está no `CLAUDE.md`.
- ⚠️ O código copiado vem sob AGPL-3.0-only, o que exige a mesma licença aqui ([ADR 0003](0003-licenca-idioma-e-merge.md)).
