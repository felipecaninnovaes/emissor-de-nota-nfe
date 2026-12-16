# 0016 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — Spec, plano e tarefas
  - Requisitos: —
  - Arquivos: `docs/specs/0016-copy-search-and-shortcuts/spec.md`, `plan.md`, `tasks.md`
  - Teste: —
  - Verificar: `just check`

- [x] **T2** — Busca e meses das notas no banco
  - Requisitos: R7, R8
  - Arquivos: `crates/nfe-db/src/busca.rs`, `crates/nfe-db/src/notas.rs`
  - Teste: `busca::tests::termo_de_nota_*`, `busca::tests::mes_em_brasilia`, `busca::tests::mes_da_tela`, `busca::tests::rotulo_do_mes`, `notas::tests::busca_de_notas_com_10000_notas_em_menos_de_200_ms`
  - Verificar: `just test -p nfe-db busca`

- [x] **T3** — Serviço e comandos: filtros, meses e "Copiar"
  - Requisitos: R1, R2, R7, R8
  - Arquivos: `crates/app/src/servicos/notas.rs`, `crates/app/src/comandos.rs`, `crates/app/src/main.rs`, `crates/app/tests/notas.rs` (novo), `crates/app/tests/emissao.rs`
  - Teste: `notas::ca1_pode_copiar_por_situacao`, `notas::ca1_incerta_nao_copia`, `notas::ca2_formulario_da_copia`, `notas::ca3_formulario_antigo`, `notas::ca5_busca_por_nome_numero_e_chave`, `notas::ca6_chave_de_tentativa_anterior`, `notas::ca7_digitos_demais`, `notas::ca8_meses_em_brasilia`, `notas::ca9_so_o_emitente`, `emissao::ca2_copia_emite_com_o_proximo_numero`
  - Verificar: `just test -p emissor-nfe notas`

- [x] **T4** — Tela Notas: busca, mês e contagem
  - Requisitos: R8, R9
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/notas.js`
  - Teste: CA12 (manual)
  - Verificar: `just check`

- [x] **T5** — Copiar nota, chave e protocolo
  - Requisitos: R1 a R5, R10
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/notas.js`, `crates/app/ui/js/emitir.js`
  - Teste: CA10 e CA13 (manuais); a regra é a de T3
  - Verificar: `just check`

- [x] **T6** — Copiar produto
  - Requisitos: R6
  - Arquivos: `crates/app/ui/js/cadastros.js`, `crates/app/tests/cadastros.rs`
  - Teste: `cadastros::ca4_produto_copiado_com_outro_codigo`; CA11 (manual)
  - Verificar: `just test -p emissor-nfe cadastros`

- [x] **T7** — Atalhos da emissão
  - Requisitos: R11, R12
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/emitir.js`, `crates/app/ui/js/componentes.js`
  - Teste: CA14 (manual)
  - Verificar: `just check`

- [ ] **T8** — Documentação
  - Requisitos: R13
  - Arquivos: `CHANGELOG.md`, `docs/roteiro-app-homologacao-sp.md`, `docs/architecture.md`
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- **T7:** a busca com lista (`ligarCombobox`) deixa passar o Ctrl+Enter (⌘+Enter): antes ela segurava todo Enter, e o atalho de revisar não valeria com o foco no produto ou no destinatário. O Enter sozinho continua sem enviar a emissão; nos diálogos de cadastro, Ctrl+Enter num campo de município passa a salvar, como nos outros campos.
- **T3:** `servicos::notas::listar` ficou como está (os testes atuais a usam) e chama `buscar`, a função nova com `termo` e `mes`.
- **T2:** o teste de desempenho ficou em `notas.rs` (`#[cfg(test)]`), porque grava as 10.000 notas direto na tabela, numa transação, e o pool não sai do crate. `buscar_notas` filtra lendo só id, número, nome e data e carrega a nota inteira só das que casam: montar as 10.000 notas inteiras levava ~150 ms no build de depuração, perto do limite. Sem termo nem mês, a lista é a de `notas()`, como hoje.
