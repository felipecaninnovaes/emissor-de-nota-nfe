# 0013 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — Plano, tarefas e ADR da tributação no produto
  - Requisitos: — (decisão das Questões em aberto da spec)
  - Arquivos: `docs/specs/0013-per-product-taxation/plan.md`, `tasks.md`, `docs/adr/0013-taxation-on-the-product.md`, `docs/adr/README.md`, `spec.md` (link do ADR)
  - Teste: —
  - Verificar: `just check`

- [x] **T2** — Tipos da tributação no `nfe-core`
  - Requisitos: R1, R2, R3, R4, R5, R6
  - Arquivos: `crates/nfe-core/src/cadastro.rs`, `crates/nfe-core/src/lib.rs`
  - Teste: `cadastro::tests::cfop_com_prefixo_do_destino` (CA2: 6102, 510, "51a2" recusados como interno; 5102 recusado como interestadual; 5405 e 6405 aceitos), `cadastro::tests::cbenef_8_ou_10_ou_sem_cbenef` (CA4: `SP123456`, `SP12345678`, `SEM CBENEF` aceitos; `SP1234`, `SP 123456` recusados), `cadastro::tests::class_trib_comeca_pelo_cst` (CA5), `cadastro::tests::reducao_maior_que_0_e_menor_que_100` (CA5), `cadastro::tests::cst_icms_exige_campos` (tabela de R4 e R5), `cadastro::tests::listas_so_com_os_codigos` (R1, R3, R4, R6)
  - Verificar: `just test -p nfe-core`

- [x] **T3** — Migração 0012 e tributação no cadastro do produto
  - Requisitos: R1, R2, R3, R4, R5, R6, R7, R8 (cadastro), R9
  - Arquivos: `crates/nfe-db/migrations/0012_tributacao_produto.sql`, `crates/nfe-db/src/produtos.rs`, `crates/nfe-db/tests/produtos.rs`, `crates/nfe-db/tests/migracao_tributacao.rs` (novo), `crates/app/src/servicos/cadastros.rs`, `crates/app/src/comandos.rs` (`opcoes_emissao`), `crates/app/tests/cadastros.rs`, `crates/app/ui/index.html`, `crates/app/ui/js/cadastros.js`
  - Teste: `migracao_tributacao::produtos_antigos_ficam_com_os_padroes` (CA1: origem 0, 5102/6102, CSOSN 102, 000/000001, sem CST nem `cBenef`), `produtos::crt1_exige_csosn_da_lista` (CA3), `produtos::crt3_exige_campos_do_cst` (CA3: 20 sem redução, 51 sem diferimento, 00 sem alíquota), `produtos::cst_que_nao_usa_o_campo_nao_grava` (R4), `produtos::cbenef_obrigatorio_pelo_cst` (CA4: 40 sem `cBenef` recusado; 00 sem `cBenef` aceito), `produtos::ibs_cbs_200_e_410` (CA5), `produtos::edicao_mantem_o_grupo_do_outro_regime` (R8), `cadastros::salvar_produto_usa_o_crt_do_emitente`
  - Verificar: `just test -p nfe-db` e `just test -p emissor-nfe cadastros`

- [x] **T4** — Percentual de crédito do Simples e aviso do CRT 2 e 4 no emitente
  - Requisitos: R13 (cadastro), R15 (cadastro)
  - Arquivos: `crates/nfe-db/src/empresas.rs`, `crates/nfe-db/tests/empresas.rs`, `crates/nfe-core/src/cadastro.rs` (`Crt::emite`), `crates/app/src/comandos.rs`, `crates/app/ui/index.html`, `crates/app/ui/js/empresas.js`
  - Teste: `empresas::pcredsn_de_0_a_100_e_data_so_quando_muda` (R15), `empresas::crt_2_e_4_salvam` (CA18a), `cadastro::tests::so_crt_1_e_3_emitem` e `comandos::tests::aviso_do_crt_sem_emissao` (CA18a)
  - Verificar: `just test -p nfe-db empresas` e `just test -p nfe-core`

- [x] **T5** — Destinatário de qualquer UF
  - Requisitos: R10
  - Arquivos: `crates/nfe-db/migrations/0013_destinatario_qualquer_uf.sql`, `crates/nfe-core/src/cadastro.rs` (`InscricaoEstadual::parse`, `ie_do_destinatario`), `crates/nfe-db/src/destinatarios.rs`, `crates/nfe-db/tests/destinatarios.rs`, `crates/nfe-db/tests/migracao_tributacao.rs`, `crates/app/ui/index.html`, `crates/app/ui/js/cadastros.js`
  - Teste: `destinatarios::outra_uf_com_ie_de_formato` (CA7: MG, município de MG, IE 0623079040081 aceito; MG com município de SP recusado; SP com dígito errado recusado), `cadastro::tests::ie_por_uf`, `migracao_tributacao::destinatarios_de_sp_preservados`
  - Verificar: `just test -p nfe-db` e `just test -p nfe-core`
  - Desvio: os 9 municípios da tabela do IBGE com o verificador fora da regra (PI, PE, MG, RS, GO) passam a ser aceitos pela tabela em `CodigoMunicipio::parse` (teste `codigo_do_municipio_de_outras_ufs`); "Não sei o CEP" só aparece com SP.

- [x] **T6** — ICMS, CFOP, `cBenef`, CRT e `idDest` por item no gerador
  - Requisitos: R5, R12, R13 (XML), R17
  - Arquivos: `crates/nfe-xml/src/nfe.rs`, `crates/nfe-xml/src/lib.rs`, `crates/nfe-poc/src/config.rs`, `crates/app/src/emissao/montagem.rs` (só monta os itens com a tributação do produto; as recusas vêm na T8)
  - Teste: golden `nfe::tests::xml_da_fase_0_nao_muda` sem edição (CA1), `nfe::tests::simples_101_com_credito` (CA9), `nfe::tests::simples_csosn_103_300_400_com_origem` (CA10), `nfe::tests::regime_normal_icms00` (CA12), `nfe::tests::regime_normal_20_51_40_90` (CA14), `nfe::tests::cbenef_no_prod` (CA15), `nfe::tests::crt_2_e_4_recusados`, `nfe::tests::cfop_casa_com_id_dest`, `nfe::tests::valida_no_xsd_oficial_icms_por_item` (`#[ignore]`)
  - Verificar: `just test -p nfe-xml` e `just test-xml`
  - Desvio: a montagem do app já recusa o produto sem o grupo do CRT (mensagem de R8) e escolhe o CFOP do produto pelo destino; os testes dessas recusas e do CFOP da linha ficam na T8 e na T9. `just test-xml` rodou sem os testes do `xmlsec1`, que não está instalado nesta máquina (o CI roda).

- [x] **T7** — IBS/CBS por item, regime regular de 2027 e `gRed`
  - Requisitos: R18 (XML), R19
  - Arquivos: `crates/nfe-xml/src/nfe.rs`, `crates/nfe-xml/src/lib.rs`, `crates/nfe-poc/src/config.rs`, `crates/app/src/emissao/montagem.rs` (classificação do produto em cada item)
  - Teste: `nfe::tests::regular_2027_base_sem_icms` (CA16: `vBC` 82.00 e as alíquotas fixas), `nfe::tests::cst_200_com_gred` (CA16: `pRedAliq` 60.0000 e `pAliqEfet` = alíquota × 0,4), `nfe::tests::cst_410_fora_dos_totais` (CA16, CA17 no XML do Simples), `nfe::tests::simples_2027_item` e os outros do Simples sem edição, `nfe::tests::valida_no_xsd_oficial_ibs_cbs_por_item` (`#[ignore]`)
  - Verificar: `just test -p nfe-xml` e `just test-xml`
  - Desvio: `IbsCbsSimples::tributacao_integral` virou `IbsCbsSimples::efetivas`, sem CST nem `cClassTrib`, que passaram ao item. A montagem do app já usa o `Regular2027` com CRT 3 e as regras de 2027; a recusa de R14 fica na T8. `just test-xml` rodou sem os testes do `xmlsec1`.

- [x] **T8** — Regras e recusas da emissão
  - Requisitos: R8, R13, R14, R15, R16, R18, R20
  - Arquivos: `crates/app/src/emissao/regras.rs`, `crates/app/src/emissao/montagem.rs`, `crates/app/tests/comum/mod.rs`, `crates/app/tests/emissao.rs`, `crates/app/tests/producao.rs`
  - Teste: `regras::testes::aliquota_interestadual` (CA13), `regras::testes::regime_normal_so_em_2027_na_producao` (CA19), `emissao::ca6_produto_sem_cst_nada_reserva` (CA6), `emissao::ca11_sem_pcredsn_nada_reserva` (CA11), `emissao::ca17_simples_com_cst_200_recusado` (CA17), `emissao::ca18_crt_2_e_4_recusados` (CA18, nos três caminhos), `emissao::ca20_difal_recusado_no_crt3` (CA20), `producao::ca19_virada_do_regime_normal` (CA19), `montagem::tests::aviso_de_pcredsn_antigo` (R15)
  - Verificar: `just test -p emissor-nfe`
  - Desvio: a lista de 7% de R16 inclui o DF, como diz o parêntese da spec ("DF incluso no Centro-Oeste") e a Resolução do Senado 22/1989, embora a lista da spec não traga a sigla. `Regras::Simples2027` virou `Regras::Ano2027`. Testes a mais: `emissao::regime_normal_em_homologacao_em_2026` (CA19 em Homologação) e `emissao::aliquota_interestadual_na_nota` (CA13 na nota).

- [x] **T9** — CFOP da linha e destino da operação
  - Requisitos: R11
  - Arquivos: `crates/app/src/emissao/montagem.rs`, `crates/app/tests/emissao.rs`, `crates/app/ui/index.html`, `crates/app/ui/js/emitir.js`
  - Teste: `emissao::ca8_cfop_pelo_destino` (CA8: MG → 6102 e `idDest` 2; 6108 aceito; 5102 recusado com a linha; SP → 5102 e `idDest` 1), `emissao::ca23_reenvio_com_o_cfop_guardado` (CA23), `montagem::tests::formulario_sem_cfop_usa_o_do_produto`
  - Verificar: `just test -p emissor-nfe emissao`
  - Desvio: as linhas voltam ao CFOP do produto quando a troca de destinatário muda o `idDest` (de MG para RJ, o CFOP trocado fica). A tela também ganhou `ufAtual()` em `navegacao.js`. A interface não tem teste automatizado: o comportamento foi conferido só por `node --check` e pelos testes do Rust.

- [x] **T10** — Revisão com o ICMS de cada item
  - Requisitos: R21
  - Arquivos: `crates/app/src/emissao/montagem.rs`, `crates/app/tests/emissao.rs`, `crates/app/ui/js/emitir.js`
  - Teste: `emissao::ca21_revisao_do_regime_normal` (CA21: "CFOP 5102", "CST 00", "ICMS 18%: R$ 18,00", base e ICMS totais, sem o texto fixo), `montagem::tests::linhas_de_tributos_por_regra` (Simples com crédito, 410 fora da soma)
  - Verificar: `just test -p emissor-nfe`
  - Desvio: o ICMS do item vai em texto (`["base R$ 100,00", "ICMS 18%: R$ 18,00"]`, mais o diferido no CST 51). A linha "PIS e COFINS" ficou sem o CFOP, que agora aparece em cada item. A base e o ICMS totais aparecem na tela pelo CRT do emitente do topo.

- [x] **T11** — DANFE com o ICMS do item
  - Requisitos: R22
  - Arquivos: `crates/nfe-pdf/src/leitura.rs`, `crates/nfe-pdf/src/danfe.rs` (só se algum teste falhar)
  - Teste: `danfe::tests::ca22_regime_normal` (CST 000, CFOP 5102, base 100,00, alíquota 18,00, ICMS 18,00, quadro com base e ICMS), `danfe::tests::ca22_simples_101` (CSOSN 0101); os testes da nota antiga sem edição
  - Verificar: `just test -p nfe-pdf`
  - Sem mudança de código: a leitura de `leitura.rs` já tirava do XML o CST/CSOSN com a origem, o CFOP e o ICMS. A tarefa entrou só com os testes.

- [ ] **T12** — Documentação e roteiro de homologação
  - Requisitos: R23
  - Arquivos: `CHANGELOG.md`, `docs/architecture.md`, `docs/roteiro-app-homologacao-sp.md`, `docs/specs/0013-per-product-taxation/spec.md` (status)
  - Teste: — (CA24 é manual, da pessoa responsável)
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
