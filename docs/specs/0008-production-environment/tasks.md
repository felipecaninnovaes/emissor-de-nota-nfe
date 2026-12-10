# 0008 — Tarefas

Cada tarefa é um commit, deixa `just check` verde ao terminar e tem um teste que a prova.

- [x] **T0** — plano, tarefas e ADR 0011
  - Requisitos: —
  - Arquivos: `docs/specs/0008-production-environment/{plan,tasks}.md`, `docs/adr/0011-production-environment-and-numbering.md`, `docs/adr/README.md`, `docs/specs/README.md`
  - Teste: —
  - Verificar: `just check`

- [x] **T1** — tipo `Ambiente` no `nfe-core`
  - Requisitos: R1
  - Arquivos: `crates/nfe-core/src/{ambiente,lib}.rs`, `crates/nfe-db/src/empresas.rs` (`pub use nfe_core::Ambiente`)
  - Teste: `ambiente::tests` (`tp_amb`, `texto`/`de`, serde em minúsculas)
  - Verificar: `just test -p nfe-core ambiente`

- [x] **T2** — URLs de Produção e ambiente no `ClienteSefaz`
  - Requisitos: R7
  - Antes de codificar: conferir no Portal da NF-e a tabela de web services de Produção da SEFAZ-SP
  - Arquivos:
    - `crates/nfe-sefaz/src/lib.rs` (`Servico::url_sp`, `BASE_PRODUCAO_SP`, `ClienteSefaz::novo(.., ambiente)`);
    - `crates/nfe-poc/src/main.rs`, `crates/app/src/{comandos,raizes}.rs` (passam `Homologacao`)
  - Teste: CA11 em `urls_de_homologacao_inalteradas` e `urls_de_producao_sp`
  - Verificar: `just test -p nfe-sefaz`

- [x] **T3** — `nfe-xml` com ambiente em NF-e, pedidos e eventos
  - Requisitos: R7
  - Arquivos:
    - `crates/nfe-xml/src/{nfe,pedidos}.rs`;
    - na CLI: `crates/nfe-poc/src/{operacoes,emitir,eventos,config}.rs`;
    - no app, provisoriamente com `Homologacao`: `crates/app/src/servicos/*.rs` e `crates/app/src/emissao/montagem.rs`
  - Teste:
    - os testes de XML exato de hoje passam sem alteração (invariante de homologação);
    - `producao_tpamb_1_e_xnome_real`;
    - `pedidos_em_producao_tem_tpamb_1`;
    - `evento_em_producao_tem_tpamb_1` (cancelamento e CC-e);
    - `destinatario_sem_nome_recusado_em_producao`;
    - `nfe-xml/tests/assinaturas.rs` estendido para Produção (`#[ignore]`).
  - Verificar: `just test -p nfe-xml`, `just test -p nfe-poc`, `just test-xml`

- [x] **T4** — DANFE de nota de Produção
  - Requisitos: R8
  - Arquivos: `crates/nfe-pdf/src/danfe.rs` (somente testes)
  - Teste (CA12):
    - `producao_sem_marca_de_homologacao` (nenhuma folha com "SEM VALOR FISCAL" nem o texto de homologação);
    - `producao_cancelada_tem_a_marca_em_todas_as_folhas`.
  - Verificar: `just test -p nfe-pdf`

- [x] **T5** — migração 0010 e numeração por ambiente
  - Requisitos: R1, R2, R11
  - Arquivos: `crates/nfe-db/migrations/0010_ambiente_producao.sql`, `crates/nfe-db/src/{empresas,numeracao,notas}.rs`, `crates/nfe-db/tests/migracao_ambiente.rs`
  - Começar pelo teste de migração. Se o SQLCipher recusar a recriação com `defer_foreign_keys`, parar e trazer o plano B.
  - Teste, em `migracao_ambiente.rs`:
    - CA1: sobre um banco na 0009 com FKs ligadas, com notas, tentativas, XMLs, cancelamentos e CC-e:
      - tudo fica intacto e marcado `homologacao`;
      - a numeração é a mesma;
      - o emitente está em homologação;
      - `PRAGMA foreign_key_check` volta vazio;
    - CA2 (banco): o mesmo (série, número) nos dois ambientes, e a reserva de Produção não mexe na numeração de homologação;
    - as regras de `alterar_numeracao` valem por ambiente;
    - `notas(empresa, ambiente)` filtra.
  - Verificar: `just test -p nfe-db`

- [x] **T6** — ativação e volta no banco
  - Requisitos: R4, R5, R12
  - Arquivos: `crates/nfe-db/src/{ambiente,lib,cancelamentos,cartas_correcao}.rs`, `crates/nfe-db/tests/ambiente.rs`
  - Teste:
    - `envio_sem_resposta` acusa nota, cancelamento ou CC-e pendente, em qualquer ambiente;
    - `ativar_producao` e `voltar_homologacao` recusam com pendência e preservam a numeração de cada ambiente nas trocas;
    - a auditoria fica na mesma transação e cita série, número e `cStat`;
    - o detalhe de `nfe_enviada`, `nfe_cancelamento_enviado` e `nfe_carta_correcao_enviada` cita o ambiente.
  - Verificar: `just test -p nfe-db`

- [x] **T7** — roteamento pelo ambiente no app
  - Requisitos: R2, R6, R7
  - Arquivos:
    - `crates/app/src/servicos/{notas,status,cancelamento,carta_correcao}.rs`;
    - `crates/app/src/emissao/montagem.rs`;
    - `crates/app/src/comandos.rs`;
    - `crates/app/tests/comum/mod.rs` (a `SefazSimulada` grava o ambiente);
    - `crates/app/tests/producao.rs`.
  - Teste:
    - CA2;
    - CA9 nos dois sentidos (cancelamento, CC-e e consulta);
    - CA10: XML capturado com `tpAmb` 1 e `xNome` real; evento de nota de Produção com `tpAmb` 1;
    - nota revisada em homologação e confirmada depois da troca: recusada;
    - os testes existentes com `<tpAmb>2` continuam passando.
  - Verificar: `just test -p emissor-nfe`

- [x] **T8** — barreira de 2027 e relógio injetável
  - Requisitos: R9
  - Arquivos: `crates/app/src/emissao/{barreira,mod}.rs`, `crates/app/src/servicos/notas.rs` (`preparar_em`, `reenviar_em`, `dhEmi` a partir do `agora`), `crates/app/tests/producao.rs`
  - Teste:
    - unitários em `emissao::barreira::tests`;
    - CA13:
      - às 00:00 de 01/01/2027 em Brasília, revisar, confirmar e reenviar são recusados, sem gravar e sem pedido à SEFAZ;
      - às 23:59 de 31/12/2026, é aceito;
      - em homologação, em 2027, é aceito.
  - Verificar: `just test -p emissor-nfe barreira`, `just test -p emissor-nfe --test producao`

- [x] **T9** — serviço de ambiente (ativar e voltar)
  - Requisitos: R3, R4, R5, R12
  - Arquivos: `crates/app/src/servicos/{ambiente,mod}.rs`, `crates/app/tests/ambiente.rs`
  - Teste:
    - CA3: CNPJ diferente ou vazio recusa; com ou sem pontuação aceita; alfanumérico em minúsculas aceita;
    - CA4: série 2 e número 1.501 fazem a primeira nota de Produção ser a 1.501; série 890 e número 0 são recusados sem consultar;
    - CA5: nota, cancelamento ou CC-e incertos em homologação recusam a ativação e a volta;
    - CA6: sem certificado, certificado vencido ou sem responsável técnico recusam sem consultar;
    - CA7: o status vai com `tpAmb` 1 e ambiente de Produção; 107 ativa; 108 e `SemConexao` recusam com o motivo;
    - CA8: as trocas preservam a numeração, e a nova ativação mostra a de Produção guardada;
    - concorrência com `EmAndamento`.
  - Verificar: `just test -p emissor-nfe --test ambiente`

- [x] **T10** — comandos Tauri e interface
  - Requisitos: R1, R3, R5, R10, R11
  - Arquivos: `crates/app/src/{comandos,main}.rs`, `crates/app/ui/index.html`, `crates/app/ui/js/{navegacao,empresas,detalhe,emitir,notas}.js`, `crates/app/ui/estilo.css`
  - Teste: a regra fica coberta pelos testes de serviço (filtro da lista na T5 e na T7, `Revisao.ambiente` na T7); CA14 e CA15 entram no roteiro manual.
  - Verificar: `just check` e abrir o app em homologação

- [x] **T11** — auditoria e log do fluxo completo
  - Requisitos: R12
  - Arquivos: `crates/app/tests/fluxo_producao.rs` (processo próprio)
  - Teste (CA16): ativação recusada, ativação, emissão, cancelamento e volta para homologação. Cada passo fica registrado com o ambiente, e nem a auditoria nem o log contêm `<`, a senha, os bytes do `.pfx` ou o CNPJ digitado.
  - Verificar: `just test -p emissor-nfe --test fluxo_producao`

- [x] **T12** — XSD e assinatura reais em Produção no app
  - Requisitos: R7
  - Arquivos: `crates/app/tests/producao.rs` (`#[ignore = "precisa do xmllint no PATH (just test-xml)"]`)
  - Teste (CA10): o lote de NF-e e os eventos de cancelamento e CC-e de uma nota de Produção passam no XSD, e o `xmlsec1` confere as assinaturas.
  - Verificar: `just test-xml` (o `xmlsec1` roda no job `xml` do CI)

- [x] **T13** — documentação
  - Requisitos: R13
  - Arquivos: `docs/roteiro-app-producao-sp.md`, `docs/architecture.md`, `CLAUDE.md`, `CHANGELOG.md` (`[Unreleased]`), `docs/specs/README.md`
  - O roteiro cobre: a cópia do cofre antes de atualizar, o CSRT conferido e o CA17, que a pessoa responsável executa e registra.
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T2: o `nfe-sefaz` passa a depender do `nfe-core` (para o `Ambiente`); as URLs de Produção conferem com a tabela do Portal (2026-12-10).
- T3: os testes de Produção foram escritos junto com o código, não antes. O `xmlsec1` não está instalado nesta máquina; `tres_assinaturas_conferem_xmlsec1` (agora nos dois ambientes) só roda no job `xml` do CI, e o XSD dos pedidos rodou localmente nos dois ambientes.
- T5: a recriação com `defer_foreign_keys` funcionou de primeira no SQLCipher (plano B dispensado), e entrou `violacao_adiada_desfaz_a_migracao`, que prova o rollback da ADR 0011. A reserva em Produção depende da ativação, então a parte de banco do CA2 (o mesmo número nos dois ambientes pela API) fica na T6; na T5, o mesmo número é provado no esquema. O app já lê a numeração do ambiente atual do emitente, e `listar_notas` aceita o ambiente como opcional (sem ele, vale o do emitente), para a interface seguir funcionando até a T10.
- T7: a confirmação recebe `Esperado { ambiente, serie, numero }` em vez de três parâmetros soltos. O reenvio usa o ambiente **da nota** (é onde o número está reservado). Correção da revisão: o reenvio é uma emissão, e a spec só deixa emitir em Produção com o emitente em Produção; por isso ele é recusado quando o emitente está em outro ambiente. A consulta cruzada do CA9 (nota incerta de um ambiente, com o emitente no outro) não acontece, porque o R4 impede a troca com envio sem resposta; por isso a consulta é provada no ambiente da nota em Produção. O detalhe da auditoria `status_consultado` passa a começar por `ambiente …;`. `emitir.js` já manda o ambiente e a série esperados.
- T8: a barreira não entrou em `motivos_de_bloqueio`, porque o reenvio usa o ambiente da nota e não o do emitente. A disponibilidade, a revisão e a confirmação conferem a barreira no ambiente do emitente; o reenvio confere no ambiente da nota. Os testes do CA13 ficaram em `app/tests/producao.rs`, e a nova `certificado_valido_em_2027` garante que o certificado de teste não vence antes da data.
- T9: entrou `Banco::conferir_nova_numeracao`, que confere a numeração pedida antes de consultar a SEFAZ (o CA4 exige recusar sem consultar). `PreparoAtivacao.pendencia` mostra o envio sem resposta já no diálogo. O CNPJ alfanumérico em minúsculas fica coberto pelo teste de unidade `cnpj_confere`, porque o cenário do app tem CNPJ numérico. Os casos de cancelamento e CC-e pendentes do CA5 estão em `nfe-db/tests/ambiente.rs`.
- T10: o JS passou no `node --check`. O app não foi aberto pelo agente, porque usaria o cofre e o banco reais; a conferência visual (CA14, CA15) fica no roteiro. Fora do plano: a lista de emitentes mostra o selo "Produção", e a revisão de um reenvio mostra o ambiente da nota.
- T12: `ca10_producao_valida_no_xsd` passou localmente com o `xmllint`. `ca10_producao_assinaturas_conferem_xmlsec1` não roda aqui, porque esta máquina não tem o `xmlsec1`; ele roda no job `xml` do CI.
- T13: CSRT conferido em 10/12/2026 na NT 2018.005 v1.52 (só o Paraná exige; SP não é citado) e no portal da SEFAZ-SP (nada sobre CSRT); o roteiro manda conferir no portal e explica a rejeição 975. A spec passa a "implementada" no índice, e as questões em aberto foram marcadas como resolvidas.
