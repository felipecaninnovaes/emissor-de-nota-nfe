# 0015 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — Plano e tarefas
  - Requisitos: —
  - Arquivos: `docs/specs/0015-ibs-cbs-waiver-simples/plan.md`, `tasks.md`
  - Teste: —
  - Verificar: `just check`

- [x] **T2** — Variante sem o grupo no gerador
  - Requisitos: R4, R5 (gerador)
  - Arquivos: `crates/nfe-xml/src/nfe.rs`
  - Teste: `nfe::tests::dispensa_simples_sem_o_grupo` (CA5: dois itens, sem `IBSCBS`, `IBSCBSTot` e `cAtivSN`; CRT 1 sem `tpRegimeIBSCBS`; `vNF` = soma; `infCpl`), `nfe::tests::dispensa_simples_so_com_crt_1`, `nfe::tests::dispensa_simples_ignora_a_classificacao`, `nfe::tests::dispensa_simples_com_informacoes_complementares` (R4 com o `infCpl` da spec 0014), `nfe::tests::valida_no_xsd_oficial_dispensa_simples` (`#[ignore]`)
  - Verificar: `just test -p nfe-xml dispensa` e `just test-xml`

- [x] **T3** — Opção no emitente (migração 0014)
  - Requisitos: R1 (banco)
  - Arquivos: `crates/nfe-db/migrations/0014_dispensa_simples.sql`, `crates/nfe-db/src/empresas.rs`, `crates/nfe-db/tests/empresas.rs`, `crates/nfe-db/tests/migracao_dispensa.rs` (novo)
  - Teste: `migracao_dispensa::emitentes_gravados_ficam_desligados` (CA1), `empresas::dispensa_comeca_desligada_e_persiste` (CA1), `empresas::formulario_sem_o_campo_vale_desligado`
  - Verificar: `just test -p nfe-db dispensa`

- [x] **T4** — Regra da dispensa e montagem da nota
  - Requisitos: R2, R3, R5, R6
  - Arquivos: `crates/app/src/emissao/regras.rs`, `crates/app/src/emissao/montagem.rs`, `crates/app/tests/emissao.rs`, `crates/app/tests/producao.rs`
  - Teste: `regras::testes::dispensa_ate_a_meia_noite_de_brasilia` (CA2, CA4), `montagem::tests::linhas_de_tributos_na_dispensa` (CA7), `producao::ca2_dispensa_ate_31_12_em_producao` (CA2), `producao::ca4_dispensa_sem_efeito_no_crt_3` (CA4), `emissao::ca3_dispensa_em_homologacao` (CA3, CA7), `emissao::ca6_dispensa_sem_aliquotas_e_com_cst_200` (CA6), `producao::ca9_dispensa_conferida_na_confirmacao` (CA9), `producao::reenvio_da_dispensa_em_2027` (R3, reenvio)
  - Verificar: `just test -p emissor-nfe dispensa`

- [x] **T5** — Interface: caixa, dica, detalhe e revisão
  - Requisitos: R1, R6
  - Arquivos: `crates/app/src/comandos.rs`, `crates/app/ui/index.html`, `crates/app/ui/js/empresas.js`, `crates/app/ui/js/detalhe.js`, `crates/app/ui/js/emitir.js`
  - Teste: `comandos::tests::opcoes_trazem_o_fim_da_dispensa`; a tela entra em CA10 (manual)
  - Verificar: `just test -p emissor-nfe comandos`

- [x] **T6** — DANFE sem o grupo
  - Requisitos: R7
  - Arquivos: `crates/nfe-pdf/src/leitura.rs`, `crates/nfe-pdf/src/danfe.rs` (só se o teste falhar)
  - Teste: `leitura::tests::le_nota_sem_ibs_cbs` e `danfe::tests::quadro_sem_ibs_cbs` (CA8)
  - Verificar: `just test -p nfe-pdf`

- [x] **T7** — Documentação
  - Requisitos: R8 (CA10 no roteiro)
  - Arquivos: `CHANGELOG.md`, `docs/architecture.md`, `docs/roteiro-app-homologacao-sp.md`
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T2: o `match` exaustivo de `montagem.rs` já ganhou o braço da variante nova (a linha `IBS_CBS_NAO_INFORMADO` de R6), para o commit compilar; os testes dela ficam na T4.
- T3: a mudança da opção entra no detalhe da auditoria ("dispensa do IBS/CBS no Simples ligada/desligada"), por mudar o conteúdo fiscal das notas.
- T6: os testes passaram sem mudar `leitura.rs` nem `danfe.rs`: a leitura já deixa vazio o que falta no XML.
- Depois do merge: a renumeração 0014 → 0015 trocou também o comentário da 1ª linha de `0014_dispensa_simples.sql`, e o banco que já tinha aplicado a migração recusou abrir ("migration 14 was previously applied but has been modified"). O arquivo voltou aos bytes originais (o comentário cita "spec 0014" para sempre), e `nfe-db/tests/migracoes_imutaveis.rs` passou a travar o checksum de toda migração publicada.
