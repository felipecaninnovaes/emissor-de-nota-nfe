# 0020 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — Plano e tarefas
  - Requisitos: —
  - Arquivos: `docs/specs/0020-bling-products-import/plan.md`, `tasks.md`, `spec.md` (R9: `produto_editado`, com registro no histórico)
  - Teste: —
  - Verificar: `just check`

- [x] **T2** — Conferência das linhas no `nfe-db`
  - Requisitos: R2, R5, R6, R7 (resumo)
  - Arquivos: `crates/nfe-db/src/importacao.rs` (novo), `crates/nfe-db/src/lib.rs`
  - Conteúdo: `LinhaImportacao`, `ModoExistente`, `ErroLinha`, `Previa`/`Resumo`, a função pura `conferir` e `Banco::conferir_importacao`.
  - Teste:
    - `importacao::tests::erro_por_linha_e_campo`, `codigo_repetido_entre_marcadas_com_as_outras_linhas`, `repetido_so_conta_entre_marcadas`, `ja_cadastrado_inclui_desativado`, `resumo_por_modo`, `origem_fora_de_0_a_8`, `crt_3_recusado`;
    - `nfe-db/tests/importacao.rs::ca4_conferir_depois_de_corrigir`.
  - Verificar: `just test -p nfe-db importacao`

- [x] **T3** — Leitor do CSV do Bling e de-para
  - Requisitos: R3, R4
  - Arquivos:
    - `crates/app/src/csv_produtos.rs` (novo) e `crates/app/src/lib.rs`;
    - `crates/app/tests/fixtures/produtos.csv` (novo): as 59 colunas copiadas só do cabeçalho do arquivo de referência, sem nenhuma linha de dados dele. Tem BOM, CRLF, `"7\t"`, `"\t"`, NCM com pontos, `1.234,56`, `PÇ`, um "Inativo", um `0,00`, origem vazia e informações adicionais com quebra e espaços.

    Usa `nfe_db::importacao::LinhaImportacao` (T2).
  - Teste: `csv_produtos::tests::ca1_csv_sintetico`, `ca2_ordem_lf_sem_bom_e_aspas`, `ca3_sem_coluna_ncm`, `ca3_windows_1252`, `ca3_campos_a_menos_com_o_numero_da_linha`, `ca3_so_cabecalho`, `ca3_acima_de_10000_linhas`, `coluna_obrigatoria_repetida`, `coluna_desconhecida_ignorada`, `linha_em_branco_no_fim_ignorada_e_no_meio_recusada`
  - Verificar: `just test -p emissor-nfe csv_produtos`

- [x] **T4** — Gravação da importação numa transação
  - Requisitos: R6, R8, R9
  - Arquivos: `crates/nfe-db/src/importacao.rs`, `crates/nfe-db/src/produtos.rs` (extrai `inserir_produto_em`), `crates/nfe-db/tests/importacao.rs`
  - Teste: em `nfe-db/tests/importacao.rs`:
    - `ca5_ignorar_nao_muda_o_existente`, `ca5_atualizar_mantem_tributacao_e_situacao`;
    - `ca6_linha_com_erro_nao_grava_nada`, `ca6_desmarcada_nao_entra_e_quantidades`;
    - `ca7_cadastrado_entre_a_previa_e_a_gravacao` (nos dois modos);
    - `ca8_tributacao_padrao_e_inativo`;
    - `ca9_crt_3_nao_grava`;
    - `ca10_auditoria_por_produto_e_resumo_sem_texto`.

    Os testes atuais de `produtos.rs` passam sem mudar.
  - Verificar: `just test -p nfe-db`

- [x] **T5** — Serviço e comandos do app
  - Requisitos: R1, R2, R8, R9, R10
  - Arquivos: `crates/app/src/servicos/importacao.rs` (novo), `crates/app/src/servicos/mod.rs`, `crates/app/src/comandos.rs`, `crates/app/src/main.rs`, `crates/app/tests/importacao.rs` (novo)
  - Conteúdo: `ler_arquivo` (CRT 3 antes de abrir, 10 MB pelo `metadata`), `escolher_csv_produtos` (seletor, `None` ao cancelar), `conferir_importacao`, `importar_produtos` e o log só com as quantidades.
  - Teste: em `app/tests/importacao.rs`:
    - `ca1_le_o_csv_sintetico_do_disco`;
    - `ca3_arquivo_acima_de_10_mb_recusado`;
    - `ca4_previa_com_os_erros_e_conferir_corrigido`;
    - `ca8_produto_importado_sai_no_inf_ad_prod` (monta a emissão com a linha preenchida pelo texto do produto);
    - `ca9_crt_3_recusa_a_leitura`;
    - `ca10_auditoria_sem_o_nome_do_arquivo`;
    - `r10_busca_mostra_os_importados`.
  - Verificar: `just test -p emissor-nfe --test importacao`

- [x] **T6** — Interface: botão, prévia e grade
  - Requisitos: R1, R2, R7, R8, R10
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/js/importacao.js` (novo), `crates/app/ui/js/cadastros.js`, `crates/app/ui/estilo.css`
  - Conteúdo:
    - o botão, desabilitado com CRT 3 e com a explicação;
    - o resumo, a opção ignorar/atualizar e o filtro "só com erro";
    - a grade editável paginada de 100 em 100, com o erro junto da célula pelo `campo`;
    - "Conferir", e "Importar" desabilitado sem linha marcada;
    - o resultado e a lista recarregada.
  - Teste: conferido à mão no roteiro (T7, CA11); `node --check` nos JS
  - Verificar: `just check`

- [x] **T7** — Roteiro, arquitetura e changelog
  - Requisitos: R11
  - Arquivos:
    - `docs/roteiro-app-homologacao-sp.md`: importar, digitar um código, corrigir um 0,00, reimportar com "ignorar" e com "atualizar", emitir com um importado;
    - `docs/architecture.md`: leitor do CSV no app, conferência e gravação no `nfe-db`, o caminho fica no Rust;
    - `CHANGELOG.md`.
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T3: o CSV de teste com BOM e CRLF ficou fora do `mixed-line-ending` do pre-commit e com `-text` no `.gitattributes`; sem isso, o git e o hook trocariam o CRLF por LF. A coluna opcional repetida também recusa o arquivo, como a obrigatória, para não escolher uma das duas em silêncio.
- T5: além de `ler_arquivo`, o serviço tem `permitida`, que o comando chama antes de abrir o seletor: com CRT 3, nem o seletor abre (R2). O `ler_arquivo` também a chama.
- T6: além do `node --check`, a grade foi conferida numa cópia da interface com o Tauri simulado, servida em `127.0.0.1` (sem o banco): erros junto da célula, filtro, Conferir, troca da opção, desmarcar, Importar desabilitado sem linha marcada, recusa com erro, gravação e o botão com CRT 3. Por isso o foco agora volta ao mesmo campo quando a grade é redesenhada.
