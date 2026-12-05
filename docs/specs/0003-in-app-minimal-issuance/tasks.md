# 0003 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — `plan.md`, `tasks.md`, ADR 0009 e registro da 539 externa no histórico da spec
  - Requisitos: —
  - Arquivos: `docs/specs/0003-*/`, `docs/adr/0009-*.md`, `docs/adr/README.md`
  - Verificar: `just check`
- [x] **T2** — `nfe-xml`: preço unitário com até 4 casas; a CLI se ajusta
  - Requisitos: R4, R7
  - Arquivos: `crates/nfe-xml/src/nfe.rs`, `crates/nfe-poc/src/config.rs`
  - Teste: XML da Fase 0 idêntico byte a byte; NF-e com preço de 4 casas passa no XSD (`#[ignore]`)
  - Verificar: `just test -p nfe-xml`, `just test-xml`
- [x] **T3** — `nfe-core`: `Ncm`, documento do destinatário, regra do `indIEDest`, quantidade e preço decimais
  - Requisitos: R3, R4, R5
  - Arquivos: `crates/nfe-core/src/cadastro.rs`
  - Teste: `nfe_core::cadastro::tests::*`
  - Verificar: `just test -p nfe-core cadastro`
- [x] **T4** — `nfe-db` 0004: responsável técnico, série e próximo número, com auditoria
  - Requisitos: R1, R2, R14
  - Arquivos: `crates/nfe-db/migrations/0004_responsavel_e_numeracao.sql`, `crates/nfe-db/src/{responsavel,numeracao}.rs`
  - Teste: `nfe-db/tests/numeracao.rs` (CA2, responsável técnico sem CSRT na auditoria)
  - Verificar: `just test -p nfe-db numeracao`
- [x] **T5** — `nfe-db` 0005: destinatários e produtos (cadastrar, editar, desativar, reativar)
  - Requisitos: R3, R4, R14
  - Arquivos: `crates/nfe-db/migrations/0005_destinatarios_produtos.sql`, `crates/nfe-db/src/{destinatarios,produtos}.rs`
  - Teste: `nfe-db/tests/{destinatarios,produtos}.rs` (CA4, CA5, CA7)
  - Verificar: `just test -p nfe-db destinatarios`, `just test -p nfe-db produtos`
- [x] **T6** — `nfe-db` 0006: notas, tentativas e XMLs; reserva com compare-and-swap; reenvio; `enviando` vira incerta; série bloqueada com nota
  - Requisitos: R2, R7, R8, R9, R11
  - Arquivos: `crates/nfe-db/migrations/0006_notas.sql`, `crates/nfe-db/src/notas.rs`
  - Teste: `nfe-db/tests/notas.rs` (CA3, número esperado divergente, reenvio com mesmo número)
  - Verificar: `just test -p nfe-db notas`
- [x] **T7** — App: XSD embutido e extraído para pasta temporária
  - Requisitos: R7
  - Arquivos: `crates/app/src/xsd.rs`
  - Teste: `emissor_nfe::xsd::tests` (cobre todos os `.xsd` de `xsd/nfe-v4.00/`)
  - Verificar: `just test -p emissor-nfe xsd`
- [x] **T8** — App: serviços e comandos de responsável técnico, numeração, destinatários e produtos
  - Requisitos: R1, R2, R3, R4, R14
  - Arquivos: `crates/app/src/servicos/{responsavel,destinatarios,produtos}.rs`, `crates/app/src/comandos.rs`, `crates/app/src/main.rs`
  - Teste: `app/tests/cadastros.rs` (CA6, cofre bloqueado)
  - Verificar: `just test -p emissor-nfe cadastros`
- [x] **T9** — App: `desfecho`, trava `EmAndamento` compartilhada, disponibilidade, preparar e confirmar
  - Requisitos: R1, R5, R6, R7, R8, R13, R14
  - Arquivos: `crates/app/src/emissao/`, `crates/app/src/estado.rs`, `crates/app/src/servicos/{notas,status}.rs`, `crates/app/tests/comum/mod.rs`
  - Teste: `app/tests/emissao.rs` (CA1, CA8–CA14, CA17, CA19); `emissao::desfecho::tests`
  - Verificar: `just test -p emissor-nfe emissao`, `just test-xml`
- [x] **T10** — App: reenviar, consultar na SEFAZ e reconciliação na abertura do cofre
  - Requisitos: R9, R10, R14
  - Arquivos: `crates/app/src/servicos/{notas,cofre}.rs`
  - Teste: `app/tests/reconciliacao.rs` (CA15, CA16 com falha, 204, 539 própria e externa; `enviando_vira_incerta_na_abertura`)
  - Verificar: `just test -p emissor-nfe reconciliacao`
- [x] **T11** — App: exportar com `pick_folder` e DANFE
  - Requisitos: R12, R14
  - Arquivos: `crates/app/Cargo.toml`, `crates/app/src/servicos/notas.rs`, `crates/app/src/comandos.rs`
  - Teste: `app/tests/exportar.rs` (CA18, denegada só com XML)
  - Verificar: `just test -p emissor-nfe exportar`
- [x] **T12** — Interface: responsável técnico, numeração, destinatários, produtos, emitir com revisão, notas; banner
  - Requisitos: R1, R2, R3, R4, R5, R6, R9, R10, R11, R12
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/app.js`, `crates/app/ui/js/*.js`
  - Teste: os serviços já cobrem o comportamento; conferência manual com `just app`
  - Verificar: `just check`
- [x] **T13** — Fluxo completo sem vazamento de segredo nem XML
  - Requisitos: R14
  - Teste: `app/tests/fluxo_emissao.rs` (CA21)
  - Verificar: `just test -p emissor-nfe fluxo`
- [x] **T14** — Documentação
  - Requisitos: R15
  - Arquivos: `docs/roteiro-app-homologacao-sp.md`, `docs/architecture.md`, `CHANGELOG.md`
  - Verificar: `just check`. O CA20 o usuário executa e registra no roteiro.

Todos os requisitos de R1 a R15 aparecem em pelo menos uma tarefa.

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T2: o arquivo de referência do XML da Fase 0 ganhou a quebra de linha final do hook `end-of-file-fixer`; o teste ignora só essa quebra.
- T8: os serviços de responsável técnico, numeração, destinatários e produtos ficaram num módulo só, `servicos/cadastros.rs`, em vez de três arquivos. Os testes do app ganharam `tests/comum/mod.rs` com a SEFAZ simulada; o `tests/status.rs` mantém a sua.
- T9 (antes): o `nfe-xml` passou a escrever `tPag` 90 (sem pagamento) com `vPag` 0,00 e sem `indPag`, como a SEFAZ exige; R5 oferece essa forma e o gerador sempre gravava o valor da nota. Commit próprio, com teste e XSD.
- T13: o fluxo da emissão ficou em `app/tests/fluxo_emissao.rs`, não em `fluxo.rs`: o log (`registro::iniciar`) é global no processo e cada arquivo de teste é um processo; o filtro `fluxo` roda os dois.
