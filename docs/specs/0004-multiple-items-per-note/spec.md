# 0004 — Vários itens por nota

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-05
- **ADRs relacionados:** [0004](../../adr/0004-repositorio-separado-com-crates-copiados.md), [0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md), [0009](../../adr/0009-notes-in-db-and-app-idempotency.md)

## Contexto e problema
A [spec 0003](../0003-in-app-minimal-issuance/spec.md) levou a emissão para o app, mas com um único item por nota. Esse limite está no `DadosNfe` do `nfe-xml` (`item: Item`), no formulário da emissão guardado na nota (`produto_id`, `quantidade`, `preco_unitario`) e no DANFE do `nfe-pdf`, que desenha uma só linha de item numa só folha. Uma venda com dois produtos hoje vira duas notas, o que não serve a uma pequena empresa. A própria spec 0003 aponta os vários itens como a fatia seguinte.

## Objetivos
- Emitir, no app, NF-e autorizada em homologação SP com de 1 a 990 itens, cada um de um produto cadastrado.
- Calcular IBS/CBS por item e fechar os totais como soma dos itens, do jeito que a SEFAZ confere.
- Gerar o DANFE de qualquer quantidade de itens, com folhas de continuação.
- Manter a CLI `nfe-poc` e o XML de 1 item exatamente como estão.

## Fora de escopo
- **Campos extras na linha de item:** desconto (`vDesc`), frete, seguro e outras despesas por item ou na nota, informação adicional do produto (`infAdProd`), pedido de compra (`xPed`/`nItemPed`) e item de texto livre fora do cadastro.
- **O mesmo produto em duas linhas** da mesma nota: é recusado.
- **Reordenar linhas:** a ordem é a de inclusão.
- **Vários itens na CLI:** o `nfe-poc.toml` segue com um item.
- **Tributação por item:** CFOP, CSOSN, CST e `cClassTrib` continuam fixos e iguais para todos os itens (o mesmo da spec 0003).
- Tudo o que a spec 0003 já deixa fora (eventos, contingência, Produção, outras UFs, transporte, distribuição etc.).

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Gerador com lista de itens:** o `DadosNfe` passa a ter uma lista de itens (1 a 990). O `nfe-xml` gera um `det` por item, com `nItem` de 1 a n na ordem da lista, e recusa lista vazia ou com mais de 990 itens. Para um `DadosNfe` de 1 item, o XML é idêntico byte a byte ao de antes. | obrigatório |
| R2 | **Cálculo por item:** cada `det` traz `vProd` (quantidade × preço, meio para cima ao centavo) e o próprio `vBC`, `vIBSUF`, `vIBSMun`, `vIBS` e `vCBS`, arredondados no item. Os grupos `ICMSTot` e `IBSCBSTot` são a soma exata dos valores dos itens, e o `vNF` é a soma dos `vProd`. No `detPag`, `vPag` é o `vNF` (ou 0,00 com `tPag` 90, como hoje). Somas acima do teto do leiaute (`TDec_1302`) são recusadas. | obrigatório |
| R3 | **Tela de emissão com linhas:** o usuário adiciona, edita e remove linhas. Cada linha tem produto ativo do emitente, quantidade (> 0, até 4 casas) e preço unitário (sugerido pelo produto, editável, > 0). A tela mostra o valor de cada linha e o total da nota. Sem linha, não se vai para a revisão. O mesmo produto em duas linhas é recusado com a mensagem da linha. A 991ª linha não pode ser adicionada. | obrigatório |
| R4 | **Revisão:** a revisão (spec 0003, R6) mostra todas as linhas (código, descrição, NCM, unidade, quantidade, preço unitário e valor), o total da nota e os tributos fixos com os valores totais de IBS e CBS (soma dos itens). Cancelar continua sem reservar número. | obrigatório |
| R5 | **Reenvio da rejeitada:** ao corrigir uma nota rejeitada (spec 0003, R9), o usuário pode adicionar, editar e remover linhas. Descrição, NCM e unidade vêm do cadastro atual do produto, e o preço fica o digitado na nota. Linha com produto desativado ou de outro emitente é marcada, e o envio é recusado até o usuário removê-la ou trocar o produto. | obrigatório |
| R6 | **Formulários já gravados:** uma migração nova do `nfe-db` reescreve o formulário JSON das notas existentes (1 item) para o formato de lista, com o mesmo produto, quantidade e preço. Depois dela, uma rejeitada antiga é corrigida e reenviada como qualquer outra. | obrigatório |
| R7 | **Lista de notas:** a lista e o detalhe (spec 0003, R11) seguem iguais, com o valor total da nota inteira. O detalhe mostra também a quantidade de itens. | obrigatório |
| R8 | **DANFE com folhas de continuação:** o `nfe-pdf` lê todos os `det` do `procNFe`. A primeira folha tem todos os quadros e os itens que couberem; as seguintes repetem o cabeçalho (emitente, número, série, chave com código de barras) e continuam os itens. Toda folha mostra "Folha X/Y". Descrição longa quebra em mais de uma linha, sem cortar texto. Para 1 item, o DANFE continua com uma folha. | obrigatório |
| R9 | **Documentação:** `CHANGELOG.md` `[Unreleased]`, `docs/architecture.md` (se mudar o fluxo de dados) e um passo de várias linhas no roteiro manual de homologação. | obrigatório |

## Critérios de aceite
Cada critério vira pelo menos um teste. Os testes de emissão usam a `Sefaz` falsa; só o CA14 fala com a SEFAZ de verdade.

- **CA1 (R1)** — Dado o `dados_de_exemplo()` (1 item), quando o `nfe-xml` gera a NF-e, então o XML é idêntico ao de antes desta spec (teste de referência byte a byte), e a CLI `nfe-poc` passa nos testes atuais sem mudança.
- **CA2 (R1)** — Dado um `DadosNfe` com 0 itens ou com 991 itens, quando o `nfe-xml` gera, então recusa com erro próprio.
- **CA3 (R1, R2)** — Dado um `DadosNfe` com 3 itens, quando o `nfe-xml` gera, então há três `det` com `nItem` 1, 2 e 3 na ordem da lista, e o XML passa no XSD (`xmllint`, `just test-xml`).
- **CA4 (R1)** — Dado um `DadosNfe` com 990 itens, quando o `nfe-xml` gera, então o XML passa no XSD.
- **CA5 (R2)** — Dado itens cujo IBS/CBS arredondado por item difere do IBS/CBS calculado sobre o total (ex.: três itens de R$ 0,33), quando o `nfe-xml` gera, então `vIBS`, `vCBS`, `vIBSUF` e `vIBSMun` do `IBSCBSTot` são a soma dos valores dos `det`, e o `vNF` é a soma dos `vProd`.
- **CA6 (R2)** — Dado itens cuja soma de `vProd` passa do teto do leiaute, quando o `nfe-xml` gera, então recusa com `ValorGrandeDemais`.
- **CA7 (R3)** — Dado uma emissão sem linha, ou com uma linha de quantidade 0, ou com o mesmo produto em duas linhas, quando o usuário vai para a revisão, então é recusado com a mensagem da linha e nenhum número é reservado.
- **CA8 (R3, R4)** — Dado uma emissão com 3 linhas, quando o usuário vai para a revisão, então ela traz as 3 linhas na ordem, o valor de cada uma, o total da nota e o IBS e a CBS totais iguais aos do XML gerado.
- **CA9 (R3)** — Dado uma SEFAZ falsa que responde 100, quando o usuário emite uma nota de 3 itens, então a nota fica "autorizada" com o valor total da soma, e o `procNFe` guardado tem os 3 `det`.
- **CA10 (R5)** — Dado uma nota de 2 itens rejeitada, quando o usuário remove um item, adiciona outro e reenvia, então a nova tentativa usa a mesma série e o mesmo número, com os itens novos, e o histórico mostra as duas tentativas.
- **CA11 (R5)** — Dado uma nota rejeitada cujo produto de uma linha foi desativado, quando o usuário reenvia sem mexer na linha, então é recusado com a mensagem dessa linha; quando ele a remove, então o reenvio segue.
- **CA12 (R6)** — Dado um banco com uma nota rejeitada gravada no formato de 1 item (migrações 0001 a 0006), quando a migração nova roda, então o formulário vira uma lista de 1 linha com o mesmo produto, quantidade e preço, e a nota pode ser corrigida e reenviada.
- **CA13 (R8)** — Dado um `procNFe` com 1 item, quando o `nfe-pdf` gera o DANFE, então ele tem 1 folha marcada "Folha 1/1". Dado um `procNFe` com itens suficientes para 3 folhas e uma descrição de 120 caracteres, então o DANFE tem 3 folhas, cada uma com o cabeçalho e "Folha X/3", todos os itens aparecem uma vez na ordem, e a descrição longa aparece inteira.
- **CA14 (R3, R9)** — Dado o roteiro manual, quando o usuário emite em homologação da SEFAZ-SP uma nota com pelo menos 3 itens, então recebe `cStat` 100 e exporta XML e DANFE. O usuário executa e registra no roteiro.

## Casos de borda e erros
- **Entrada:** quantidade ou preço com mais de 4 casas na linha; linha cujo valor arredonda para R$ 0,00 (ex.: 0,0001 × 0,0001), recusada com a mensagem da linha; nome ou descrição com `&` e `<`, que passa pelo `escrita.rs`.
- **Limites:** 990 linhas aceitas e a 991ª recusada na tela e no gerador; soma dos valores no teto do leiaute.
- **Cadastro mudou entre a tela e a confirmação:** produto desativado depois de entrar na linha → recusado na montagem, antes de reservar número (como hoje).
- **Migração:** formulário com JSON fora do formato esperado → a migração falha e o cofre não abre com versão parcial (transação única), em vez de deixar nota irreenviável sem aviso.
- **DANFE:** descrição no limite do leiaute (120 caracteres) e item que fica exatamente no fim de uma folha.
- **Concorrência e idempotência:** as mesmas regras da spec 0003 (R10, R13); vários itens não mudam o envio.

## Invariantes (o que não pode mudar)
- O XML gerado pelo `nfe-xml` para um `DadosNfe` de 1 item é idêntico ao de antes desta spec.
- A CLI `nfe-poc` mantém comandos, configuração, arquivos em `saida/` e códigos de saída.
- `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam de comportamento ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).
- As migrações 0001 a 0006 do `nfe-db` não são editadas; esta spec só acrescenta migração.
- A idempotência, a numeração e as situações da nota seguem a spec 0003 e as ADRs [0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md) e [0009](../../adr/0009-notes-in-db-and-app-idempotency.md).
- Nada de endereço de Produção nem `tpAmb` 1; auditoria e log sem XML completo nem segredo.

## Restrições
- **Fiscal:** mudança no leiaute com teste de XSD (`xmllint`), incluindo nota com vários itens e com 990.
- **Desempenho:** gerar, assinar e validar no XSD uma nota de 990 itens, e gerar o DANFE dela, sem travar a interface (o trabalho roda fora da thread da janela, como hoje).
- **Dados:** a migração do formulário roda numa transação só, junto com as demais na abertura do cofre.
- **Dependências:** sem dependência nova; a paginação do DANFE usa o que o `nfe-pdf` já tem.

## Questões em aberto
- [ ] Nenhuma até aqui.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
