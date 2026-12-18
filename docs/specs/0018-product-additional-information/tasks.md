# 0018 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — Plano e tarefas
  - Requisitos: —
  - Arquivos: `docs/specs/0018-product-additional-information/plan.md`, `tasks.md`
  - Teste: —
  - Verificar: `just check`

- [x] **T2** — Normalização e nome do caractere no `nfe-core`
  - Requisitos: R4, R5
  - Arquivos: `crates/nfe-core/src/texto.rs`, `crates/nfe-core/src/lib.rs`, `crates/app/src/emissao/montagem.rs`
  - Teste:
    - `texto::tests::normaliza_quebras_tabulacoes_e_espacos` e `nomeia_caractere_invisivel_pelo_codigo`;
    - os testes da spec 0014 em `montagem::tests` passam sem mudar.
  - Verificar: `just test -p nfe-core texto`

- [ ] **T3** — `infAdProd` no gerador
  - Requisitos: R6
  - Arquivos: `crates/nfe-xml/src/nfe.rs`, `crates/nfe-poc/src/config.rs`, `crates/app/src/emissao/montagem.rs`
  - Teste:
    - `nfe::tests::ca1_inf_ad_prod_so_no_item_com_texto` (quatro variantes), `ca3_inf_ad_prod_com_escape` e `inf_ad_prod_fora_do_leiaute_recusado`;
    - `#[ignore]`: `valida_no_xsd_oficial_inf_ad_prod` (CA1, CA3, CA5) e `assinatura_do_inf_ad_prod_confere_com_xmlsec1` (CA3);
    - CA2: os golden atuais passam sem mudar.
  - Verificar: `just test -p nfe-xml inf_ad_prod` e `just test-xml`

- [ ] **T4** — Texto padrão no cadastro do produto
  - Requisitos: R1
  - Arquivos: `crates/nfe-db/migrations/0015_informacoes_adicionais_produto.sql`, `crates/nfe-db/src/produtos.rs`
  - Teste: `ca7_*` em `crates/app/tests/cadastros.rs` (normaliza, sem texto, recusa sem gravar, produto antigo sem texto)
  - Verificar: `just test -p emissor-nfe ca7`

- [ ] **T5** — Texto da linha, validação e revisão no app
  - Requisitos: R2, R4, R5, R7, R9, R10
  - Arquivos: `crates/app/src/emissao/montagem.rs`, `crates/app/tests/*.rs`
  - Teste:
    - `montagem::tests::ca4_*` e `ca8_formulario_sem_o_texto_nas_linhas`;
    - em `emissao.rs`: `ca5_*`, `ca6_*`, `ca8_reenvio_*`, `ca9_*` e `ca11_*`.
  - Verificar: `just test -p emissor-nfe inf_ad_prod`

- [ ] **T6** — `infAdProd` em cinza no DANFE
  - Requisitos: R8
  - Arquivos: `crates/nfe-pdf/src/danfe.rs`
  - Teste: `danfe::tests::ca10_inf_ad_prod_em_cinza_abaixo_da_descricao`
  - Verificar: `just test -p nfe-pdf ca10`

- [ ] **T7** — Interface do cadastro e da emissão
  - Requisitos: R1, R2, R3, R7, R9
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/cadastros.js`, `crates/app/ui/js/emitir.js`
  - Teste: conferido à mão no roteiro (T8, CA12); `node --check` nos JS
  - Verificar: `just check`

- [ ] **T8** — Roteiro, arquitetura e changelog
  - Requisitos: R11
  - Arquivos: `docs/roteiro-app-homologacao-sp.md`, `docs/architecture.md`, `CHANGELOG.md`
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
