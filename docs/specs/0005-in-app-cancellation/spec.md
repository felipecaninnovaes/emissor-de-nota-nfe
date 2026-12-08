# 0005 — Cancelamento de NF-e no app

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-05
- **ADRs relacionados:** [0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md), [0009](../../adr/0009-notes-in-db-and-app-idempotency.md), [0010](../../adr/0010-cancellation-table-and-derived-status.md)

## Contexto e problema
O app emite e exporta NF-e em homologação ([spec 0003](../0003-in-app-minimal-issuance/spec.md), [spec 0004](../0004-multiple-items-per-note/spec.md)), mas uma nota autorizada por engano não tem saída dentro dele: o único cancelamento existente é o da CLI `nfe-poc` (Fase 0), que trabalha com arquivos em `saida/` e não enxerga as notas guardadas no banco cifrado. Quem usa o app precisaria exportar o `procNFe` e montar um `nfe-poc.toml` só para cancelar.

Esta fatia leva o evento de cancelamento (110111, RF-POS-01 da [análise de requisitos](../../analise-de-requisitos.md)) para dentro do app, com a mesma regra de idempotência da emissão: na dúvida, consultar pela chave antes de qualquer reenvio.

## Objetivos
- Cancelar, de dentro do app, uma nota autorizada em homologação da SEFAZ-SP, com justificativa.
- Guardar no banco cifrado o evento assinado, os retornos e o `procEventoNFe`, sem perder nada em caso de falha.
- Exportar a nota cancelada com o `procEventoNFe` e um DANFE marcado "CANCELADA".

## Fora de escopo
- **Outros eventos:** carta de correção (110110), manifestação do destinatário, EPEC e cancelamento por substituição (110112).
- **Inutilização** e a **rejeitada abandonada** (questão em aberto da spec 0003): SP desativou a inutilização (998); a questão continua aberta para outra fatia.
- **Cancelamento de nota denegada, rejeitada ou incerta:** só a autorizada é cancelável.
- **Bloquear o cancelamento depois de 24 h:** o app só avisa; quem decide é a SEFAZ.
- **Cancelamento na CLI:** o `nfe-poc cancelar` não muda.
- **Envio do cancelamento ao destinatário** (e-mail) e ZIP mensal.
- Contingência, NFC-e, Produção e outras UFs.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Ação "Cancelar nota":** aparece só no detalhe da nota "autorizada" sem cancelamento registrado nem pendente de consulta. Abre um diálogo com série, número, chave, destinatário, valor total e data da autorização, um campo de justificativa com contador (15 a 255 caracteres, depois de tirar espaços das pontas) e o botão "Cancelar nota", que só habilita com justificativa válida. Fechar o diálogo não grava nem envia nada. | obrigatório |
| R2 | **Aviso de prazo:** se a autorização (`dhRecbto` do protocolo) tem mais de 24 h, o diálogo mostra o aviso de que o prazo normal venceu e a SEFAZ pode recusar ou registrar fora de prazo; o envio continua permitido. | obrigatório |
| R3 | **Montagem e envio:** o evento 110111 é montado pelo `nfe-xml` (`gerar_evento_cancelamento`) com a chave e o protocolo da nota, `nSeqEvento` 1, `tpAmb` 2 e o CNPJ do emitente; assinado com o certificado ativo e válido do emitente; o lote (`envEvento`) é validado no XSD antes do envio. Evento inválido no XSD, certificado ausente ou vencido e `xmllint` ausente recusam antes de gravar e de enviar. | obrigatório |
| R4 | **Gravar antes de enviar:** o evento assinado é gravado no banco, num registro de cancelamento da nota em "enviando", antes do envio a `NFeRecepcaoEvento4` da SEFAZ-SP de homologação. | obrigatório |
| R5 | **Desfecho:** **135, 136 ou 155**: nota "cancelada", com o `retEnvEvento` e o `procEventoNFe` (bytes do evento enviado + `retEvento` recortado, sem re-serializar) gravados. **Outro `cStat`** (no lote ou no `retEvento`): a nota continua "autorizada", o pedido fica rejeitado com `cStat` e `xMotivo` no histórico e o usuário pode pedir de novo, com outra justificativa e `nSeqEvento` 1. **Falha de conexão que garante que nada saiu**: igual à rejeição, sem `cStat`. **Falha depois de começar o envio ou retorno ilegível**: cancelamento "incerto". | obrigatório |
| R6 | **Cancelamento incerto:** a nota mostra que o cancelamento está pendente de confirmação e só oferece "Consultar na SEFAZ" (nada de novo pedido nem exportação). A consulta é pela chave (`NFeConsultaProtocolo4`): **101 ou 151** com o evento de cancelamento no retorno → nota "cancelada", com o `procEventoNFe` montado sobre os bytes do `evento` e do `retEvento` que a consulta devolveu (o documento que a SEFAZ registrou, que pode não ser o pedido do app; sem o `evento` no retorno, usa o guardado); **100** sem evento de cancelamento → o pedido vira rejeitado ("não registrado na SEFAZ") e a nota segue "autorizada"; qualquer outra coisa ou falha → continua incerto. O app nunca reenvia o evento sozinho. | obrigatório |
| R7 | **Notas novas não esperam:** cancelamento incerto não impede o emitente de emitir; só a nota em questão fica restrita. | obrigatório |
| R8 | **Nova situação "cancelada":** aparece na lista de notas (com filtro/selo próprio) e no detalhe, que passa a mostrar o histórico de eventos: cada pedido de cancelamento com data, justificativa, `cStat`, `xMotivo` e protocolo do evento quando houver. A nota cancelada não tem mais ações além de exportar. | obrigatório |
| R9 | **Exportar a cancelada:** grava `<chave>-procNFe.xml` (idêntico ao guardado), `<chave>-110111-01-procEventoNFe.xml` e `<chave>-danfe.pdf` com a marca "CANCELADA" em todas as folhas, além da "SEM VALOR FISCAL". Mesma regra da spec 0003: pasta pelo diálogo do sistema no lado Rust, tudo montado em memória, `create_new`, e se um arquivo já existe nada é gravado. A exportação da autorizada não muda. | obrigatório |
| R10 | **Concorrência:** o cancelamento e a sua consulta seguem a regra de um envio por emitente por vez (spec 0003, R13): uma segunda emissão, consulta ou cancelamento do mesmo emitente é recusada com mensagem, clique duplo envia uma vez só, "Bloquear" é recusado durante o envio, e cofre bloqueado responde "cofre bloqueado". Cancelamento que ficou em "enviando" (o app fechou no meio) vira incerto na próxima abertura do cofre. | obrigatório |
| R11 | **Auditoria e log:** registram cada pedido de cancelamento, cada consulta e cada exportação da cancelada com série, número, chave e `cStat` (ou tipo da falha). Nunca a justificativa completa, XML, senha ou `.pfx`. | obrigatório |
| R12 | **Documentação:** roteiro manual em homologação (emitir → cancelar → exportar), `docs/architecture.md` (evento no app, nova situação, exportação da cancelada) e `CHANGELOG.md` `[Unreleased]`. | obrigatório |

## Critérios de aceite
Os testes de serviço usam uma `Sefaz` falsa; só o CA16 fala com a SEFAZ de verdade.

- **CA1 (R1)** — Dado notas denegada, rejeitada, incerta e cancelada, quando o usuário abre o detalhe, então a ação "Cancelar nota" não está disponível; e o serviço recusa o cancelamento dessas notas se chamado mesmo assim.
- **CA2 (R1)** — Dado uma justificativa com 14 caracteres (ou 15 com espaços nas pontas que somam menos de 15 úteis) ou com 256, quando o usuário confirma, então é recusada antes de gravar e nada vai à SEFAZ; com 15 e com 255, é aceita.
- **CA3 (R2)** — Dado uma nota autorizada há 25 h, quando o diálogo abre, então o aviso de prazo aparece e o envio é permitido; autorizada há 1 h, sem aviso.
- **CA4 (R3)** — Dado um cancelamento confirmado, quando a SEFAZ falsa recebe o pedido, então o lote passa no XSD de `envEventoCancNFe` e a assinatura confere com `xmlsec1` (testes `just test-xml`).
- **CA5 (R3)** — Dado o certificado ativo vencido, ou o `xmllint` ausente, quando o usuário confirma, então é recusado com o motivo, nada é gravado e nada vai à SEFAZ.
- **CA6 (R4)** — Dado um cancelamento confirmado, quando a SEFAZ falsa recebe o pedido, então o evento assinado já está gravado no banco com o cancelamento em "enviando".
- **CA7 (R5, R8)** — Dado uma SEFAZ falsa que responde 135, quando o usuário cancela, então a nota fica "cancelada", o `procEventoNFe` guardado contém os bytes exatos do evento enviado e passa no XSD de `procEventoCancNFe`, e o detalhe mostra o protocolo do evento.
- **CA8 (R5)** — Dado uma SEFAZ falsa que responde 155, quando o usuário cancela, então a nota fica "cancelada".
- **CA9 (R5)** — Dado uma SEFAZ falsa que rejeita (ex.: 501, prazo), quando o usuário cancela, então a nota segue "autorizada", o histórico mostra o pedido com `cStat` e `xMotivo`, e um novo pedido com outra justificativa é aceito e usa `nSeqEvento` 1.
- **CA10 (R5, R6)** — Dado uma SEFAZ falsa que falha depois do envio, quando o usuário cancela, então o cancelamento fica incerto, nada é reenviado e a nota só oferece "Consultar na SEFAZ"; quando a consulta devolve 101 com o evento, então a nota fica "cancelada" com o `procEventoNFe` montado sobre o `evento` devolvido pela consulta, mesmo quando ele difere do guardado (cancelamento registrado por fora do app, com outra justificativa).
- **CA11 (R6)** — Dado um cancelamento incerto, quando a consulta devolve 100 sem evento de cancelamento, então o pedido vira rejeitado ("não registrado") e a nota segue "autorizada", cancelável de novo; quando a consulta falha, então continua incerto.
- **CA12 (R7)** — Dado um cancelamento incerto num emitente, quando o usuário emite uma nota nova nesse emitente, então a emissão é aceita.
- **CA13 (R9)** — Dado uma nota cancelada, quando o usuário exporta para uma pasta vazia, então ficam lá o `procNFe` idêntico ao guardado, o `procEventoNFe` idêntico ao guardado e o DANFE com "CANCELADA" em todas as folhas; exportando de novo para a mesma pasta, nada é sobrescrito e o app avisa.
- **CA14 (R10)** — Dado um cancelamento em andamento num emitente, quando chega uma emissão, consulta ou outro cancelamento do mesmo emitente, ou um "Bloquear", então são recusados. Dado um cancelamento gravado em "enviando" e o app reaberto, quando o cofre abre, então ele está incerto.
- **CA15 (R11)** — Dado o fluxo completo (cancelamento rejeitado, incerto, consultado e registrado; exportação), quando se lê a auditoria e o log, então não aparecem a justificativa, XML, senha nem `.pfx`.
- **CA16 (R3, R5, R12)** — Dado o roteiro manual, quando o usuário emite e cancela uma nota em homologação da SEFAZ-SP pelo app, então recebe `cStat` 135 e exporta XMLs e DANFE "CANCELADA". O usuário executa e registra no roteiro.

## Casos de borda e erros
- **Entrada:** justificativa com caracteres que exigem escape no XML (`&`, `<`) passa pelo `escrita.rs`; quebras de linha e caracteres fora do permitido pelo XSD (`TJust`) são recusados antes de gravar, como na CLI (`Justificativa`).
- **Protocolo ausente:** nota autorizada sem `nProt` legível no `procNFe` guardado → recusa com mensagem; não deveria acontecer.
- **Falha de dependência externa:** a mesma classificação da emissão (spec 0003): nada saiu → rejeitado, pode pedir de novo; depois de começar o envio, ou na dúvida → incerto.
- **573 (duplicidade de evento):** só acontece se um cancelamento anterior foi registrado sem o app saber. Trata como incerto e manda consultar, que resolve para "cancelada". O `procEventoNFe` guardado e exportado é o do evento que a SEFAZ registrou (devolvido pela consulta), não o pedido do app; a justificativa no histórico continua sendo a do pedido do app.
- **Repetição:** clique duplo envia uma vez (R10). Um novo pedido depois de rejeitado é um novo registro de cancelamento; o anterior fica no histórico.
- **Prazo:** a idade da autorização vem do `dhRecbto` do protocolo guardado, não do relógio da emissão.

## Invariantes (o que não pode mudar)
- A CLI `nfe-poc` mantém comandos, arquivos em `saida/` e códigos de saída.
- O XML do evento gerado pelo `nfe-xml` para um mesmo `PedidoCancelamento` não muda; o `procNFe` da nota nunca é alterado pelo cancelamento.
- A exportação e o DANFE da nota autorizada não mudam.
- `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam de comportamento ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).
- As migrações 0001 a 0007 não são editadas; esta spec só acrescenta migrações.
- Nada de endereço de Produção nem `tpAmb` 1.
- A auditoria e o log seguem sem segredo nem XML completo.

## Restrições
- **Idempotência:** nunca reenviar automaticamente ([ADR 0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md)); a consulta pela chave resolve a incerteza.
- **Durabilidade:** o evento assinado é gravado (`synchronous = FULL`) antes do envio; o desfecho, os retornos e a auditoria vão na mesma transação.
- **Privacidade:** os XMLs do evento ficam só no banco cifrado; nada em claro no disco além do que o usuário exporta.
- **Testes:** serviço testado sem janela com `Sefaz` falsa; XSD e assinatura com `xmllint`/`xmlsec1` (`just test-xml`); a marca do DANFE com teste no `nfe-pdf`.

## Questões em aberto
- [x] **Leitura do evento na consulta:** o `retConsSitNFe` com 101 traz o `procEventoNFe`; o `nfe-xml` ainda não lê esse grupo. Definir no `/plan` como casar o `retEvento` da consulta com o evento guardado (chave, `tpEvento`, `nSeqEvento`). → Resolvida no [plano](plan.md): função nova `eventos_da_consulta`, casando por chave, `tpEvento` 110111 e `nSeqEvento` 1.
- [x] **Esquema no banco:** tabela própria de eventos ou ampliar `nota_xml`/`tentativa`; o CHECK de `nota.situacao` precisa de "cancelada" (migração nova). Decidir no `/plan`; se o formato for difícil de reverter, `/adr`. → Resolvida no [plano](plan.md): tabela `cancelamento` própria, e a situação "cancelada" é derivada do cancelamento registrado, sem recriar `nota` (ADR 0010).

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-05 | Questões em aberto resolvidas no plano: `eventos_da_consulta` no `nfe-xml` e tabela `cancelamento` com a situação "cancelada" derivada (o CHECK de `nota.situacao` não muda) | Escolha do usuário no `/plan`: evita recriar a tabela `nota` com as chaves estrangeiras ligadas |
