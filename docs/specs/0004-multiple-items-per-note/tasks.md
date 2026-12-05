# 0004 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — `nfe-xml`: `DadosNfe.itens` (1 a 990) com `nItem` sequencial; a CLI passa uma lista de 1 item
  - Requisitos: R1
  - Arquivos: `crates/nfe-xml/src/nfe.rs`, `crates/nfe-poc/src/config.rs`, `crates/app/src/emissao/montagem.rs` (só `itens: vec![…]`)
  - Teste: `nfe_xml::nfe::tests::xml_da_fase_0_nao_muda`, `nfe_xml::nfe::tests::recusa_zero_ou_991_itens`, testes atuais do `nfe-poc`
  - Verificar: `just test -p nfe-xml`, `just check`

- [x] **T2** — `nfe-xml`: `calcular_valores` por item, totais como soma e teto do `vNF`; XSD com 3 e com 990 itens
  - Requisitos: R1, R2
  - Arquivos: `crates/nfe-xml/src/nfe.rs`, `crates/nfe-xml/src/lib.rs`
  - Teste: `nfe_xml::nfe::tests::{totais_sao_soma_dos_itens, soma_acima_do_teto_recusada, valida_no_xsd_oficial}`
  - Verificar: `just test -p nfe-xml`, `just test-xml`

- [x] **T3** — Formulário em lista no app e migração `0007_formulario_itens.sql`
  - Escopo: `FormularioEmissao.itens`; montagem por linha com a mensagem da linha; `Revisao.itens` com os tributos de `calcular_valores`; `DetalheNota.quantidade_itens`
  - Requisitos: R3, R4, R5, R6, R7 (backend)
  - Arquivos: `crates/app/src/emissao/montagem.rs`, `crates/app/src/servicos/notas.rs`, `crates/nfe-db/migrations/0007_formulario_itens.sql`, construtores de formulário em `crates/app/tests/*`
  - Teste: `nfe-db/tests/migracao_formulario.rs`, `app/tests/emissao.rs::{linhas_invalidas_recusadas_sem_reservar, revisao_com_tres_linhas}`
  - Verificar: `just test -p nfe-db`, `just test -p emissor-nfe`, `just check`

- [x] **T4** — Emissão e reenvio com vários itens: SEFAZ falsa, rejeitada antiga reenviada e 990 linhas
  - Requisitos: R3, R5, R6, R7
  - Arquivos: `crates/app/tests/emissao.rs`, `crates/app/tests/reconciliacao.rs`, `crates/app/tests/comum/mod.rs` (e o serviço, se os testes acharem falha)
  - Teste: `autorizada_com_tres_itens`, `reenvio_troca_itens`, `reenvio_com_produto_desativado`, `rejeitada_antiga_reenviada`
  - Verificar: `just check`

- [x] **T5** — Interface
  - Escopo: tabela de linhas com o total; revisão com todas as linhas; reenvio com a linha marcada; quantidade de itens no detalhe
  - Requisitos: R3, R4, R5, R7
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/emitir.js`, `crates/app/ui/js/notas.js`, `crates/app/ui/estilo.css`
  - Teste: conferência manual com `just app`; a página com a CSP num `<meta>` fora do app
  - Verificar: `just check`, roteiro manual

- [x] **T6** — `nfe-pdf`: DANFE com várias folhas
  - Escopo: ler todos os `det`; `quebrar` e `paginar`; uma página por folha, com o cabeçalho repetido e "Folha X/Y"
  - Requisitos: R8
  - Arquivos: `crates/nfe-pdf/src/danfe.rs`
  - Teste: `nfe_pdf::danfe::tests::{um_item_uma_folha, tres_folhas_em_ordem, quebra_descricao_longa, item_no_fim_da_folha, gera_pdf_de_varias_folhas}`
  - Verificar: `just test -p nfe-pdf`
  - Não depende de T3 a T5 e pode ser feita antes delas.

- [x] **T7** — Documentação: CHANGELOG, architecture e o passo de vários itens no roteiro (o CA14 fica com o usuário)
  - Requisitos: R9
  - Arquivos: `CHANGELOG.md`, `docs/architecture.md`, `docs/roteiro-app-homologacao-sp.md`, `docs/specs/0004-multiple-items-per-note/spec.md` (status)
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T1, T2: num commit só; gerar um `det` por item já exige os valores por item, então separar deixaria um passo intermediário artificial.
- T3: o CA12 no app é coberto por `montagem::tests::formulario_migrado_le_como_lista`, que lê a mesma fixture (`nfe-db/tests/fixtures/formulario-migrado.json`) que o teste da migração confere como saída do SQL, e não por um reenvio de ponta a ponta, porque os testes do app não têm como gravar uma nota no formato antigo antes da 0007. Entre T3 e T5 a tela ainda manda o formulário antigo.
- T7: o CA14 (passos 23–27 do roteiro) foi executado pelo usuário em 2026-12-05 e a spec passou a "implementada".
- Revisão: o teste do DANFE confere os textos desenhados em cada folha (cabeçalho, chave e "Folha X/Y"), não só a quantidade de páginas.
