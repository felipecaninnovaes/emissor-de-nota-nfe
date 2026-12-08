# 0006 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — XSD da CC-e no repositório e no `nfe-xml`
  - Requisitos: R3
  - Arquivos: `xsd/evento-cce-v1.00/`, `xsd/README.md`, `crates/nfe-xml/src/xsd.rs`
  - Teste: `xsd::tests` confere que os caminhos novos existem
  - Verificar: `just test -p nfe-xml xsd`

- [x] **T2** — `Correcao` no `nfe-core`
  - Requisitos: R1, R3
  - Arquivos: `crates/nfe-core/src/{tipos,lib}.rs`
  - Teste: `tipos::tests::correcao_*`: 14, 15, 1000 e 1001 caracteres, quebra de linha, `&` e `<` (CA2)
  - Verificar: `just test -p nfe-core`

- [x] **T3** — evento 110110 no `nfe-xml`
  - Requisitos: R3
  - Arquivos: `crates/nfe-xml/src/{pedidos,retornos,lib}.rs`
  - Teste:
    - `pedidos::tests::evento_de_cancelamento_nao_muda`: caracterização escrita antes do refactor;
    - `pedidos::tests::evento_de_carta_correcao`: Id, `nSeqEvento`, `xCondUso` e escape.
  - Verificar: `just test -p nfe-xml`

- [x] **T4** — migração 0009 e `nfe-db::cartas_correcao`
  - Requisitos: R4, R5, R6, R7, R8, R10, R11
  - Arquivos: `crates/nfe-db/migrations/0009_cartas_correcao.sql`, `crates/nfe-db/src/{cartas_correcao,cancelamentos,notas,lib}.rs`, `crates/nfe-db/tests/cartas_correcao.rs`
  - Teste: sequência, limite de 20, um pendente por nota, rejeitado não conta, cancelamento e carta pendentes se excluem, interrompida vira incerta, selo na nota, auditoria sem a correção
  - Verificar: `just test -p nfe-db`

- [x] **T5** — XSD da CC-e embutido no app
  - Requisitos: R3
  - Arquivos: `crates/app/src/xsd.rs`
  - Teste: `xsd::tests` estendido
  - Verificar: `just test -p emissor-nfe xsd`

- [x] **T6** — desfecho puro da CC-e
  - Requisitos: R5, R6
  - Arquivos: `crates/app/src/emissao/{carta_correcao,mod}.rs`
  - Teste: `emissao::carta_correcao::tests`, com as duas tabelas do plano
  - Verificar: `just test -p emissor-nfe carta_correcao`

- [x] **T7** — serviço `preparar` e `enviar`, e o R7 no cancelamento
  - Requisitos: R1, R2, R3, R4, R5, R7, R10, R11
  - Arquivos: `crates/app/src/servicos/{carta_correcao,cancelamento,notas,mod}.rs`, `crates/app/src/estado.rs`, `crates/app/src/servicos/cofre.rs`, `crates/app/tests/carta_correcao.rs`
  - Teste: CA1, CA2, CA3, CA5, CA6, CA7, CA8, CA9, CA12 e a concorrência do CA15
  - Verificar: `just test -p emissor-nfe --test carta_correcao`

- [x] **T8** — consultar a CC-e incerta e recuperar na abertura do cofre
  - Requisitos: R6, R10
  - Arquivos: `crates/app/src/servicos/{carta_correcao,cofre}.rs`, `crates/app/tests/carta_correcao.rs`
  - Teste: CA10, CA11 e a reabertura do CA15
  - Verificar: `just test -p emissor-nfe --test carta_correcao`

- [x] **T9** — exportar com as CC-e
  - Requisitos: R9, R11
  - Arquivos: `crates/app/src/servicos/exportar.rs`, `crates/app/tests/exportar.rs`
  - Teste: CA13 e CA14
  - Verificar: `just test -p emissor-nfe --test exportar`

- [x] **T10** — comandos Tauri e interface
  - Requisitos: R1, R2, R8
  - Arquivos: `crates/app/src/{comandos,main}.rs`, `crates/app/ui/index.html`, `crates/app/ui/js/notas.js`, `crates/app/ui/estilo.css`
  - Teste: a regra está nos testes de serviço; a interface entra no roteiro manual
  - Verificar: `just check`

- [x] **T11** — auditoria e log do fluxo completo
  - Requisitos: R11
  - Arquivos: `crates/app/tests/fluxo_carta_correcao.rs`
  - Teste: CA16
  - Verificar: `just test -p emissor-nfe --test fluxo_carta_correcao`

- [x] **T12** — XSD e assinatura reais
  - Requisitos: R3
  - Arquivos: `crates/app/tests/carta_correcao.rs` (`#[ignore]`)
  - Teste: CA4 e o proc do CA7
  - Verificar: `just test-xml`

- [ ] **T13** — documentação
  - Requisitos: R12
  - Arquivos: `docs/roteiro-app-homologacao-sp.md`, `docs/architecture.md`, `CHANGELOG.md`, `docs/specs/README.md`, `spec.md` (questões fechadas)
  - Teste: —
  - Verificar: `just check`

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T4: os tipos de situação, XML e desfecho da carta são os do cancelamento, reexportados com nomes próprios (`SituacaoCartaCorrecao` e afins), em vez de cópias.
- T6: na consulta, o evento casado sem `cStat` de registro deixa a carta incerta (não rejeitada); no envio, um `retEvento` de outro `tpEvento` ou de outra sequência também deixa incerta; o 155 (só do cancelamento) é rejeição para a carta.
- T7 e T8: entraram num commit só (serviço, consulta, recuperação na abertura do cofre e os testes CA1 a CA3, CA5 a CA12 e CA15), porque o serviço e os testes da consulta compartilham o mesmo arquivo de teste e os helpers do cancelamento.
- T10: a interface não foi aberta nesta sessão (o app pede cofre e certificado); fica para o roteiro manual. O contador do diálogo também avisa quebra de linha e caractere fora do leiaute (como aspas curvas), que o Rust recusa de qualquer forma.
- T12: o `xmlsec1` não está instalado nesta máquina; `ca4_assinatura_confere_xmlsec1` só roda no job `xml` do CI, como na 0005. Os testes de XSD rodaram localmente com o `xmllint` (lotes e procs da CC-e, inclusive com acentos, `&` e `<`), junto com o lote da CC-e no `nfe-xml/tests/assinaturas.rs`.
