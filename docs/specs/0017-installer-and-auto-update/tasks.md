# 0017 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — `xmllint` sem janela de console no Windows e o do lado do executável primeiro
  - Requisitos: R3, R4
  - Arquivos: `crates/nfe-xml/src/xsd.rs`, `crates/app/src/xsd.rs`
  - Teste: `xsd::tests::usa_o_xmllint_ao_lado_do_executavel`, `xsd::tests::sem_xmllint_ao_lado_usa_o_do_path`
  - Verificar: `just test -p emissor-nfe xsd`

- [x] **T2** — Reserva da atualização no backend
  - Requisitos: R9
  - Arquivos: `crates/app/src/estado.rs`
  - Teste: `estado::testes::atualizacao_espera_as_operacoes_em_andamento`, `estado::testes::atualizacao_reservada_recusa_operacoes_na_sefaz`
  - Verificar: `just test -p emissor-nfe atualizacao`

- [ ] **T3** — Plugin do updater, comandos e interface
  - Requisitos: R7, R8, R10
  - Arquivos: `crates/app/Cargo.toml`, `src/main.rs`, `src/comandos.rs`, `tauri.conf.json`, `ui/`, `deny.toml`
  - Teste: T2 cobre a trava; interface manual
  - Verificar: `just check`, `just deny`

- [ ] **T4** — Bundle, xmllint compilado, `just instalador` e workflow
  - Requisitos: R1, R2, R5, R6
  - Arquivos: `crates/app/tauri*.json`, `crates/app/xmllint/compilar.ps1`, `justfile`, `.github/workflows/instalador.yml`, `.gitignore`
  - Teste: manual (CA5)
  - Verificar: `just instalador`

- [ ] **T5** — Documentação e changelog
  - Arquivos: `docs/distribuicao.md`, `docs/architecture.md`, `CHANGELOG.md`, `README.md`, índices de specs e ADRs

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T2: a reserva ficou em `Estado::reservar_atualizacao` (e não num `servicos::atualizacao`), porque precisa dos campos privados de `Estado` e do mutex de `em_andamento`.
