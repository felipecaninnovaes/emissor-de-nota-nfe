# 0010 — Tarefas

Cada tarefa é um commit, deixa `just check` verde ao terminar e tem um teste que a prova.

- [x] **T0** — plano e tarefas
  - Requisitos: —
  - Arquivos: `docs/specs/0010-search-and-auto-lookup/{plan,tasks}.md`
  - Teste: —
  - Verificar: `just check`

- [x] **T1** — `nfe-core::texto::sem_acento_minusculo`
  - Requisitos: R1, R2
  - Arquivos: `crates/nfe-core/src/{texto,lib}.rs`
  - Teste: `texto::tests` (acentos, ç, NFD, pontuação intacta)
  - Verificar: `just test -p nfe-core texto`

- [x] **T2** — busca e paginação no `nfe-db`
  - Requisitos: R1, R2, R3, R5, R8
  - Arquivos: `crates/nfe-db/src/{busca,destinatarios,produtos,lib}.rs`, `crates/nfe-db/tests/busca.rs`
  - Teste: CA1, CA2, CA3, CA4, CA5, CA6; termo "./-"; `produtos_por_id` sem outro emitente; 5.000 destinatários em menos de 200 ms
  - Verificar: `just test -p nfe-db --test busca`

- [x] **T3** — erros de cadastro com campo
  - Requisitos: R15
  - Arquivos: `crates/nfe-db/src/{destinatarios,produtos,certificados}.rs`, testes do `nfe-db`
  - Teste: documento repetido começa com `"CPF/CNPJ: "`, código repetido com `"código: "`, senha errada com `"senha: "`
  - Verificar: `just test -p nfe-db`

- [x] **T4** — CRT sugerido na consulta de CNPJ
  - Requisitos: R11
  - Arquivos: `crates/app/src/cnpj.rs`
  - Teste: CA7 em `cnpj::testes`
  - Verificar: `just test -p emissor-nfe cnpj`

- [x] **T5** — serviços e comandos de busca, páginas, reenvio e "emitir outra"
  - Requisitos: R3, R5, R7, R8, R17
  - Arquivos: `crates/app/src/servicos/{cadastros,notas}.rs`, `crates/app/src/{comandos,main}.rs`, `crates/app/tests/cadastros.rs`
  - Teste: CA4 e CA5 pelo serviço; comandos novos com cofre bloqueado; `pode_emitir_outra` com destinatário ativo, desativado e nota não autorizada
  - Verificar: `just test -p emissor-nfe --test cadastros`

- [x] **T6** — diálogos: Enter, descartar alterações, erro junto do campo e máscaras
  - Requisitos: R13, R14, R15, R16
  - Arquivos: `crates/app/ui/js/{formularios,empresas,cadastros,detalhe}.js`, `crates/app/ui/index.html`
  - Teste: manual (CA13, CA14); `node --check`
  - Verificar: `just check`

- [x] **T7** — consulta automática de CNPJ e CEP
  - Requisitos: R9, R10, R11, R12
  - Arquivos: `crates/app/ui/js/{consultas,empresas,cadastros}.js`, `crates/app/ui/index.html`
  - Teste: manual (CA8, CA9); `node --check`
  - Verificar: `just check`

- [x] **T8** — busca e páginas nas telas Destinatários e Produtos
  - Requisitos: R8
  - Arquivos: `crates/app/ui/js/cadastros.js`, `crates/app/ui/index.html`
  - Teste: manual (CA12); regras em T2
  - Verificar: `just check`

- [x] **T9** — destinatário por busca na emissão
  - Requisitos: R3, R4
  - Arquivos: `crates/app/ui/js/{componentes,emitir,cadastros}.js`, `crates/app/ui/index.html`
  - Teste: manual (CA10)
  - Verificar: `just check`

- [x] **T10** — produto por busca na linha e reenvio da rejeitada
  - Requisitos: R5, R6, R7
  - Arquivos: `crates/app/ui/js/{emitir,cadastros}.js`, `crates/app/ui/estilo.css`
  - Teste: manual (CA10, CA11)
  - Verificar: `just check`

- [ ] **T11** — "Emitir outra para este destinatário"
  - Requisitos: R17
  - Arquivos: `crates/app/ui/js/{notas,emitir}.js`, `crates/app/ui/index.html`
  - Teste: manual (CA15); regra em T5
  - Verificar: `just check`

- [ ] **T12** — documentação
  - Requisitos: R18
  - Arquivos: `docs/architecture.md`, `CHANGELOG.md`, `docs/specs/README.md`, `docs/specs/0010-search-and-auto-lookup/spec.md`
  - Teste: —
  - Verificar: `just check`

## Conferência manual (pessoa responsável, em homologação)
Os critérios CA8 a CA15 da spec, na ordem.

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T5: as telas e a emissão passaram a pedir `listar_*` com termo vazio e 100 por página, só para continuarem funcionando até a T8 (telas) e a T9 e a T10 (emissão), que trocam essas chamadas. O teste de `pode_emitir_outra` foi para `tests/emissao.rs`, que já emite uma nota autorizada.
- T9: `marcarErro` e `limparErro` (`formularios.js`) passaram a achar o parágrafo de erro pelo id (`<campo>-erro`), e não pelo primeiro `.erro-campo` da célula: na emissão, o aviso do destinatário desativado fica na mesma célula e era apagado.
- T10: a linha nova começa sem produto (antes vinha o primeiro ativo que ainda não estava na nota), porque a busca não traz mais a lista inteira; "Revisar" com uma linha sem produto mostra "Escolha o produto desta linha." nela. Trocar o emitente limpa as linhas. Ao voltar à tela Emitir, os produtos das linhas são relidos com `produtos_por_id`, para o aviso de desativado continuar valendo. O `ligarCombobox` ganhou a opção `termo()`, porque o campo do produto mostra "código — descrição", que não é termo de busca.
