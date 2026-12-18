# 0019 — Tarefas

Cada tarefa é um commit, deixa `just check` verde ao terminar e tem um teste que a prova.

- [x] **T1** — plano, tarefas e ajuste da R2
  - Requisitos: —
  - Arquivos: `docs/specs/0019-ncm-lookup/{spec,plan,tasks}.md`
  - Teste: —
  - Verificar: `just check`

- [x] **T2** — gerador `gerar_ncm`
  - Requisitos: R2, R3
  - Arquivos: `crates/nfe-core/examples/gerar_ncm.rs`, `crates/nfe-core/Cargo.toml`
  - Teste: CA2 (capítulo, 4 a 8 dígitos, hifens, `:` e `.`, "-- Outros", texto repetido, marcação HTML, entrada fora da vigência, cabeçalho); erro com campo ausente
  - Verificar: `just test -p nfe-core --example gerar_ncm`

- [x] **T3** — tabela NCM embutida e busca no `nfe-core`
  - Requisitos: R1, R2, R4
  - Arquivos: `crates/nfe-core/dados/ncm.tsv`, `crates/nfe-core/src/{ncm,texto,municipios,lib}.rs`, `.pre-commit-config.yaml`
  - Teste: CA1, CA3, CA4, CA5; busca em menos de 50 ms
  - Verificar: `just test -p nfe-core ncm`

- [x] **T4** — comando `buscar_ncm` e descrição do NCM nas respostas de produto
  - Requisitos: R4, R7, R8
  - Arquivos: `crates/app/src/{comandos,main}.rs`, `crates/app/src/servicos/{consultas,cadastros}.rs`, `crates/app/tests/cadastros.rs`
  - Teste: `buscar_ncm` devolve data, ato e itens; CA6 (lista, busca e por id com `61091000` e `61091099`)
  - Verificar: `just test -p emissor-nfe`

- [x] **T5** — campo NCM com busca no diálogo de produto
  - Requisitos: R5, R6
  - Arquivos: `crates/app/ui/{index.html,estilo.css}`, `crates/app/ui/js/{componentes,cadastros}.js`
  - Teste: CA7 (manual)
  - Verificar: `just check`

- [x] **T6** — descrição do NCM na lista de produtos e na busca da emissão
  - Requisitos: R7, R8
  - Arquivos: `crates/app/ui/js/{cadastros,emitir}.js`
  - Teste: CA8 (manual)
  - Verificar: `just check`

- [x] **T7** — documentação
  - Requisitos: R9
  - Arquivos: `docs/architecture.md`, `CHANGELOG.md`
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T3: o TSV gerado do JSON de 18/12/2026 tem 2,97 MB (10.516 códigos), acima da estimativa de 1 a 2 MB; sem compactação, como decidido com a pessoa responsável. O hook `check-added-large-files` (500 KB) ganhou exceção só para `crates/nfe-core/dados/ncm.tsv`.
- T4: `ProdutoComNcm` implementa `Deref<Target = Produto>`, então os testes que leem `p.id` dos produtos ficam como estavam (o plano previa trocá-los por `p.produto.id`); só um `unwrap` num campo virou `as_ref().unwrap()`.
