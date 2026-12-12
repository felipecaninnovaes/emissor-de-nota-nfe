# 0012 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — `AtividadeSimples` e `aliquota_e4_opcional` no `nfe-core`
  - Requisitos: R2, R3
  - Arquivos: `crates/nfe-core/src/cadastro.rs`, `crates/nfe-core/src/lib.rs`
  - Teste: `cadastro::tests::aliquota_efetiva_de_0_a_100` (CA7), `cadastro::tests::atividade_simples_so_da_lista` (CA9)
  - Verificar: `just test -p nfe-core`

- [x] **T2** — Grupo `gTribSN`, `cAtivSN` e totais do Simples no gerador
  - Requisitos: R4, R5
  - Arquivos: `crates/nfe-xml/src/nfe.rs`, `crates/nfe-xml/src/lib.rs`, `crates/nfe-poc/src/config.rs`, `crates/app/src/emissao/montagem.rs` (só o tipo, ainda com as regras de 2026)
  - Teste: `nfe::testes::simples_2027_item` (CA4), `nfe::testes::simples_2027_arredonda_por_item` (CA5), `nfe::testes::simples_2027_totais` (CA6), `nfe::testes::valida_no_xsd_oficial_simples_2027`; o golden `nfe-fase0.xml` sem mudança
  - Verificar: `just test -p nfe-xml` e `just test-xml`

- [x] **T3** — Migração 0011 e cadastro de alíquotas e de cAtivSN no banco
  - Requisitos: R2, R3
  - Arquivos: `crates/nfe-db/migrations/0011_simples_2027.sql`, `crates/nfe-db/src/empresas.rs`, `crates/nfe-db/src/produtos.rs`, `crates/nfe-db/tests/empresas.rs`, `crates/nfe-db/tests/produtos.rs`, `crates/nfe-db/tests/migracao_simples.rs`
  - Teste: `empresas::data_da_mudanca_so_quando_muda` (CA8), `migracao_simples::produtos_antigos_ficam_com_01` (CA9), `produtos::atividade_fora_da_lista_recusada` (CA9)
  - Verificar: `just test -p nfe-db`

- [x] **T4** — Regra por ambiente e data na montagem, exigência das alíquotas e revisão do Simples
  - Requisitos: R1, R4, R6, R8
  - Arquivos: `crates/app/src/emissao/regras.rs` (novo), `crates/app/src/emissao/mod.rs`, `crates/app/src/emissao/montagem.rs`, `crates/app/tests/comum/mod.rs`, `crates/app/tests/emissao.rs`
  - Teste: `regras::testes::*` (CA1, CA2), `emissao::ca10_sem_aliquota_nada_reserva` (CA10), `montagem::tests::revisao_do_simples` (CA12), homologação em 2026 com `gTribSN` (CA2)
  - Verificar: `just test -p emissor-nfe`

- [x] **T5** — Barreira passa para 2029
  - Requisitos: R10, R1
  - Arquivos: `crates/app/src/emissao/barreira.rs`, `crates/app/tests/producao.rs`
  - Teste: `barreira::testes::*` (CA14), `producao::ca1_virada_de_2027` (31/12 23:59:59 = XML de 2026; 01/01 00:00 = 2027), `producao::ca3_reenvio_de_2026_em_2027` (CA3), `producao::ca14_barreira_de_2029_*` (CA14)
  - Verificar: `just test -p emissor-nfe producao`

- [x] **T6** — Aviso de alíquota antiga na revisão
  - Requisitos: R7
  - Arquivos: `crates/app/src/emissao/montagem.rs`
  - Teste: `montagem::tests::aviso_de_aliquota_antiga` (CA11)
  - Verificar: `just test -p emissor-nfe montagem`

- [x] **T7** — Telas: alíquotas no emitente, cAtivSN no produto e avisos na revisão
  - Requisitos: R2, R3, R7, R8
  - Arquivos: `crates/app/ui/js/empresas.js`, `crates/app/ui/js/cadastros.js`, `crates/app/ui/js/emitir.js`, `crates/app/ui/index.html`, `crates/app/ui/estilo.css`
  - Teste: `app/tests/empresas.rs` e `app/tests/cadastros.rs` pelo serviço (salvar com e sem alíquota e com cAtivSN); conferência manual na janela
  - Verificar: `just check`

- [x] **T8** — DANFE com os valores do `gTribSN`
  - Requisitos: R9
  - Arquivos: `crates/nfe-pdf/src/leitura.rs`, `crates/nfe-pdf/src/danfe.rs`
  - Teste: `leitura::testes::le_trib_sn`, `danfe::testes::quadro_do_simples` (CA13); os testes atuais de 2026 sem mudança
  - Verificar: `just test -p nfe-pdf`

- [x] **T9** — Documentação
  - Requisitos: R11
  - Arquivos: `CHANGELOG.md` (`[Unreleased]`), `docs/architecture.md`, `docs/roteiro-app-homologacao-sp.md`, `docs/roteiro-app-producao-sp.md`
  - Teste: n/a (CA15 é manual, no roteiro de homologação)
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T4, T5 e T6: entraram num commit só. A regra de 2027 em homologação, a exigência das alíquotas, o
  aviso e a barreira de 2029 mexem nas mesmas funções de `montagem.rs` e nos mesmos testes de
  `producao.rs` (os da barreira de 2027 viraram os de CA1, CA3 e CA14).
- T4: CA12 também é coberto pelo serviço (`emissao::revisao_nao_grava`), e CA11 tem, além do
  unitário, `emissao::ca11_aviso_de_aliquota_antiga_na_revisao`.
- T7: a lista de cAtivSN vem do Rust, pelo `opcoes_emissao` que já existia, para não repetir os
  códigos no JS. `estilo.css` não mudou: os campos usam as classes que já existiam.
- T8: o IBS do Simples no item fica em `ItemDanfe.ibs_sn: Option<(alíquota, valor)>`, um campo só no
  lugar de `ibs_sn_aliquota`/`ibs_sn_valor`, porque os dois vêm sempre juntos.
- Verificação: nesta máquina o `xmlsec1` não está instalado, e `just test-xml` para no
  `ca4_assinatura_confere_xmlsec1` (igual sem as mudanças); os testes de XSD com `xmllint` rodaram
  com `--skip xmlsec1` e passaram. O job `xml` do CI tem as duas ferramentas.
