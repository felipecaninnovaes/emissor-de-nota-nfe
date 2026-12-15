# 0014 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — Spec, plano e tarefas
  - Requisitos: —
  - Arquivos: `docs/specs/0014-complementary-information/spec.md`, `plan.md`, `tasks.md`
  - Teste: —
  - Verificar: `just check`

- [x] **T2** — `infCpl` com o texto digitado no gerador
  - Requisitos: R3 (defesa no gerador), R4
  - Arquivos: `crates/nfe-core/src/tipos.rs`, `crates/nfe-core/src/lib.rs`, `crates/nfe-xml/src/nfe.rs`, `crates/nfe-xml/src/lib.rs`, `crates/nfe-poc/src/config.rs`
  - Teste:
    - `tipos::tests::primeiro_fora_do_tstring_nomeia_o_caractere` (R3);
    - `nfe::tests::ca1_inf_cpl_mencao_e_texto`, `ca2_inf_cpl_mencao_credito_e_texto`, `ca3_inf_cpl_regime_normal_so_com_texto`, `ca8_inf_cpl_com_escape` e `inf_cpl_fora_do_leiaute_recusado`;
    - `nfe::tests::valida_no_xsd_oficial_inf_cpl` e `assinatura_do_inf_cpl_confere_com_xmlsec1` (`#[ignore]`: CA1, CA2, CA3, CA6, CA8);
    - CA4: os golden atuais passam sem mudar.
  - Verificar: `just test -p nfe-xml inf_cpl` e `just test-xml`

- [x] **T3** — Campo no formulário, normalização, validação e revisão no app
  - Requisitos: R1, R2, R3, R5, R6, R7
  - Arquivos: `crates/app/src/emissao/montagem.rs`, `crates/app/tests/*.rs`
  - Teste:
    - `montagem::tests::ca5_normaliza_quebras_e_espacos`, `informacoes_recusadas_com_o_prefixo_do_campo` e `ca9_formulario_sem_o_campo_le_vazio`;
    - em `emissao.rs`: `ca6_informacoes_longas_recusadas_sem_reservar`, `ca7_informacoes_com_caractere_fora_do_leiaute`, `ca9_reenvio_com_o_texto_do_formulario`, `ca10_revisao_com_o_inf_cpl_do_xml` e `ca11_auditoria_sem_o_texto`.
  - Verificar: `just test -p emissor-nfe informacoes` e `just check`

- [x] **T4** — Campo, contador e revisão na tela Emitir
  - Requisitos: R1, R3, R5, R6
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/emitir.js`
  - Teste: conferido à mão no roteiro (T5); o comportamento no Rust já está coberto em T3
  - Verificar: `just check`

- [x] **T5** — Roteiro, arquitetura e changelog
  - Requisitos: R8
  - Arquivos: `docs/roteiro-app-homologacao-sp.md`, `docs/architecture.md`, `CHANGELOG.md`
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
- T2: o literal de `DadosNfe` do app ganhou `informacoes_complementares: None` já neste commit, para ele compilar e ficar verde; o texto do formulário entra em T3.
- T3, CA6: o teste do app monta a nota com 4.500 caracteres com o produto padrão (CSOSN 102). O caso com item 101 e o XSD está em `nfe::tests::valida_no_xsd_oficial_inf_cpl`.
- T4: sem teste automático de interface (o projeto não tem); a sintaxe do `emitir.js` foi conferida com `node --check`, e a tela é conferida nos passos 69 a 71 do roteiro.
