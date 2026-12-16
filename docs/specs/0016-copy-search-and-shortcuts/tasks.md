# 0016 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — Spec, plano e tarefas
  - Requisitos: —
  - Arquivos: `docs/specs/0016-copy-search-and-shortcuts/spec.md`, `plan.md`, `tasks.md`
  - Teste: —
  - Verificar: `just check`

- [ ] **T2** — Busca e meses das notas no banco
  - Requisitos: R7, R8
  - Arquivos: `crates/nfe-db/src/busca.rs`, `crates/nfe-db/src/notas.rs`, `crates/nfe-db/tests/busca.rs`
  - Teste: `busca::tests::termo_de_nota_*`, `busca::tests::mes_em_brasilia`, `busca::tests::rotulo_do_mes`, `busca::busca_de_notas_com_10000_notas_em_menos_de_200_ms`
  - Verificar: `just test -p nfe-db busca`

- [ ] **T3** — Serviço e comandos: filtros, meses e "Copiar"
  - Requisitos: R1, R2, R7, R8
  - Arquivos: `crates/app/src/servicos/notas.rs`, `crates/app/src/comandos.rs`, `crates/app/src/main.rs`, `crates/app/tests/notas.rs` (novo), `crates/app/tests/emissao.rs`
  - Teste: `notas::ca1_pode_copiar_por_situacao`, `notas::ca2_formulario_da_copia`, `notas::ca3_formulario_antigo`, `notas::ca5_busca_por_nome_numero_e_chave`, `notas::ca6_chave_de_tentativa_anterior`, `notas::ca7_digitos_demais`, `notas::ca8_meses_em_brasilia`, `notas::ca9_so_o_emitente`, `emissao::ca2_copia_emite_com_o_proximo_numero`
  - Verificar: `just test -p emissor-nfe notas`

- [ ] **T4** — Tela Notas: busca, mês e contagem
  - Requisitos: R8, R9
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/notas.js`
  - Teste: CA12 (manual)
  - Verificar: `just check`

- [ ] **T5** — Copiar nota, chave e protocolo
  - Requisitos: R1 a R5, R10
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/notas.js`, `crates/app/ui/js/emitir.js`
  - Teste: CA10 e CA13 (manuais); a regra é a de T3
  - Verificar: `just check`

- [ ] **T6** — Copiar produto
  - Requisitos: R6
  - Arquivos: `crates/app/ui/js/cadastros.js`, `crates/app/tests/cadastros.rs`
  - Teste: `cadastros::ca4_produto_copiado_com_outro_codigo`; CA11 (manual)
  - Verificar: `just test -p emissor-nfe cadastros`

- [ ] **T7** — Atalhos da emissão
  - Requisitos: R11, R12
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/emitir.js`
  - Teste: CA14 (manual)
  - Verificar: `just check`

- [ ] **T8** — Documentação
  - Requisitos: R13
  - Arquivos: `CHANGELOG.md`, `docs/roteiro-app-homologacao-sp.md`, `docs/architecture.md`
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
