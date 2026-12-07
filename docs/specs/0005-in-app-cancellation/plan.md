# 0005 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Decisões do usuário (2026-12-05)
- **Esquema: tabela própria e situação derivada** (questão em aberto da spec). A migração `0008_cancelamentos.sql` só cria tabelas; nenhuma tabela existente é recriada. `nota.situacao` continua `autorizada` no banco, e o `nfe-db` devolve `Situacao::Cancelada` quando a nota tem um cancelamento `registrado`. A verdade fica num lugar só, e a `exigir_sem_pendente` (`nfe-db/src/notas.rs:186`) não muda, o que cumpre o R7 sem código extra. → ADR 0010.
- **Leitura do evento na consulta** (questão em aberto da spec). Uma função nova, `nfe_xml::retornos::eventos_da_consulta(xml) -> Vec<RetEvento>`, recorta byte a byte cada `procEventoNFe/retEvento` do `retConsSitNFe`. O `RetEvento` ganha `ch_nfe`, `tp_evento` e `n_seq_evento` (`Option<String>`). O app casa o evento por chave, `tpEvento` 110111 e `nSeqEvento` 1, e monta o proc com `montar_proc_evento` (`proc.rs:55`) sobre os **bytes do `evento` que a consulta devolveu** (o `RetEvento` ganha `evento: Option<String>`, recortado do mesmo `procEventoNFe`); sem ele, sobre o evento guardado. Revisão: com o evento guardado, um cancelamento registrado por fora (573) gerava um proc que juntava o pedido do app com o protocolo de outro evento. A `ler_consulta_protocolo` e a CLI não mudam.

## Abordagem

Segue o padrão da emissão da [spec 0003](../0003-in-app-minimal-issuance/plan.md), em quatro camadas:
- desfecho puro em `crates/app/src/emissao/cancelamento.rs`;
- serviço em `crates/app/src/servicos/cancelamento.rs`;
- banco em `crates/nfe-db/src/cancelamentos.rs`, com um `impl Banco` próprio;
- comando fino e interface em JS puro.

O que é reaproveitado sem mudança:
- `gerar_evento_cancelamento` e `lote_evento` (`nfe-xml/src/pedidos.rs:104,141`);
- `ler_evento` e `RetEvento::registrado` (`retornos.rs:208,95`);
- `montar_proc_evento` (`proc.rs:55`);
- `Justificativa::new` (`nfe-core/src/tipos.rs:184`);
- `ler_proc_nfe` (`retornos.rs:240`), que dá o `nProt` e o `dhRecbto`;
- `EmAndamento::marcar` (`app/src/estado.rs:94`);
- `certificado()` e `motivos_de_bloqueio` (`servicos/notas.rs:177,34`);
- `tipo_da_falha` (`servicos/status.rs:50`);
- `ErroSefaz::incerto()` (`nfe-sefaz/src/lib.rs:112`).

### 1. Banco (`0008_cancelamentos.sql`)
- `cancelamento`:
  - `id`, `nota_id REFERENCES nota(id)`, `criado_em`;
  - `n_seq_evento` (sempre 1);
  - `justificativa`, que fica só no banco cifrado e nunca vai à auditoria nem ao log;
  - `situacao CHECK (situacao IN ('enviando','registrado','rejeitado','incerto'))`;
  - `c_stat`, `x_motivo`, `protocolo`, `dh_reg_evento`, `falha`, `atualizado_em`.
- Índice único parcial `ON cancelamento(nota_id) WHERE situacao <> 'rejeitado'`: no máximo um pedido vivo por nota, o que barra o clique duplo também no banco.
- `cancelamento_xml(cancelamento_id REFERENCES cancelamento(id), tipo CHECK (tipo IN ('evento','envio-ret','consulta-ret','procEventoNFe')), xml, gravado_em)`.

Funções, cada uma numa transação `BEGIN IMMEDIATE` (`lib.rs:100`) com `auditar_em` (`lib.rs:160`):
- `registrar_pedido_cancelamento(nota_id, justificativa, evento_xml)`: recusa se a nota não está `autorizada` ou se já tem pedido vivo; grava o pedido em `enviando` com o evento assinado (R4).
- `registrar_desfecho_cancelamento(id, retornos, DesfechoCancelamento, acao)`, com `DesfechoCancelamento` sendo um de:
  - `Registrado { n_prot, dh_reg_evento, proc_evento }`;
  - `Rejeitado { c_stat, x_motivo, falha }` (todos opcionais);
  - `Incerto { falha }`.
- `cancelamentos(nota_id)` (histórico), `cancelamento_pendente(nota_id)` e `xml_do_cancelamento(id, tipo)`.
- `marcar_cancelamentos_interrompidos()`: `enviando` vira `incerto`. É chamada em `servicos/cofre.rs::iniciar`, ao lado de `marcar_envios_interrompidos` (linha 90).

`SELECT_NOTA`/`nota_de` derivam `Cancelada` com `EXISTS (… situacao = 'registrado')`.

Ações de auditoria novas: `nfe_cancelamento_enviado`, `nfe_cancelamento_consultado`, `nfe_cancelamento_interrompido` e `nfe_cancelada_exportada`. O detalhe leva série, número, chave e o `cStat` ou a falha, nunca a justificativa nem XML.

### 2. Desfecho puro (`emissao/cancelamento.rs`)

No envio:

| Retorno | Desfecho |
|---|---|
| `SemConexao` (`!incerto()`) | `Rejeitado`, com a falha e sem `cStat` |
| `incerto()` ou retorno ilegível | `Incerto` |
| lote ≠ 128 | `Rejeitado`, com o `cStat`/`xMotivo` do lote |
| `retEvento` 135, 136 ou 155 | `Registrado`, com o proc montado sobre os bytes enviados |
| `retEvento` 573 | `Incerto` ("consulte na SEFAZ") |
| outro `cStat` no `retEvento` | `Rejeitado` |

Na consulta:

| Retorno | Desfecho |
|---|---|
| 101 ou 151 com evento casado e registrado | `Registrado` |
| 100 sem evento casado | `Rejeitado` ("não registrado na SEFAZ") |
| outra coisa ou falha | continua `Incerto` |

Também ficam aqui `justificativa(texto)`, que tira os espaços das pontas e chama `Justificativa::new`, e `prazo_vencido(dh_recbto, agora)`, que é verdadeiro com mais de 24 h.

### 3. Serviço (`servicos/cancelamento.rs`)
- `preparar(empresa_id, nota_id)`: dados do diálogo (série, número, chave, destinatário, total, `dhRecbto`) e `aviso_prazo` (R1, R2). Não grava nada.
- `cancelar_em(estado, empresa_id, nota_id, justificativa, agora, validador, cliente)`, em ordem:
  1. `EmAndamento::marcar`, antes do primeiro `await`;
  2. confere que a nota é do emitente, está `Autorizada` e não tem pedido vivo;
  3. valida a justificativa;
  4. confere o certificado ativo e dentro da validade;
  5. lê o `nProt` do `procNFe` guardado (sem ele, recusa);
  6. gera e assina o evento, monta o lote e valida no XSD `EnvEventoCancelamento`; se falhar, recusa antes de gravar;
  7. monta o cliente;
  8. `registrar_pedido_cancelamento`;
  9. envia em `Servico::RecepcaoEvento`;
  10. desfecho, gravação, auditoria e `tracing::info!`.

  O `dhEvento` é o `agora` em -03:00, e o `idLote` segue a emissão.
- `consultar(estado, empresa_id, nota_id, validador, cliente)`: exige cancelamento `incerto` e faz uma única `ConsultaProtocolo`. Nunca reenvia (R6).
- `DetalheNota` (`servicos/notas.rs:507`) ganha `pode_cancelar`, `pode_consultar_cancelamento` e `eventos` (histórico). A nota `Cancelada` só oferece exportar (R8).
- As mensagens de `EmAndamento` e do `bloquear` passam a citar o cancelamento (R10).

### 4. XSD embutido no app
`crates/app/src/xsd.rs` passa a embutir também `xsd/evento-cancelamento-v1.00/`, com uma segunda tabela `const` e extração para a subpasta. O teste de cobertura é estendido.

### 5. DANFE
`DadosDanfe` ganha `cancelada: bool`, e entra a função pública `gerar_danfe_cancelada(proc, fontes)`. Quando `cancelada` é verdadeiro, `cabecalho` desenha a marca "CANCELADA" em todas as folhas, numa posição diferente da "SEM VALOR FISCAL" (`Pintor::marca`, `danfe.rs:403`). A `gerar_danfe` não muda (invariante).

### 6. Exportação
`servicos/exportar.rs` aceita a `Cancelada` e grava três arquivos:
- `<chave>-procNFe.xml`;
- `<chave>-110111-01-procEventoNFe.xml`;
- `<chave>-danfe.pdf`, com a marca.

Usa a mesma pré-checagem, o `create_new` e o desfazer da exportação atual.

### 7. Comandos e interface
- Comandos `preparar_cancelamento`, `cancelar_nota` e `consultar_cancelamento`, no padrão de `consultar_nota` (`comandos.rs:304`), registrados em `main.rs`.
- `ui/index.html` ganha `<dialog id="dlg-cancelar">`: contador de 15 a 255 caracteres, aviso de prazo e botão desabilitado no primeiro clique.
- `ui/js/notas.js` ganha:
  - o rótulo e o selo "Cancelada" e o filtro;
  - o histórico de eventos;
  - o botão "Cancelar nota";
  - o "Consultar na SEFAZ" do cancelamento incerto.

### 8. Apoio aos testes
- A `SefazSimulada` (`app/tests/comum/mod.rs:49`) também extrai a chave de `<chNFe>`.
- `retornos::exemplos` ganha `ret_cons_sit_com_evento(chave, c_stat, proc_evento)`.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Recriar `nota` com "cancelada" no CHECK | Seria a primeira recriação do projeto. Com as chaves estrangeiras ligadas, o `DROP TABLE nota` falha, e contornar exige `legacy_alter_table`/`defer_foreign_keys` dentro da transação da migração. O usuário escolheu a situação derivada. |
| Guardar os XMLs do evento em `nota_xml` | O CHECK de `tipo` também exigiria recriar a tabela, e o evento não pertence a uma tentativa. |
| Mudar `ler_consulta_protocolo` | Afetaria a CLI; uma função nova é aditiva. |
| Reusar `nfe-poc::eventos::cancelar` | Trabalha sobre arquivos. Segue a decisão da 0003 de copiar a orquestração. |
| Parâmetro novo em `gerar_danfe` | Quebraria a assinatura usada pela CLI e pela exportação da autorizada. |

## Contratos alterados
- **Banco:** migração 0008, aditiva.
- **`nfe-xml`:** campos novos em `RetEvento`, a função `eventos_da_consulta` e o exemplo `ret_cons_sit_com_evento`.
- **`nfe-pdf`:** `DadosDanfe.cancelada` e `gerar_danfe_cancelada`.
- **App:** três comandos IPC novos e `DetalheNota` ampliado.
- **Sem mudança:** a CLI, `nfe-cert`, `c14n.rs`, `assinatura.rs`, `escrita.rs`, `nfe-sefaz` e as migrações 0001 a 0007.

## Estratégia de teste
| R / CA | Tipo | Onde |
|---|---|---|
| R6 (eventos na consulta) | unitário | `nfe-xml` `retornos::tests` |
| R9 (marca CANCELADA) | unitário | `nfe-pdf` `danfe::tests` |
| R4, R5, R7, R8, R10, R11 (banco) | integração | `nfe-db/tests/cancelamentos.rs` |
| R2, R5, R6 / CA2, CA3 (desfecho puro) | unitário | `emissor_nfe::emissao::cancelamento::tests` |
| R1–R5, R7, R10 / CA1, CA5, CA6, CA7, CA8, CA9, CA12, CA14 | integração com `SefazSimulada` | `app/tests/cancelamento.rs` |
| R6, R10 / CA10, CA11, CA14 (reabertura) | integração | `app/tests/cancelamento.rs` |
| R9 / CA13 | integração (pasta temporária) | `app/tests/exportar.rs` |
| R11 / CA15 | integração do fluxo completo | `app/tests/fluxo_cancelamento.rs` |
| R3 / CA4, CA7 (XSD e `xmlsec1`) | `#[ignore]`, `just test-xml` | `app/tests/cancelamento.rs` |
| XSD de evento embutido | unitário | `emissor_nfe::xsd::tests` |
| R12 / CA16 | manual (usuário) | `docs/roteiro-app-homologacao-sp.md` |

## Riscos e mitigação
- **CNPJ alfanumérico.** O XSD de cancelamento de 2018 só aceita CNPJ numérico (`xsd/README.md`). Um emitente com CNPJ alfanumérico é recusado no XSD antes de gravar, com mensagem clara.
- **Relógio local.** Se o relógio estiver errado em relação ao `dhRecbto`, a SEFAZ pode rejeitar pelo `dhEvento`. O pedido fica rejeitado e pode ser feito de novo.
- **Fontes no CI Linux.** Sem elas, o teste do DANFE é pulado, como já acontece.

## Rollback
Não há Produção. Basta reverter os commits; a 0008 é nova e o banco de teste pode ser recriado.

## Decisões que viram ADR
- → ADR 0010: cancelamento em tabela própria, com a situação "cancelada" derivada do evento registrado, e o cancelamento incerto resolvido pela consulta da chave, sem bloquear a emissão. Complementa a [ADR 0009](../../adr/0009-notes-in-db-and-app-idempotency.md).
