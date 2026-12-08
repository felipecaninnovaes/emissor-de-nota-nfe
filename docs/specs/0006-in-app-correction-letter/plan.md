# 0006 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Decisões do usuário (2026-12-08)
- **Esquema: tabela própria** (questão em aberto da spec). A migração `0009_cartas_correcao.sql` só cria `carta_correcao` e `carta_correcao_xml`, no molde do cancelamento ([ADR 0010](../../adr/0010-cancellation-table-and-derived-status.md), que já previa "tabela própria ou generalizar"). Nenhuma tabela existente muda, e o cancelamento só ganha a recusa do R7. Não há ADR nova: a decisão é a mesma da 0010 aplicada ao segundo evento.
- **XSD da CC-e:** o agente baixou o pacote oficial do Portal da NF-e, "Pacote de Liberação Evento CCe v1.01" (30/05/2014), `Evento_CCe_PL_v1.01.zip`, em `xsd/evento-cce-v1.00/`. O que o pacote fixa:
  - `descEvento`: "Carta de Correção" ou "Carta de Correcao" (usamos a sem acento);
  - `xCorrecao`: 15 a 1000 caracteres, padrão `[!-ÿ]{1}[ -ÿ]{0,}[!-ÿ]{1}` (sem quebra de linha nem espaço nas pontas);
  - `xCondUso`: duas variantes, com e sem acento (usamos a sem acento, coerente com o `descEvento`);
  - `nSeqEvento` de 1 a 20 e `verEvento` 1.00.
  Os schemas raiz são `envCCe_v1.00.xsd` e `procCCeNFe_v1.00.xsd`.
- **Prazo da CC-e na SP:** não muda o app (ele não bloqueia). Fica como observação no roteiro, a registrar quando o usuário executar.

## Abordagem

Segue o cancelamento da [spec 0005](../0005-in-app-cancellation/plan.md), em quatro camadas:
- desfecho puro em `crates/app/src/emissao/carta_correcao.rs`;
- serviço em `crates/app/src/servicos/carta_correcao.rs`;
- banco em `crates/nfe-db/src/cartas_correcao.rs`;
- comando fino e interface em JS puro.

O que é reaproveitado sem mudança:
- `lote_evento` (`nfe-xml/src/pedidos.rs`);
- `ler_evento` e `eventos_da_consulta` (`retornos.rs`);
- `montar_proc_evento` (`proc.rs`);
- `EmAndamento::marcar` (`app/src/estado.rs`);
- `tipo_da_falha` (`servicos/status.rs`);
- `ErroSefaz::incerto()`;
- `auditar_em` e as transações `BEGIN IMMEDIATE` (`nfe-db/src/lib.rs`);
- `SefazSimulada`, `ValidadorAceita` e `ValidadorRecusa` (`app/tests/comum/mod.rs`).

Os helpers `nota_do_emitente`, `certificado_valido` e `data_do_evento` de `servicos/cancelamento.rs` passam a `pub(super)`.

### 1. `nfe-core`: `Correcao`
`Correcao::new(texto)` fica ao lado de `Justificativa`:
- exige de 15 a 1000 caracteres;
- passa pelo `texto_tstring_valido`.

O app tira os espaços das pontas antes de chamar.

### 2. `nfe-xml`
- **`pedidos.rs`:** a parte comum do `infEvento` vira um gerador privado `gerar_evento(..., det)`. A saída do cancelamento fica idêntica, travada por um teste de caracterização escrito antes do refactor. Entram:
  - `TP_EVENTO_CARTA_CORRECAO`, `DESC_EVENTO_CARTA_CORRECAO` e `X_COND_USO`;
  - `PedidoCartaCorrecao { chave, cnpj, correcao, data, sequencia }`;
  - `gerar_evento_carta_correcao`.
- **`xsd.rs`:** `Esquema::EnvEventoCartaCorrecao` e `ProcEventoCartaCorrecao`.
- **`retornos::exemplos`:** `ret_evento_de(tp_evento, n_seq, …)` e `ret_cons_sit_com_eventos(chave, c_stat, procs)`. Os exemplos atuais continuam iguais.

### 3. Banco (`0009_cartas_correcao.sql`)
- **`carta_correcao`:** `id`, `nota_id`, `criado_em`, `n_seq_evento CHECK 1..20`, `correcao` (só no banco cifrado), `situacao`, `c_stat`, `x_motivo`, `protocolo`, `dh_reg_evento`, `falha`, `atualizado_em`.
- **Índices únicos parciais:**
  - `(nota_id, n_seq_evento) WHERE situacao <> 'rejeitado'`;
  - `(nota_id) WHERE situacao IN ('enviando','incerto')`.
- **`carta_correcao_xml`:** os mesmos 4 tipos do cancelamento.

Funções:
- `registrar_pedido_carta_correcao(nota_id, correcao, n_seq, evento)` recusa, na mesma transação, nota não `autorizada`, cancelamento registrado ou pendente, carta pendente, `n_seq` ≠ registradas + 1, e 20 registradas.
- `registrar_desfecho_carta_correcao`.
- Leitura: `cartas_correcao`, `carta_correcao_pendente`, `cartas_correcao_registradas` e `xml_da_carta_correcao`.
- `marcar_cartas_correcao_interrompidas`.

Mudanças fora do módulo novo:
- **R7:** `registrar_pedido_cancelamento` também recusa com carta pendente.
- **Selo da lista:** `SELECT_NOTA` ganha `tem_carta_correcao`, com `EXISTS … registrado`.

Ações de auditoria:
- `nfe_carta_correcao_enviada`, `nfe_carta_correcao_consultada` e `nfe_carta_correcao_interrompida`;
- o detalhe leva série, número, chave, `nSeqEvento` e o `cStat` ou a falha, nunca a correção.

### 4. Desfecho puro (`emissao/carta_correcao.rs`)

| Envio | Desfecho |
|---|---|
| `SemConexao` | `Rejeitado`, sem `cStat` |
| incerto ou ilegível | `Incerto` |
| lote ≠ 128 | `Rejeitado` |
| `retEvento` 135 ou 136 | `Registrado`, com o proc sobre os bytes enviados |
| 573 | `Incerto` |
| outro `cStat` | `Rejeitado` |

| Consulta | Desfecho |
|---|---|
| 100, 101 ou 151 com o evento casado (chave, 110110, mesmo `nSeqEvento`) e registrado | `Registrado`, com o proc sobre o `evento` devolvido |
| 100, 101 ou 151 sem ele | `Rejeitado` ("não registrado na SEFAZ") |
| outra coisa | `Incerto` |

### 5. Serviço (`servicos/carta_correcao.rs`)
- **`preparar`:** devolve:
  - série, número, chave e destinatário;
  - `sequencia`;
  - `correcao_anterior`, da última carta registrada;
  - `x_cond_uso`.
- **`enviar_em`:** os mesmos passos do `cancelar_em`, com `nSeqEvento` = registradas + 1 e validação em `EnvEventoCartaCorrecao`.
- **`consultar`:** uma única `ConsultaProtocolo` para a carta incerta.
- **Cancelamento:** `exigir_cancelavel` recusa com carta pendente (R7).
- **`DetalheNota`:** ganha `pode_corrigir`, `pode_consultar_carta_correcao` e `cartas_correcao`.
- **Abertura do cofre:** `cofre::iniciar` chama `marcar_cartas_correcao_interrompidas`.
- **Mensagens:** as de `EmAndamento` e do `bloquear` citam a CC-e.

### 6. Exportação
- Grava também `<chave>-110110-NN-procEventoNFe.xml` de cada carta registrada.
- A auditoria deixa de depender de `nomes.len()`.
- Uma carta pendente não impede exportar (R6).

### 7. XSD no app
`app/src/xsd.rs` embute também `xsd/evento-cce-v1.00/`.

### 8. Comandos e interface
- **Comandos:** `preparar_carta_correcao`, `enviar_carta_correcao` e `consultar_carta_correcao`.
- **Diálogo `dlg-carta-correcao`:** contador de 15 a 1000, aviso de substituição e botão desabilitado no primeiro clique.
- **Lista e detalhe:**
  - selo "CC-e" na lista;
  - histórico de eventos com cancelamentos e cartas, em ordem de data.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Generalizar `cancelamento` numa tabela `evento` | Exige migrar dados e reescrever o `nfe-db` do cancelamento recém-entregue; o usuário escolheu tabela própria. |
| `nSeqEvento` guardado como contador na nota | Seria uma segunda fonte da verdade; a contagem de registradas é suficiente e é conferida na transação. |
| `xCondUso` e `descEvento` com acento | Os dois são aceitos; sem acento evita diferença de normalização Unicode entre o app e a SEFAZ e segue o texto mais usado. |

## Contratos alterados
- **Banco:** migração 0009, aditiva; o `Nota` ganha `tem_carta_correcao`.
- **`nfe-core`:** `Correcao` e `ValorInvalido::CorrecaoTamanho`.
- **`nfe-xml`:** `gerar_evento_carta_correcao`, as constantes, os dois `Esquema` e os exemplos.
- **App:** três comandos IPC novos e `DetalheNota` ampliado.
- **Sem mudança:** a CLI, `nfe-cert`, `c14n.rs`, `assinatura.rs`, `escrita.rs`, `nfe-sefaz` e as migrações 0001 a 0008.

## Estratégia de teste
| R / CA | Tipo | Onde |
|---|---|---|
| CA2 (`Correcao`) | unitário | `nfe-core` `tipos::tests` |
| R3 (evento) e a invariante do cancelamento | unitário | `nfe-xml` `pedidos::tests` |
| R4–R8, R10, R11 (banco) | integração | `nfe-db/tests/cartas_correcao.rs` |
| R5, R6 (desfecho) | unitário | `emissao::carta_correcao::tests` |
| CA1–CA3, CA5–CA12, CA15 | integração com `SefazSimulada` | `app/tests/carta_correcao.rs` |
| CA13, CA14 | integração | `app/tests/exportar.rs` |
| CA16 | integração do fluxo completo | `app/tests/fluxo_carta_correcao.rs` |
| CA4, CA7 (XSD e `xmlsec1`) | `#[ignore]`, `just test-xml` | `app/tests/carta_correcao.rs` |
| CA17 | manual (usuário) | `docs/roteiro-app-homologacao-sp.md` |

## Riscos e mitigação
- **CNPJ alfanumérico.** O XSD de 2014 só aceita CNPJ numérico. O emitente é recusado no XSD, antes de gravar.
- **Caracteres de 0x7F a 0xA0.** São aceitos pelo XSD, mas o `texto_tstring_valido` os recusa: mais restritivo, nunca menos.

## Rollback
Não há Produção. Basta reverter os commits; a 0009 é nova.

## Decisões que viram ADR
Nenhuma: a tabela própria aplica a ADR 0010 ao segundo evento.
