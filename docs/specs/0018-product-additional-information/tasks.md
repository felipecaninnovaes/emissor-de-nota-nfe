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

- [x] **T3** — `infAdProd` no gerador
  - Requisitos: R6
  - Arquivos: `crates/nfe-xml/src/nfe.rs`, `crates/nfe-poc/src/config.rs`, `crates/app/src/emissao/montagem.rs`
  - Teste:
    - `nfe::tests::ca1_inf_ad_prod_so_no_item_com_texto` (quatro variantes), `ca3_inf_ad_prod_com_escape` e `inf_ad_prod_fora_do_leiaute_recusado`;
    - `#[ignore]`: `valida_no_xsd_oficial_inf_ad_prod` (CA1, CA3, CA5) e `assinatura_do_inf_ad_prod_confere_com_xmlsec1` (CA3);
    - CA2: os golden atuais passam sem mudar.
  - Verificar: `just test -p nfe-xml inf_ad_prod` e `just test-xml`

- [x] **T4** — Texto padrão no cadastro do produto
  - Requisitos: R1
  - Arquivos: `crates/nfe-db/migrations/0015_informacoes_adicionais_produto.sql`, `crates/nfe-db/src/produtos.rs`, `crates/nfe-db/tests/*.rs`
  - Teste: `produtos::ca7_informacoes_adicionais_do_produto` (normaliza, sem texto, recusa sem mudar nada) e `produtos::tests::produto_gravado_antes_da_0015_sem_texto` (lido por `Banco::produto`); checksum da 0015 em `migracoes_imutaveis`
  - Verificar: `just test -p nfe-db ca7`

- [x] **T5** — Texto da linha, validação e revisão no app
  - Requisitos: R2, R4, R5, R7, R9, R10
  - Arquivos: `crates/app/src/emissao/montagem.rs`, `crates/app/tests/comum/mod.rs`, `crates/app/tests/emissao.rs`
  - Teste:
    - `montagem::tests::ca8_formulario_sem_o_texto_nas_linhas`;
    - em `emissao.rs`: `ca4_texto_da_linha_normalizado`, `ca5_inf_ad_prod_longo_na_linha_2_sem_reservar`, `ca6_inf_ad_prod_com_caractere_fora_do_leiaute`, `ca8_reenvio_com_o_texto_do_formulario`, `ca9_revisao_com_o_inf_ad_prod_do_xml` e `ca11_auditoria_sem_o_texto_dos_itens`.
  - Verificar: `just test -p emissor-nfe --test emissao`

- [x] **T6** — `infAdProd` em cinza no DANFE
  - Requisitos: R8
  - Arquivos: `crates/nfe-pdf/src/danfe.rs`
  - Teste: `danfe::tests::ca10_inf_ad_prod_em_cinza_abaixo_da_descricao`
  - Verificar: `just test -p nfe-pdf ca10`

- [x] **T7** — Interface do cadastro e da emissão
  - Requisitos: R1, R2, R3, R7, R9
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/cadastros.js`, `crates/app/ui/js/emitir.js`
  - Teste: conferido à mão no roteiro (T8, CA12); `node --check` nos JS
  - Verificar: `just check`

- [x] **T8** — Roteiro, arquitetura e changelog
  - Requisitos: R11
  - Arquivos: `docs/roteiro-app-homologacao-sp.md`, `docs/architecture.md`, `CHANGELOG.md`
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
- T2: além da normalização e do nome do caractere, o `nfe-core` ganhou `texto_livre` e `TextoLivreRecusado`, que fazem a validação inteira (tamanho e caractere). Assim o cadastro e a linha não repetem a regra; o app acrescenta "troque-o e revise de novo" ao caractere recusado, como na spec 0014.
- T4: os testes de CA7 ficaram no `nfe-db` (`tests/produtos.rs` e o teste de unidade em `src/produtos.rs`, que abre o banco migrado com `Banco::com_pool`, privado da crate, e lê o produto por `Banco::produto`), e não em `app/tests/cadastros.rs`.
