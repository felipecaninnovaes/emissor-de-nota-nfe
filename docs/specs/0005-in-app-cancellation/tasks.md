# 0005 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — `nfe-xml` lê os eventos do `retConsSitNFe`
  - Requisitos: R6
  - Arquivos: `crates/nfe-xml/src/retornos.rs` (campos `ch_nfe`, `tp_evento` e `n_seq_evento` em `RetEvento`; `eventos_da_consulta`; exemplo `ret_cons_sit_com_evento`)
  - Teste: `retornos::tests::le_eventos_da_consulta_e_recorta_os_bytes`, `retornos::tests::consulta_sem_evento_devolve_vazio`
  - Verificar: `just test -p nfe-xml retornos`

- [x] **T2** — DANFE com a marca "CANCELADA"
  - Requisitos: R9
  - Arquivos: `crates/nfe-pdf/src/danfe.rs`, `crates/nfe-pdf/src/lib.rs`
  - Teste: `danfe::tests::cancelada_tem_a_marca_em_todas_as_folhas` (3 folhas), `danfe::tests::autorizada_nao_tem_marca_de_cancelada`
  - Verificar: `just test -p nfe-pdf`

- [x] **T3** — migração 0008 e `nfe-db::cancelamentos`
  - Requisitos: R4, R5, R6, R7, R8, R10, R11
  - Arquivos: `crates/nfe-db/migrations/0008_cancelamentos.sql`, `crates/nfe-db/src/{cancelamentos,notas,lib}.rs`, `crates/nfe-db/tests/cancelamentos.rs`
  - Teste, em `nfe-db/tests/cancelamentos.rs`:
    - pedido só em nota autorizada;
    - um pedido vivo por nota;
    - registrado deriva `Cancelada`;
    - rejeitado mantém `Autorizada` e aceita novo pedido;
    - incerto não bloqueia `reservar_numero`;
    - interrompido vira incerto;
    - a auditoria não tem a justificativa nem `<`;
    - a migração sobre um banco na 0007 funciona com as chaves estrangeiras ligadas.
  - Verificar: `just test -p nfe-db`

- [x] **T4** — XSD de evento embutido no app
  - Requisitos: R3
  - Arquivos: `crates/app/src/xsd.rs`
  - Teste: `xsd::tests::cobre_todos_os_xsd_da_pasta`, estendido para `evento-cancelamento-v1.00`
  - Verificar: `just test -p emissor-nfe xsd`

- [x] **T5** — desfecho puro do cancelamento
  - Requisitos: R2, R5, R6
  - Arquivos: `crates/app/src/emissao/cancelamento.rs`, `crates/app/src/emissao/mod.rs`
  - Teste: unitários em `emissao::cancelamento::tests`:
    - envio: 135, 136, 155, 573, rejeição no lote e no `retEvento`, `SemConexao`, incerto e ilegível;
    - consulta: 101 com evento, 101 sem evento casado, 100;
    - justificativa com 14, 15, 255 e 256 caracteres e com espaços nas pontas (CA2);
    - prazo de 1 h e de 25 h (CA3).
  - Verificar: `just test -p emissor-nfe cancelamento`

- [x] **T6** — serviço `cancelar` e `preparar`
  - Requisitos: R1, R2, R3, R4, R5, R7, R10, R11
  - Arquivos:
    - `crates/app/src/servicos/{cancelamento,notas,mod}.rs`;
    - `crates/app/src/estado.rs` (mensagem);
    - `crates/app/src/servicos/cofre.rs` (mensagem do bloquear);
    - `crates/app/tests/comum/mod.rs` (chave pelo `<chNFe>`);
    - `crates/app/tests/cancelamento.rs`.
  - Teste:
    - CA1, CA2, CA3;
    - CA5: certificado vencido, `ValidadorRecusa` e xmllint ausente; nada gravado e nenhum pedido;
    - CA6: com o `portao`, o evento já está gravado em `enviando`;
    - CA7, CA8, CA9, CA12;
    - a concorrência do CA14.
  - Verificar: `just test -p emissor-nfe --test cancelamento`

- [x] **T7** — consultar o cancelamento incerto e recuperar na abertura do cofre
  - Requisitos: R6, R10
  - Arquivos: `crates/app/src/servicos/cancelamento.rs`, `crates/app/src/servicos/cofre.rs`, `crates/app/tests/cancelamento.rs`
  - Teste:
    - CA10: a falha depois do envio deixa o cancelamento incerto, sem reenvio; a consulta com 101 deixa a nota cancelada, com o proc montado sobre o `evento` devolvido pela consulta (revisão: antes, sobre o guardado);
    - CA11: 100 vira rejeitado; uma falha na consulta mantém incerto;
    - a reabertura do CA14.
  - Verificar: `just test -p emissor-nfe --test cancelamento`

- [x] **T8** — exportar a nota cancelada
  - Requisitos: R9, R11
  - Arquivos: `crates/app/src/servicos/exportar.rs`, `crates/app/tests/exportar.rs`
  - Teste:
    - CA13: os três arquivos ficam idênticos aos guardados, e a segunda exportação não sobrescreve;
    - a exportação da autorizada não muda;
    - o caso `sem_fontes`.
  - Verificar: `just test -p emissor-nfe --test exportar`

- [x] **T9** — comandos Tauri e interface
  - Requisitos: R1, R2, R8
  - Arquivos: `crates/app/src/{comandos,main}.rs`, `crates/app/ui/index.html`, `crates/app/ui/js/notas.js`
  - Teste: a regra é coberta pelos testes de serviço do T6 e do T7; a interface entra no roteiro manual.
  - Verificar: `just check` e abrir o app

- [x] **T10** — auditoria e log do fluxo completo
  - Requisitos: R11
  - Arquivos: `crates/app/tests/fluxo_cancelamento.rs`, num processo próprio porque o log é global
  - Teste: CA15. Percorre rejeitado, incerto, consultado, registrado e exportado, e confere que a auditoria e o log não têm a justificativa, `<`, a senha nem os bytes do `.pfx`.
  - Verificar: `just test -p emissor-nfe --test fluxo_cancelamento`

- [x] **T11** — XSD e assinatura reais
  - Requisitos: R3
  - Arquivos: `crates/app/tests/cancelamento.rs`, com `#[ignore = "precisa do xmllint no PATH (just test-xml)"]`
  - Teste:
    - CA4: o lote capturado passa no `EnvEventoCancelamento`, e o `xmlsec1 --id-attr:Id infEvento` confere a assinatura;
    - CA7: o `procEventoNFe` guardado passa no `ProcEventoCancelamento`.
  - Verificar: `just test-xml`

- [x] **T12** — documentação
  - Requisitos: R12
  - Arquivos: `docs/roteiro-app-homologacao-sp.md` (emitir, cancelar, exportar; o CA16 é executado pelo usuário), `docs/architecture.md`, `CHANGELOG.md` `[Unreleased]`, `docs/specs/README.md`
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T3: `DesfechoCancelamento::Registrado` também leva `c_stat`/`x_motivo`, e `Incerto` leva `c_stat` (a 573 fica no histórico); entrou `cancelamento_registrado(nota_id)` para a exportação. O teste da 0007 passou a conferir a última versão em vez de 7.
- T5 e T6: os testes do desfecho e do serviço foram escritos junto com o código, não antes; todos passaram na primeira execução. O `consultar` do serviço entrou no commit da T6; o teste dele é da T7.
- T8: a exportação também recusa a autorizada com cancelamento pendente de confirmação (R6: nada de exportação), coberto por `cancelamento_incerto_nao_exporta`.
- T9: a lista de notas não tinha filtro; entrou um `<select>` de situação (R8 pede filtro). A interface não foi aberta nesta sessão: fica para o roteiro manual.
- T11: o `xmlsec1` não está instalado nesta máquina; `ca4_assinatura_confere_xmlsec1` só roda no job `xml` do CI. O teste de XSD rodou localmente com o `xmllint`.
- T12: o CA16 (roteiro manual, passos 28–34) fica para o usuário executar e registrar; a spec segue "aprovada" até esse registro, como a 0004.
