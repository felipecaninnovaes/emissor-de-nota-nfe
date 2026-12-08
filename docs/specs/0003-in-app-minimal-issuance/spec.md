# 0003 — Emissão mínima no app: destinatários, produtos, numeração e autorização em homologação

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-03
- **ADRs relacionados:** [0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md), [0006](../../adr/0006-duplicidade-539-e-denegacao.md), [0007](../../adr/0007-copy-db-vault-and-app-from-nfse.md), [0008](../../adr/0008-embedded-icp-brasil-roots.md), [0009](../../adr/0009-notes-in-db-and-app-idempotency.md)

## Contexto e problema
A Fase 0 ([spec 0001](../0001-nfe-proof-of-concept/spec.md)) provou a emissão em homologação pela CLI `nfe-poc`, com os dados num arquivo de configuração. A [spec 0002](../0002-desktop-app-foundation/spec.md) entregou o app desktop com cofre, emitentes, certificados e status da SEFAZ, mas ainda sem emitir. Quem usa o app não consegue emitir nota nenhuma.

Esta fatia leva para dentro do app a mesma NF-e mínima da Fase 0 (Simples Nacional, CSOSN 102, 1 item, venda interna em SP, homologação), com os cadastros que ela exige. O objetivo é provar cedo o caminho inteiro, do cadastro à nota autorizada, antes de ampliar a tributação e os eventos ([análise de requisitos](../../analise-de-requisitos.md) §9, Fase 1).

## Objetivos
- Emitir, de dentro do app, uma NF-e autorizada em homologação da SEFAZ-SP com 1 item, a partir de destinatário e produto cadastrados.
- Guardar no banco cifrado todos os XMLs da nota, e só no banco, com a mesma idempotência da CLI: nunca reenviar sozinho e consultar pela chave na dúvida.
- Entregar ao usuário o `procNFe` e o DANFE da nota autorizada.

## Fora de escopo
- **Mais de 1 item por nota.** O gerador do `nfe-xml` continua com um item. Vários itens são a próxima fatia.
- **Eventos e pós-emissão:** cancelamento, carta de correção, inutilização e manifestação.
- **Tributação configurável:** perfis de tributação, natureza de operação cadastrada, CFOP escolhido, Regime Normal, ICMS-ST, DIFAL, FCP, IPI e cBenef. Os tributos ficam fixos: CSOSN 102 e IBS/CBS do ano-teste de 2026.
- **Operações e destinos:** só venda interna (`idDest` 1) para destinatário em SP. Fora disso: interestadual, exportação, devolução, remessa e complementar.
- **Contingência** (SVC, EPEC), **NFC-e**, **Produção** e **outras UFs**.
- **Distribuição da nota:** envio por e-mail, ZIP mensal e backup.
- **Transportadora** e grupo de transporte. Fica `modFrete` 9 (sem frete), como na Fase 0.
- **Várias séries por emitente.** Nesta fatia, cada emitente tem uma única série.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Responsável técnico:** tela de configuração única do app, guardada no banco, com CNPJ, contato, e-mail e telefone, além do CSRT opcional (`idCSRT` com 2 dígitos e código). Vale para todos os emitentes. Sem ela preenchida, a emissão fica indisponível e o app diz por quê. | obrigatório |
| R2 | **Série e numeração por emitente:** série de 0 a 889 (padrão 1) e "próximo número" de 1 a 999.999.999 (padrão 1). O próximo número só pode ser alterado para cima, e a série só muda enquanto o emitente não tem nota gravada. O número é reservado na mesma transação que grava a NF-e assinada, antes do envio, e nunca volta. | obrigatório |
| R3 | **Destinatários por emitente:** CNPJ (numérico ou alfanumérico) ou CPF, com dígitos verificadores conferidos; nome; `indIEDest` 1, 2 ou 9, com IE de SP obrigatória e validada quando for 1 e proibida quando for 9; e-mail opcional; endereço com CEP e código IBGE, só em SP. A consulta de CNPJ (BrasilAPI) e de CEP (ViaCEP) funciona como no emitente. O destinatário é editado, desativado e reativado, nunca apagado, e o mesmo documento não se repete no mesmo emitente. | obrigatório |
| R4 | **Produtos por emitente:** código (único no emitente), descrição, NCM com 8 dígitos, unidade e preço unitário (até 10 casas no XML; na tela, com 2 a 4 casas). O produto é editado, desativado e reativado, nunca apagado. | obrigatório |
| R5 | **Tela de emissão:** o usuário escolhe um emitente ativo com certificado ativo e válido, um destinatário ativo e um produto ativo; informa a quantidade (> 0, até 4 casas) e o preço unitário (sugerido pelo produto, editável, > 0). Natureza da operação vem com o padrão "Venda de mercadoria" e é editável (1 a 60 caracteres). Pagamento é escolhido numa lista: dinheiro 01, cartão de crédito 03, cartão de débito 04, boleto 15, PIX 17 ou sem pagamento 90. Consumidor final é sugerido como "sim" para CPF ou `indIEDest` 9, e editável. | obrigatório |
| R6 | **Revisão antes do envio:** antes de qualquer envio, o app mostra emitente, destinatário, item, valor total, série e número que serão usados, natureza, pagamento e os tributos fixos. Só envia depois que o usuário confirma, e cancelar a revisão não reserva número. | obrigatório |
| R7 | **Geração e envio:** a NF-e é montada pelo `nfe-xml` com CSOSN 102, IBS/CBS do ano-teste de 2026, `tpAmb` 2 e o responsável técnico de R1. É assinada com o certificado ativo e validada no XSD antes de ser gravada; uma NF-e inválida no XSD não reserva número nem vai à SEFAZ. A NF-e assinada é gravada no banco antes do envio síncrono à SEFAZ-SP de homologação. | obrigatório |
| R8 | **Resultado do envio:** **100**: nota "autorizada", com o `procNFe` montado a partir dos bytes enviados e gravado. **110, 301, 302 e 303**: nota "denegada", com o `procNFe` gravado, número consumido e sem DANFE. **103** (recibo): consulta o recibo como a CLI. **Outra rejeição**: nota "rejeitada", com `cStat` e `xMotivo` guardados. **Duplicidade 204 ou 539, retorno ilegível ou falha depois do envio**: nota em "situação incerta" ([ADR 0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md), [ADR 0006](../../adr/0006-duplicidade-539-e-denegacao.md)). | obrigatório |
| R9 | **Corrigir e reenviar a rejeitada:** a partir de uma nota "rejeitada", o usuário corrige destinatário, item e campos da nota e reenvia com a mesma série e o mesmo número, numa nova tentativa com nova chave. A tentativa rejeitada fica no histórico da nota. | obrigatório |
| R10 | **Consultar na SEFAZ:** a nota em "situação incerta" tem a ação "Consultar na SEFAZ", que consulta pela chave (na 539, a chave do `xMotivo`) e passa a nota para autorizada, denegada ou rejeitada conforme o retorno, ou a mantém incerta. O app nunca reenvia sozinho, e enquanto houver nota incerta no emitente, a emissão nova fica recusada com orientação. | obrigatório |
| R11 | **Lista e detalhe de notas por emitente:** a lista mostra série, número, data de emissão, destinatário, valor total e situação, da mais recente para a mais antiga. O detalhe mostra a chave, o protocolo (quando houver) e o histórico de tentativas com `cStat` e `xMotivo`. | obrigatório |
| R12 | **Exportar:** na nota autorizada, o usuário escolhe uma pasta pelo diálogo do sistema, no lado Rust, e o app grava `<chave>-procNFe.xml` e `<chave>-danfe.pdf`. Na denegada, só o XML. Não sobrescreve arquivo existente: avisa e não grava nada. O DANFE é gerado pelo `nfe-pdf` a partir do `procNFe` guardado. | obrigatório |
| R13 | **Concorrência:** uma emissão ou consulta por emitente por vez; uma segunda é recusada com mensagem. "Bloquear" é recusado enquanto uma emissão ou consulta está em andamento. Com o cofre bloqueado, todos os comandos novos respondem "cofre bloqueado". | obrigatório |
| R14 | **Auditoria:** registra criar, editar, desativar e reativar destinatário e produto; alterar série ou próximo número; alterar o responsável técnico; cada envio e cada consulta, com série, número, chave e `cStat` ou tipo da falha; e cada exportação. Nunca grava XML completo, senha, `.pfx` ou CSRT. | obrigatório |
| R15 | **Documentação:** roteiro manual de emissão no app em homologação, `docs/architecture.md` (notas no banco, fluxo de emissão no app) e `CHANGELOG.md` `[Unreleased]`. | obrigatório |

## Critérios de aceite
Cada critério vira pelo menos um teste. Os testes de emissão usam uma `Sefaz` falsa; só o CA20 fala com a SEFAZ de verdade.

- **CA1 (R1)** — Dado o responsável técnico não configurado, quando o usuário abre a emissão, então ela fica indisponível com a mensagem que manda configurar. Depois de salvar CNPJ, contato, e-mail e telefone válidos, a emissão fica disponível.
- **CA2 (R2)** — Dado um emitente com próximo número 10, quando o usuário tenta mudar para 9, então é recusado; quando muda para 15, então a próxima emissão usa 15.
- **CA3 (R2)** — Dado um emitente com uma nota gravada, quando o usuário tenta mudar a série, então é recusado.
- **CA4 (R3)** — Dado um destinatário com CPF de dígito errado, ou `indIEDest` 1 sem IE, ou IE informada com `indIEDest` 9, ou endereço fora de SP, quando o usuário salva, então é recusado com a mensagem do campo.
- **CA5 (R3)** — Dado um destinatário já cadastrado com um CNPJ no emitente, quando o usuário cadastra o mesmo CNPJ com máscara ou em minúsculas, então é recusado como duplicado.
- **CA6 (R3, R4)** — Dado um destinatário e um produto desativados, quando o usuário abre a emissão, então eles não aparecem para escolha; reativados, voltam a aparecer.
- **CA7 (R4)** — Dado um produto com NCM de 7 dígitos ou código já usado no emitente, quando o usuário salva, então é recusado.
- **CA8 (R5)** — Dado quantidade 0, preço 0 ou natureza vazia, quando o usuário vai para a revisão, então é recusado sem reservar número.
- **CA9 (R6)** — Dado uma emissão na revisão, quando o usuário cancela, então nenhuma nota é gravada e o próximo número não muda.
- **CA10 (R7)** — Dado uma emissão confirmada, quando a SEFAZ falsa recebe o envio, então a NF-e assinada já está gravada no banco com o número reservado, e o XML enviado passa no XSD (teste com `xmllint`).
- **CA11 (R7)** — Dado dados que tornam a NF-e inválida no XSD, quando o usuário confirma, então nada vai à SEFAZ e o próximo número não muda.
- **CA12 (R8)** — Dado uma SEFAZ falsa que responde 100, quando o usuário emite, então a nota fica "autorizada", o `procNFe` guardado contém os bytes exatos da NF-e enviada e o próximo número avança 1.
- **CA13 (R8)** — Dado uma SEFAZ falsa que responde 302, quando o usuário emite, então a nota fica "denegada", com `procNFe` guardado e número consumido, e a exportação não gera DANFE.
- **CA14 (R8)** — Dado uma SEFAZ falsa que responde 103 e, na consulta do recibo, 100, quando o usuário emite, então a nota fica "autorizada".
- **CA15 (R8, R9)** — Dado uma SEFAZ falsa que rejeita com 2xx, quando o usuário corrige o item e reenvia, então a nova tentativa usa a mesma série e o mesmo número com outra chave, e o histórico mostra as duas tentativas.
- **CA16 (R8, R10)** — Dado uma SEFAZ falsa que falha depois do envio (ou responde 204, ou 539 com `[chNFe:...]`), quando o usuário emite, então a nota fica "situação incerta" e nada é reenviado; quando o usuário pede "Consultar na SEFAZ" e a consulta (na 539, pela chave do `xMotivo`) devolve 100, então a nota fica "autorizada".
- **CA17 (R10)** — Dado um emitente com uma nota em "situação incerta", quando o usuário tenta uma nova emissão, então é recusada com orientação para consultar.
- **CA18 (R12)** — Dado uma nota autorizada, quando o usuário exporta para uma pasta vazia, então ficam lá `<chave>-procNFe.xml`, idêntico ao guardado, e `<chave>-danfe.pdf`. Quando exporta de novo para a mesma pasta, então nada é sobrescrito e o app avisa.
- **CA19 (R13)** — Dado uma emissão em andamento num emitente, quando chega uma segunda emissão ou consulta do mesmo emitente, ou um "Bloquear", então são recusados.
- **CA20 (R7, R8, R15)** — Dado o roteiro manual, quando o usuário emite em homologação da SEFAZ-SP pelo app, então recebe `cStat` 100 e exporta XML e DANFE. O usuário executa e registra no roteiro.
- **CA21 (R14)** — Dado o fluxo completo (cadastros, emissão autorizada, rejeitada e incerta, consulta e exportação), quando se lê a auditoria e o log, então nenhum XML completo, senha, `.pfx` ou CSRT aparece.

## Casos de borda e erros
- **Entrada:** quantidade e preço com mais casas que o permitido; NCM com pontos (aceitar só dígitos depois de tirar a máscara); nome do destinatário com caracteres que precisam de escape no XML (`&`, `<`), que passa pelo `escrita.rs`.
- **Certificado:** certificado ativo vencido, ou emitente sem certificado ativo: a emissão fica indisponível com o motivo, antes de reservar número.
- **Falha de dependência externa:** falha de conexão que garante que nada saiu (DNS, conexão ou TLS recusados antes de enviar o corpo) deixa a nota "rejeitada", reenviável com o mesmo número (R9). Qualquer falha depois de começar o envio deixa a nota em "situação incerta" (R10). Na dúvida sobre a classificação do erro, a nota fica incerta. `xmllint` ausente: erro com a orientação existente, sem reservar número. BrasilAPI e ViaCEP fora do ar: o cadastro continua manual.
- **Concorrência e repetição:** clique duplo em "Confirmar" envia uma vez só (R13). Fechar o app durante o envio: na próxima abertura, a nota gravada sem resultado aparece em "situação incerta".
- **Numeração:** a `UNIQUE (emitente, série, número)` vale para tentativas ativas. Uma 539 indica que o número já foi usado fora do app, e a nota fica incerta para a consulta resolver.

## Invariantes (o que não pode mudar)
- A CLI `nfe-poc` mantém comandos, arquivos em `saida/` e códigos de saída.
- O XML gerado pelo `nfe-xml` para um mesmo `DadosNfe` não muda, e o leiaute continua validando no XSD.
- `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam de comportamento ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).
- As migrações 0001 a 0003 do `nfe-db` não são editadas; esta spec só acrescenta migrações.
- Nada de endereço de Produção nem `tpAmb` 1.
- A auditoria e o log seguem sem segredo nem XML completo (spec 0002, R11 e R12).

## Restrições
- **Segurança e privacidade:** os XMLs da nota (com os dados do destinatário) ficam só no banco cifrado; nada em claro no disco, exceto o que o usuário exporta. O caminho de exportação vem do diálogo do sistema, no lado Rust, e nunca da interface. O CSRT fica no banco cifrado e nunca vai para log ou auditoria.
- **Idempotência:** nunca reenviar automaticamente ([ADR 0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md)).
- **Durabilidade:** a NF-e assinada e a reserva do número são gravadas na mesma transação, com `synchronous = FULL`, antes do envio.
- **XSD no app:** os XSD versionados vão embutidos no binário e são extraídos para uma pasta temporária na validação. O `xmllint` precisa estar no PATH, como na Fase 0; o instalador resolve isso na fatia de distribuição.
- **Testes:** emissão e reconciliação testadas no serviço, sem janela, com `Sefaz` falsa; validação XSD do XML gerado com `xmllint` (`just test-xml`).

## Questões em aberto
- [x] **XSD e `xmllint` no app:** XSD embutido no binário e `xmllint` no PATH (ver Restrições).
- [x] **Falha de conexão antes do envio:** a nota fica "rejeitada" e reenviável; na dúvida sobre a classificação do erro, fica incerta (ver Casos de borda).
- [ ] **Rejeitada abandonada:** se o usuário nunca reenviar uma rejeitada, o número fica sem uso e SP desativou a inutilização (998). Decidir na fatia de cancelamento e inutilização.
- [x] **Onde fica a orquestração da emissão:** copiada para o app, em `crates/app/src/emissao/`; a CLI não muda ([plan.md](plan.md)).

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-04 | R10: na 539, se a chave do `xMotivo` não é de nenhuma tentativa da própria nota (número usado fora do app), a consulta deixa a nota "rejeitada" sem reenvio, com o número consumido; a próxima emissão usa o número seguinte. Se a chave é de uma tentativa da nota, ela fica autorizada ou denegada com o XML dessa tentativa. ADR 0009 acrescentada. | Decisão do `/plan`: manter "incerta" travaria o emitente (R10); segue a ADR 0006 ([ADR 0009](../../adr/0009-notes-in-db-and-app-idempotency.md)). |
| 2026-12-04 | Questão em aberto "onde fica a orquestração" resolvida: copiada para o app (`crates/app/src/emissao/`); a CLI não muda. | Decisão do `/plan` ([plan.md](plan.md)). |
| 2026-12-04 | Exceção ao invariante "o XML do `nfe-xml` para um mesmo `DadosNfe` não muda": com `tPag` 90 (sem pagamento), `vPag` passa a 0,00 e `indPag` sai. O XML da Fase 0 (`tPag` 01) continua igual byte a byte. | R5 oferece "sem pagamento", e o gerador gravava o valor da nota em `vPag`, o que a SEFAZ recusa; correção com teste e XSD (notas de desvio de [tasks.md](tasks.md)). |
| 2026-12-04 | Outra exceção ao mesmo invariante: com `tPag` 03, 04 ou 17 (cartões e PIX), o `detPag` ganha `<card><tpIntegra>2</tpIntegra></card>`. O XML da Fase 0 (`tPag` 01) não muda. | A homologação SP rejeitou a NF-e com PIX (cStat 391, "não informados os dados do cartão"); sem integração com a automação, `tpIntegra` 2 basta. |
