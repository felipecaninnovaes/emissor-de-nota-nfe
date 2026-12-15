# 0014 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — Spec, plano e tarefas
  - Requisitos: —
  - Arquivos: `docs/specs/0014-complementary-information/spec.md`, `plan.md`, `tasks.md`
  - Teste: —
  - Verificar: `just check`

- [ ] **T2** — `infCpl` com o texto digitado no gerador
  - Requisitos: R3 (defesa no gerador), R4
  - Arquivos: `crates/nfe-core/src/tipos.rs`, `crates/nfe-core/src/lib.rs`, `crates/nfe-xml/src/nfe.rs`, `crates/nfe-xml/src/lib.rs`, `crates/nfe-poc/src/config.rs`
  - Teste:
    - `tipos::tests::primeiro_fora_do_tstring_nomeia_o_caractere` (R3);
    - `nfe::tests::ca1_mencao_e_texto`, `ca2_mencao_credito_e_texto`, `ca3_regime_normal_so_com_texto`, `ca8_texto_com_escape` e `texto_fora_do_leiaute_recusado`;
    - `nfe::tests::valida_no_xsd_oficial_inf_cpl` e `assinatura_do_inf_cpl_confere_com_xmlsec1` (`#[ignore]`: CA1, CA2, CA3, CA6, CA8);
    - CA4: os golden atuais passam sem mudar.
  - Verificar: `just test -p nfe-xml inf_cpl` e `just test-xml`

- [ ] **T3** — Campo no formulário, normalização, validação e revisão no app
  - Requisitos: R1, R2, R3, R5, R6, R7
  - Arquivos: `crates/app/src/emissao/montagem.rs`, `crates/app/tests/*.rs`
  - Teste:
    - `montagem::tests::ca5_normaliza_quebras_e_espacos` e `ca9_formulario_sem_o_campo_le_vazio`;
    - em `emissao.rs`: `ca6_texto_longo_recusado_sem_reservar`, `ca7_caractere_fora_do_leiaute_recusado`, `ca9_reenvio_com_o_texto_do_formulario`, `ca10_revisao_com_o_inf_cpl_do_xml` e `ca11_auditoria_sem_o_texto`.
  - Verificar: `just test -p emissor-nfe informacoes` e `just check`

- [ ] **T4** — Campo, contador e revisão na tela Emitir
  - Requisitos: R1, R3, R5, R6
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/emitir.js`
  - Teste: conferido à mão no roteiro (T5); o comportamento no Rust já está coberto em T3
  - Verificar: `just check`

- [ ] **T5** — Roteiro, arquitetura e changelog
  - Requisitos: R8
  - Arquivos: `docs/roteiro-app-homologacao-sp.md`, `docs/architecture.md`, `CHANGELOG.md`
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
