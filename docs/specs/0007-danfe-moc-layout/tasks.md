# 0007 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T0** — Leiaute da NT 2026.010 a partir do PDF oficial (antes de qualquer código)
  - Escopo:
    - o usuário salva o PDF da NT 2026.010 v1.00 na pasta do projeto (ex.: `docs/referencias/`, fora do git);
    - preencher a seção "Leiaute da NT 2026.010" do `plan.md`: quadros na ordem, rótulo, tag e regra de ausente;
    - registrar no histórico da spec a mudança de R2 (CRT), R4 (blocos de totais e regra de ausente), R6 (colunas agrupadas) e R8 (resolvido), e de CA2, CA4, CA6 e CA8, e marcar as questões em aberto como resolvidas.
  - Requisitos: R2, R4, R6, R8
  - Arquivos: `docs/specs/0007-danfe-moc-layout/{spec,plan}.md`
  - Teste: —
  - Verificar: `just check`

- [x] **T1** — `nfe-xml`: menção do Simples Nacional em `infAdic/infCpl`
  - Requisitos: R10
  - Arquivos: `crates/nfe-xml/src/nfe.rs`
  - Teste: `nfe_xml::nfe::tests::{mencao_do_simples_em_infcpl, xml_da_fase_0_nao_muda, valida_no_xsd_oficial}`, testes do `nfe-poc`
  - Verificar: `just test -p nfe-xml`, `just test-xml`, `just check`

- [x] **T2** — `nfe-pdf`: `formato.rs` (valores, decimais, CNPJ/CPF/CEP, data e hora)
  - Requisitos: R9
  - Arquivos: `crates/nfe-pdf/src/formato.rs`, `crates/nfe-pdf/src/lib.rs`
  - Teste: `nfe_pdf::formato::tests::*` (inclui o CNPJ alfanumérico do CA11)
  - Verificar: `just test -p nfe-pdf`

- [x] **T3** — `nfe-pdf`: `leitura.rs` com todos os campos do `procNFe`
  - Requisitos: R2, R3, R4, R5, R6, R7, R8, R11
  - Arquivos: `crates/nfe-pdf/src/leitura.rs`, `crates/nfe-pdf/src/danfe.rs`, `crates/nfe-pdf/src/lib.rs`
  - Teste: `nfe_pdf::leitura::tests::*` (tpNF 0, destinatário com CPF sem IE e sem fone, `transporta` com `vol`, sem `infAdic` do CA10, IEST ausente)
  - Verificar: `just test -p nfe-pdf`

- [x] **T4** — `nfe-pdf`: quadros da 1ª folha (canhoto, cabeçalho, IE/IEST/CNPJ, destinatário, totais da NT, transportador)
  - Requisitos: R1, R2, R3, R4, R5, R8, R9
  - Arquivos: `crates/nfe-pdf/src/danfe.rs`
  - Teste: `nfe_pdf::danfe::tests::{tipo_da_nota_e_emitente, destinatario_cnpj_e_cpf, totais_da_nt, transporte_sem_e_com_transportador, campo_longo_nao_invade}`
  - Verificar: `just test -p nfe-pdf`

- [x] **T5** — `nfe-pdf`: quadro de produtos na disposição da NT (colunas como dados, linhas empilhadas)
  - Requisitos: R6, R8
  - Arquivos: `crates/nfe-pdf/src/danfe.rs`
  - Teste: `nfe_pdf::danfe::tests::{colunas_fiscais_do_item, tres_folhas_em_ordem, item_no_fim_da_folha, gera_pdf_de_varias_folhas}` (990 itens)
  - Verificar: `just test -p nfe-pdf`

- [x] **T6** — `nfe-pdf`: dados adicionais com continuação e paginação generalizada
  - Requisitos: R1, R7, R11
  - Arquivos: `crates/nfe-pdf/src/danfe.rs`
  - Teste: `nfe_pdf::danfe::tests::{canhoto_so_na_primeira, infcpl_curto_na_primeira, infcpl_longo_continua, um_item_uma_folha, cancelada_tem_a_marca_em_todas_as_folhas}`
  - Verificar: `just test -p nfe-pdf`, `just check`

- [x] **T7** — Documentação: CHANGELOG, architecture e roteiro (o CA13 fica com o usuário)
  - Requisitos: R12
  - Arquivos: `CHANGELOG.md`, `docs/architecture.md`, `docs/roteiro-app-homologacao-sp.md`
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T4: o valor de um campo reduz de 8 para 7 pt, e não para 6 pt como dizia o plano, porque a spec (Restrições) pede valor com 7 pt ou mais; se não couber, quebra em linhas e o campo cresce para baixo. O canhoto (CA1) já entrou no T4. O desenho passa a medir os quadros sem desenhar (`Pintor` sem superfície) para saber onde os itens começam na 1ª folha.
- T5: larguras das colunas ajustadas pela medida real a 7 pt (DESCRIÇÃO 3,6; CST / CFOP 1,8; QTD / UN 1,5; VLR UNIT 1,5; VLR TOTAL 1,6; BASES 2,4; ALÍQUOTAS 3,3; VALOR DOS TRIBUTOS 3,3), para "CSOSN 0102" e os pares "IBS MUN x% / IS y%" caberem numa linha. A fixture do regime normal virou `leitura::tests::proc_regime_normal`, usada também pelos testes do desenho.
- T6: o quadro de dados adicionais da 1ª folha leva 7 linhas de cada lado (`infCpl` em INFORMAÇÕES COMPLEMENTARES, `infAdFisco` em RESERVADO AO FISCO); o resto continua linha a linha em "DADOS ADICIONAIS (CONTINUAÇÃO)", na largura do quadro original. `infAdFisco` longo também continua, para nada ser cortado. Os rótulos das colunas de produtos passaram a quebrar ("DESCRIÇÃO DO PRODUTO / SERVIÇO" não cabia em 3,6 cm). Conferido também a olho, em PDFs de amostra de 1 e 4 folhas.
- T7: o status da spec continua "aprovada". Como nas specs anteriores, ela passa a "implementada" num commit à parte, depois que o usuário executa o roteiro (passos 46–50, CA13).
