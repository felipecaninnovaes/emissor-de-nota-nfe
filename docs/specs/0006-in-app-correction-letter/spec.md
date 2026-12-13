# 0006 — Carta de correção (CC-e) no app

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-08
- **ADRs relacionados:** [0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md), [0009](../../adr/0009-notes-in-db-and-app-idempotency.md), [0010](../../adr/0010-cancellation-table-and-derived-status.md)

## Contexto e problema
O app emite, exporta e cancela NF-e em homologação ([specs 0003 a 0005](../README.md)). Um erro que não muda valores, impostos, quantidades, partes nem datas, como um endereço de entrega, um dado adicional ou um código, hoje só tem duas saídas: conviver com o erro ou cancelar a nota e emitir de novo, o que gasta um número e só vale dentro do prazo do cancelamento. A carta de correção eletrônica (CC-e, evento 110110, RF-POS-02 da [análise de requisitos](../../analise-de-requisitos.md)) é a saída prevista na legislação.

O cancelamento (spec 0005) já montou o caminho de um evento no app: gravar antes de enviar, desfecho, incerteza resolvida por consulta pela chave, `procEventoNFe` guardado e exportado. Esta fatia leva a CC-e por esse mesmo caminho, com o que ela tem de diferente: até 20 por nota, numeradas por `nSeqEvento`, e a mais recente substitui as anteriores.

## Objetivos
- Registrar, de dentro do app, uma carta de correção para uma nota autorizada em homologação da SEFAZ-SP.
- Guardar cada CC-e (evento assinado, retornos e `procEventoNFe`) no banco cifrado, sem perder nada em caso de falha.
- Exportar a nota junto com o `procEventoNFe` de cada CC-e registrada.

## Fora de escopo
- **PDF da CC-e** (o documento auxiliar impresso): fica para outra fatia; esta exporta só o XML.
- **Validação do conteúdo da correção:** o app mostra as condições de uso e valida tamanho e caracteres, mas não tenta detectar se o texto corrige valor, imposto, quantidade, remetente, destinatário ou data.
- **Marca da CC-e no DANFE:** o DANFE não muda.
- **Outros eventos:** manifestação do destinatário, EPEC, cancelamento por substituição (110112) e a rejeitada abandonada.
- **CC-e na CLI:** o `nfe-poc` não ganha comando novo.
- **Bloquear por prazo:** o app não bloqueia a CC-e pela idade da nota; quem decide é a SEFAZ.
- **Envio da CC-e ao destinatário** (e-mail) e ZIP mensal.
- Contingência, NFC-e, Produção e outras UFs.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Ação "Carta de correção":** aparece só no detalhe da nota "autorizada" (não cancelada) que não tem evento pendente de consulta, nem CC-e nem cancelamento, e que tem menos de 20 CC-e registradas. Abre um diálogo com série, número, chave, destinatário e a sequência da nova carta ("CC-e nº n de 20"), as condições de uso (`xCondUso`), um campo de correção com contador (15 a 1.000 caracteres, depois de tirar espaços das pontas) e o botão "Enviar carta de correção", que só habilita com texto válido. Fechar o diálogo não grava nem envia nada. | obrigatório |
| R2 | **Substituição:** se a nota já tem CC-e registrada, o campo vem preenchido com a correção da última registrada e o diálogo avisa que a nova carta substitui as anteriores e precisa conter todas as correções. A primeira CC-e começa em branco. | obrigatório |
| R3 | **Montagem e envio:** o evento 110110 é montado pelo `nfe-xml` com a chave, `nSeqEvento` = CC-e registradas + 1, `tpAmb` 2, o CNPJ do emitente, `descEvento` "Carta de Correcao", `xCorrecao` e o `xCondUso` fixo do leiaute; assinado com o certificado ativo e válido do emitente; o lote (`envEvento`) é validado no XSD oficial da CC-e antes do envio. Evento inválido no XSD, certificado ausente ou vencido, `xmllint` ausente ou 20 CC-e já registradas recusam antes de gravar e de enviar. | obrigatório |
| R4 | **Gravar antes de enviar:** o evento assinado é gravado no banco, num registro de CC-e da nota em "enviando", antes do envio a `NFeRecepcaoEvento4` da SEFAZ-SP de homologação. | obrigatório |
| R5 | **Desfecho:** **135 ou 136**: CC-e "registrada", com o `retEnvEvento` e o `procEventoNFe` (bytes do evento enviado + `retEvento` recortado, sem re-serializar) gravados. **Outro `cStat`** (no lote ou no `retEvento`): o pedido fica rejeitado com `cStat` e `xMotivo` no histórico e o usuário pode pedir de novo, com o mesmo `nSeqEvento` (o rejeitado não conta). **Falha de conexão que garante que nada saiu**: igual à rejeição, sem `cStat`. **Falha depois de começar o envio, retorno ilegível ou 573** (duplicidade de evento): CC-e "incerta". | obrigatório |
| R6 | **CC-e incerta:** a nota mostra que a carta está pendente de confirmação e só oferece "Consultar na SEFAZ" e exportar; nem nova CC-e nem cancelamento até a consulta resolver. A consulta é pela chave (`NFeConsultaProtocolo4`): o evento 110110 com o mesmo `nSeqEvento` no retorno → "registrada", com o `procEventoNFe` montado sobre os bytes do `evento` e do `retEvento` devolvidos pela consulta (o registrado na SEFAZ, que pode não ser o pedido do app); consulta respondida (100, 101 ou 151) sem esse evento → o pedido vira rejeitado ("não registrado na SEFAZ"); qualquer outra coisa ou falha → continua incerta. O app nunca reenvia o evento sozinho. | obrigatório |
| R7 | **Um evento pendente por nota:** um cancelamento incerto também impede nova CC-e na nota (R1), e uma CC-e incerta impede cancelar (R6). Notas novas do emitente não esperam: a emissão segue como hoje. | obrigatório |
| R8 | **Detalhe e lista:** o histórico de eventos do detalhe passa a mostrar também cada pedido de CC-e com sequência, data, correção, `cStat`, `xMotivo` e protocolo quando houver, junto dos pedidos de cancelamento, em ordem de data. A lista de notas mostra um selo "CC-e" na nota com ao menos uma carta registrada; a situação da nota não muda (segue "autorizada" ou "cancelada"). | obrigatório |
| R9 | **Exportar:** a exportação da nota autorizada ou cancelada passa a gravar também `<chave>-110110-NN-procEventoNFe.xml` de cada CC-e registrada, idêntico ao guardado (`NN` = `nSeqEvento` com 2 dígitos). Os demais arquivos e a regra da spec 0003 não mudam: pasta pelo diálogo do sistema no lado Rust, tudo montado em memória, `create_new`, e se um arquivo já existe nada é gravado. Nota sem CC-e exporta exatamente o que exporta hoje. | obrigatório |
| R10 | **Concorrência:** a CC-e e a sua consulta seguem a regra de um envio por emitente por vez (spec 0003, R13): uma segunda emissão, consulta, cancelamento ou CC-e do mesmo emitente é recusada com mensagem, clique duplo envia uma vez só, "Bloquear" é recusado durante o envio, e cofre bloqueado responde "cofre bloqueado". CC-e que ficou em "enviando" (o app fechou no meio) vira incerta na próxima abertura do cofre. | obrigatório |
| R11 | **Auditoria e log:** registram cada pedido de CC-e, cada consulta e cada exportação com série, número, chave, `nSeqEvento` e `cStat` (ou tipo da falha). Nunca o texto da correção, XML, senha ou `.pfx`. | obrigatório |
| R12 | **Documentação:** roteiro manual em homologação (emitir → CC-e 1 → CC-e 2 → exportar → cancelar), `docs/architecture.md` (CC-e no app, histórico de eventos, exportação) e `CHANGELOG.md` `[Unreleased]`. | obrigatório |

## Critérios de aceite
Os testes de serviço usam uma `Sefaz` falsa; só o CA17 fala com a SEFAZ de verdade.

- **CA1 (R1)** — Dado notas denegada, rejeitada, incerta e cancelada, uma autorizada com cancelamento incerto e uma autorizada com 20 CC-e registradas, quando o usuário abre o detalhe, então a ação "Carta de correção" não está disponível; e o serviço recusa a CC-e dessas notas se chamado mesmo assim, sem gravar nem enviar.
- **CA2 (R1)** — Dado uma correção com 14 caracteres úteis (com ou sem espaços nas pontas) ou com 1.001, ou com quebra de linha ou caractere fora do permitido pelo XSD, quando o usuário confirma, então é recusada antes de gravar e nada vai à SEFAZ; com 15 e com 1.000, e com `&` e `<`, é aceita e sai escapada.
- **CA3 (R2)** — Dado uma nota sem CC-e, quando o diálogo abre, então o campo está vazio e a sequência é 1; dado uma nota com CC-e 1 registrada e um pedido 2 rejeitado, quando o diálogo abre, então o campo traz a correção da CC-e 1, aparece o aviso de substituição e a sequência é 2.
- **CA4 (R3)** — Dado uma CC-e confirmada, quando a SEFAZ falsa recebe o pedido, então o lote passa no XSD oficial do `envEvento` da CC-e, traz o `xCondUso` exato do leiaute, e a assinatura confere com `xmlsec1` (testes `just test-xml`).
- **CA5 (R3)** — Dado o certificado ativo vencido, ou o `xmllint` ausente, quando o usuário confirma, então é recusado com o motivo, nada é gravado e nada vai à SEFAZ.
- **CA6 (R4)** — Dado uma CC-e confirmada, quando a SEFAZ falsa recebe o pedido, então o evento assinado já está gravado no banco com a CC-e em "enviando".
- **CA7 (R5, R8)** — Dado uma SEFAZ falsa que responde 135, quando o usuário envia a CC-e, então ela fica "registrada", o `procEventoNFe` guardado contém os bytes exatos do evento enviado e passa no XSD oficial do `procEventoNFe` da CC-e, o detalhe mostra o protocolo, a lista mostra o selo "CC-e" e a nota continua "autorizada".
- **CA8 (R3, R5)** — Dado uma nota com CC-e 1 registrada, quando o usuário envia outra e a SEFAZ falsa responde 135, então o evento sai com `nSeqEvento` 2 e as duas ficam no histórico.
- **CA9 (R5)** — Dado uma SEFAZ falsa que rejeita, quando o usuário envia a CC-e, então o histórico mostra o pedido com `cStat` e `xMotivo`, e um novo pedido é aceito com o mesmo `nSeqEvento`.
- **CA10 (R5, R6)** — Dado uma SEFAZ falsa que falha depois do envio (ou responde 573), quando o usuário envia a CC-e, então ela fica incerta, nada é reenviado e a nota oferece só "Consultar na SEFAZ" e exportar; quando a consulta devolve 100 com o evento 110110 de mesma sequência, então ela fica "registrada" com o `procEventoNFe` montado sobre o `evento` devolvido pela consulta, mesmo quando ele difere do guardado.
- **CA11 (R6)** — Dado uma CC-e incerta, quando a consulta devolve 100 sem o evento de mesma sequência, então o pedido vira rejeitado ("não registrado") e a nota volta a aceitar CC-e com a mesma sequência; quando a consulta falha, então continua incerta.
- **CA12 (R7)** — Dado uma CC-e incerta, quando o usuário pede o cancelamento da nota, então é recusado sem gravar nem enviar; dado um cancelamento incerto, quando pede uma CC-e, idem; e, nos dois casos, a emissão de uma nota nova no mesmo emitente é aceita.
- **CA13 (R9)** — Dado uma nota autorizada com CC-e 1 e 2 registradas e uma rejeitada, quando o usuário exporta para uma pasta vazia, então ficam lá o `procNFe`, o DANFE de hoje e os dois `procEventoNFe` da CC-e (`-110110-01-` e `-110110-02-`), idênticos aos guardados; exportando de novo, nada é sobrescrito e o app avisa.
- **CA14 (R9)** — Dado uma nota cancelada com uma CC-e registrada, quando o usuário exporta, então ficam lá os arquivos da cancelada (spec 0005) e o `procEventoNFe` da CC-e; dado uma nota sem CC-e, a exportação grava exatamente os arquivos de antes.
- **CA15 (R10)** — Dado uma CC-e em andamento num emitente, quando chega uma emissão, consulta, cancelamento ou outra CC-e do mesmo emitente, ou um "Bloquear", então são recusados. Dado uma CC-e gravada em "enviando" e o app reaberto, quando o cofre abre, então ela está incerta.
- **CA16 (R11)** — Dado o fluxo completo (CC-e rejeitada, incerta, consultada e registrada; segunda CC-e; exportação), quando se lê a auditoria e o log, então não aparecem o texto da correção, XML, senha nem `.pfx`.
- **CA17 (R3, R5, R12)** — Dado o roteiro manual, quando o usuário emite uma nota em homologação da SEFAZ-SP e registra duas CC-e pelo app, então recebe `cStat` 135 nas duas e exporta os XMLs; depois cancela a nota. O usuário executa e registra no roteiro.

## Casos de borda e erros
- **Entrada:** texto com `&`, `<` e acentos passa pelo `escrita.rs`; quebras de linha e caracteres fora do padrão do XSD (`xCorrecao`) são recusados antes de gravar. O pré-preenchimento (R2) vem do pedido registrado; se o usuário não mudar nada, o envio é permitido (a SEFAZ decide).
- **Sequência:** `nSeqEvento` sai da contagem de CC-e registradas, nunca de pedidos rejeitados. Uma CC-e registrada por fora do app gera 573 no próximo envio, que fica incerto e a consulta resolve para "registrada" com o evento da SEFAZ (a correção no histórico fica a do pedido do app; o `procEventoNFe` é o da SEFAZ).
- **Limite:** com 20 CC-e registradas a ação some e o serviço recusa; uma rejeição da SEFAZ por limite segue o caminho comum da rejeição.
- **Nota cancelada por fora do app:** a SEFAZ rejeita a CC-e; o pedido fica rejeitado. Reconciliar a situação da nota não é desta spec.
- **Falha de dependência externa:** a mesma classificação da emissão e do cancelamento: nada saiu → rejeitado; depois de começar o envio, ou na dúvida → incerto.
- **Repetição:** clique duplo envia uma vez (R10). Um novo pedido depois de rejeitado é um novo registro; o anterior fica no histórico.

## Invariantes (o que não pode mudar)
- A CLI `nfe-poc` mantém comandos, arquivos em `saida/` e códigos de saída.
- O XML do evento de cancelamento gerado pelo `nfe-xml` não muda; o `procNFe` da nota nunca é alterado por evento.
- O cancelamento (spec 0005) mantém o comportamento, salvo a nova recusa quando há CC-e incerta (R7).
- A exportação de nota sem CC-e e o DANFE não mudam.
- `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam de comportamento ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).
- As migrações 0001 a 0008 não são editadas; esta spec só acrescenta migrações.
- Nada de endereço de Produção nem `tpAmb` 1.
- A auditoria e o log seguem sem segredo, sem XML completo e sem texto livre do usuário.

## Restrições
- **Idempotência:** nunca reenviar automaticamente ([ADR 0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md)); a consulta pela chave resolve a incerteza.
- **Durabilidade:** o evento assinado é gravado (`synchronous = FULL`) antes do envio; o desfecho, os retornos e a auditoria vão na mesma transação.
- **Privacidade:** os XMLs e o texto da correção ficam só no banco cifrado; nada em claro no disco além do que o usuário exporta.
- **Leiaute:** os XSD oficiais da CC-e (pacote de liberação do evento 110110, versão 1.00) entram no repositório e no app, como os do cancelamento.
- **Testes:** serviço testado sem janela com `Sefaz` falsa; XSD e assinatura com `xmllint`/`xmlsec1` (`just test-xml`).

## Questões em aberto
- [x] **Esquema no banco:** tabela própria `carta_correcao`, no molde do cancelamento (decisão do usuário no [plano](plan.md); sem ADR nova).
- [x] **XSD da CC-e:** pacote oficial `Evento_CCe_PL_v1.01` em `xsd/evento-cce-v1.00/` (baixado pelo agente, a pedido do usuário). `xCorrecao` de 15 a 1000 no padrão `TString`; `descEvento` e `xCondUso` aceitos com e sem acento, e o app usa a variante sem acento.
- [x] **Prazo da CC-e na SP:** não muda o app; entra como observação no roteiro de homologação, a registrar na execução do CA17.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-08 | Questões em aberto fechadas (esquema, XSD e prazo); o XSD foi baixado pelo agente, não pelo usuário | Decisões do `/plan`; o usuário pediu que o agente buscasse o pacote |
| 2026-12-13 | Status → implementada | Entregue no PR #20, em 09/12/2026; o status tinha ficado como aprovada |
