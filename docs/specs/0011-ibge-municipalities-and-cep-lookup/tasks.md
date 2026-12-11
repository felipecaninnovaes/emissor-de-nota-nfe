# 0011 — Tarefas

Cada tarefa é um commit, deixa `just check` verde ao terminar e tem um teste que a prova.

- [x] **T0** — plano e tarefas
  - Requisitos: —
  - Arquivos: `docs/specs/0011-ibge-municipalities-and-cep-lookup/{plan,tasks}.md`
  - Teste: —
  - Verificar: `just check`

- [x] **T1** — tabela de municípios e busca no `nfe-core`
  - Requisitos: R1, R2, R4 (regra)
  - Arquivos: `crates/nfe-core/dados/municipios.tsv`, `crates/nfe-core/src/{municipios,lib}.rs`
  - Teste: CA1, CA2, CA3; todo código de SP passa no `CodigoMunicipio::parse`; busca em menos de 50 ms; `municipio_oficial` com `3550307` (dígito) e `3500006` (fora da tabela)
  - Verificar: `just test -p nfe-core municipios`

- [ ] **T2** — nome oficial ao salvar emitente e destinatário
  - Requisitos: R4
  - Arquivos: `crates/nfe-db/src/{empresas,destinatarios,certificados}.rs`, testes do `nfe-db` e do app que montam formulários
  - Teste: CA4, CA5 (nada gravado), CA6 (linha antiga lida como está; salvar troca o nome)
  - Verificar: `just test -p nfe-db`

- [ ] **T3** — busca de município e de CEP por endereço no app
  - Requisitos: R2, R7, R8
  - Arquivos: `crates/app/src/{cep,comandos,main}.rs`, `crates/app/src/servicos/consultas.rs`, `crates/app/src/emissao/montagem.rs` (teste), `crates/app/tests/cadastros.rs`
  - Teste: CA6 (`xMun` do nome gravado), CA7, CA8; `buscar_municipios` devolve fonte e itens
  - Verificar: `just test -p emissor-nfe`

- [ ] **T4** — campo de município na interface
  - Requisitos: R3, R5, R6
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/estilo.css`, `crates/app/ui/js/{componentes,empresas,cadastros}.js`
  - Teste: manual (CA9); `node --check`
  - Verificar: `just check`

- [ ] **T5** — "Não sei o CEP"
  - Requisitos: R7, R8
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/{consultas,empresas,cadastros}.js`
  - Teste: manual (CA10); regras em T3
  - Verificar: `just check`

- [ ] **T6** — documentação
  - Requisitos: R9
  - Arquivos: `docs/architecture.md`, `CHANGELOG.md`, `docs/specs/README.md`, `docs/specs/0011-ibge-municipalities-and-cep-lookup/spec.md`
  - Teste: —
  - Verificar: `just check`

## Conferência manual (pessoa responsável, em homologação)
Os critérios CA9 e CA10 da spec, na ordem.

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
