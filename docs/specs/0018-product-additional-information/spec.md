# 0018 — Informação adicional do produto (`infAdProd`)

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-17
- **ADRs relacionados:** [0009](../../adr/0009-notes-in-db-and-app-idempotency.md) (formulário guardado na nota), [0013](../../adr/0013-taxation-on-the-product.md) (dados fiscais no produto)

## Contexto e problema
A Auto Elétrica emite hoje pelo Bling e escreve, abaixo de cada item, a placa do veículo atendido (`<infAdProd>VEICULO PLACA CNR 2E38</infAdProd>`; referência em `docs/referencias/BLING/`). No DANFE do Bling o texto sai abaixo da descrição, em cinza. O nosso app não tem onde escrever esse texto: o `det` sai sem `infAdProd`, e a [spec 0014](../0014-complementary-information/spec.md) deixou o campo fora de escopo. O DANFE já lê e imprime o `infAdProd` do `procNFe` (spec 0007, R6), mas com a mesma cor da descrição.

No Bling o texto tem dois níveis: um padrão no cadastro do produto (coluna "Informações Adicionais" da exportação) e o texto de cada item da nota, que pode mudar (a placa muda a cada venda; na nota de referência o item 3 saiu sem texto). A importação dos produtos do Bling, próxima spec, depende do campo no cadastro.

## Objetivos
- O produto tem um texto padrão de informação adicional, opcional.
- Cada linha da emissão tem o seu texto, que começa com o do produto e pode ser editado ou apagado; um atalho copia o texto de uma linha para as outras.
- O texto da linha vai no `infAdProd` do item e aparece no DANFE abaixo da descrição, em cinza.
- Texto que a SEFAZ recusaria é barrado antes de reservar o número.

## Fora de escopo
- **Importação do CSV do Bling** (próxima spec).
- **CEST e `indEscala`** no produto e no XML.
- **O mesmo produto em duas linhas** da nota (a nota do Bling tem; o app continua recusando, spec 0004).
- **`obsItem`**, `vItem` e os outros grupos opcionais do `det`.
- **Variáveis no texto** e conversão automática de caracteres fora do `TString` (recusados, como na 0014).
- **CLI `nfe-poc`:** continua sem `infAdProd`.
- **Notas e formulários já gravados:** não mudam; o formulário antigo é lido sem texto nas linhas.
- **Mudar o DANFE de notas de outros emissores:** ele já imprime o `infAdProd` que vier no `procNFe`; só a cor muda (R8).

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Cadastro do produto:** o produto tem "Informações adicionais", texto opcional (coluna nova `produto.informacoes_adicionais`, vazia nos produtos gravados). Ao salvar, o texto é normalizado (R4) e validado (R5); vazio depois da normalização é gravado como sem texto. O erro vem com o prefixo do campo (`informacoesAdicionais: motivo`). | obrigatório |
| R2 | **Linha da emissão:** cada linha tem o campo "Informações adicionais" (`LinhaEmissao.informacoes_adicionais`), guardado no formulário da nota. Ao escolher ou trocar o produto da linha, a tela preenche o campo com o texto padrão do produto, que a pessoa pode editar ou apagar. Mudar o cadastro depois não muda formulários nem notas já guardados. O formulário guardado antes desta spec, sem o campo, é lido com as linhas sem texto. | obrigatório |
| R3 | **Aplicar a todos:** cada linha tem um botão que copia o texto dela para todas as outras linhas, substituindo o que havia (texto vazio também é copiado). É só da tela: não muda o cadastro. | obrigatório |
| R4 | **Normalização:** antes de validar e de montar, o Rust troca cada quebra de linha (`\r\n`, `\n`, `\r`) e cada tabulação por espaço, junta os espaços seguidos num só e tira os das pontas, como na spec 0014 (R2). Texto vazio depois disso conta como sem texto. | obrigatório |
| R5 | **Validação antes de reservar número:** revisar, confirmar e reenviar recusam a linha cujo texto normalizado tenha mais de 500 caracteres (a mensagem diz o tamanho) ou caractere fora do `TString` (a mensagem nomeia o primeiro), com o prefixo da linha (`linha N: informações adicionais ...`), como os outros erros de linha. Nada é reservado nem gravado. | obrigatório |
| R6 | **XML:** o item com texto tem `infAdProd` com o texto normalizado, depois de `imposto` e antes do fim do `det`, escrito pelo gerador de `escrita.rs` (com o escape de `&`, `<` e `>`). O item sem texto não tem a tag. Vale nas quatro variantes de tributação do IBS/CBS (ano-teste 2026, Simples 2027, Regular 2027 e dispensa do Simples). | obrigatório |
| R7 | **Revisão:** "Revisar" devolve e mostra, em cada item, o texto como vai no XML (`ItemRevisao.informacoes_adicionais`, ausente sem texto). | obrigatório |
| R8 | **DANFE:** o `infAdProd` sai abaixo da descrição do item (como hoje), na mesma fonte e tamanho da descrição, em cinza. O resto da célula (código, descrição, NCM, `cClassTrib`) continua em preto. Vale para todo `procNFe`, inclusive o da nota cancelada. | obrigatório |
| R9 | **Reenvio, cópia e nova emissão:** "Corrigir e reenviar" e "Copiar" abrem o formulário com o texto guardado em cada linha, editável. "Limpar" e "Emitir outra para este destinatário" deixam as linhas vazias, como hoje. | obrigatório |
| R10 | **Privacidade:** o texto (pode ter placa, pedido ou dados do cliente) fica só no banco cifrado (cadastro, formulário e XML). A auditoria e o log nunca o levam. | obrigatório |
| R11 | **Documentação:** passo no [roteiro do app](../../roteiro-app-homologacao-sp.md) (cadastrar produto com texto, emitir com texto editado, aplicar a todos e uma linha sem texto, conferir XML e DANFE), `docs/architecture.md` (coluna, campo da linha e `infAdProd`) e `CHANGELOG.md` `[Unreleased]`. | obrigatório |

## Critérios de aceite
Cada critério vira pelo menos um teste.

- **CA1 (R6)** — Dado uma nota de dois itens, o 1º com o texto "VEICULO PLACA CNR 2E38" e o 2º sem texto, quando o XML é gerado, então o 1º `det` tem `<infAdProd>VEICULO PLACA CNR 2E38</infAdProd>` logo depois de `</imposto>`, o 2º não tem a tag, e o XML assinado valida no XSD (`just test-xml`); o mesmo nas quatro variantes de tributação do IBS/CBS.
- **CA2 (R6)** — Dado um formulário sem texto em nenhuma linha, quando o XML é gerado, então ele é byte a byte igual ao gerado antes desta spec (os testes de XML existentes, como `xml_da_fase_0_nao_muda`, passam sem mudar as fixtures).
- **CA3 (R6)** — Dado o texto `"A & B <C>"`, quando o XML é gerado, então o `infAdProd` tem `A &amp; B &lt;C&gt;`, e o XML assinado valida no XSD com a assinatura conferida pelo `xmlsec1`.
- **CA4 (R4)** — Dado o texto `"  Placa\r\nABC\t1234  "` numa linha, quando a nota é montada, então o texto usado é `"Placa ABC 1234"`; dado `" \n \t "`, então a linha sai sem texto.
- **CA5 (R5)** — Dado um texto normalizado de 501 caracteres na linha 2, quando se revisa ou se confirma, então a emissão é recusada com `linha 2:` e o tamanho, e a numeração não muda; dado um texto de 500 caracteres com acentos, então a nota é montada e o XML valida no XSD.
- **CA6 (R5)** — Dado um texto com `“` (aspas curvas) ou `€` numa linha, quando se revisa, então a emissão é recusada com o número da linha e o caractere, e nada é reservado.
- **CA7 (R1)** — Dado um produto salvo com `"  Lote\n42 "`, quando é lido, então o texto é `"Lote 42"`; dado um texto só com espaços, então o produto fica sem texto; dado um texto de 501 caracteres ou com `€`, então o cadastro é recusado com `informacoesAdicionais:` e nada é gravado; um produto gravado antes da migração é lido sem texto.
- **CA8 (R2, R9)** — Dado um formulário guardado em JSON com linhas sem o campo, quando é lido, então as linhas ficam sem texto; dada uma nota rejeitada emitida com texto numa linha, quando é reenviada, então a nova tentativa sai com o texto do formulário, mesmo que o cadastro do produto tenha mudado.
- **CA9 (R7)** — Dado um item com texto e outro sem, quando se revisa, então o 1º `ItemRevisao` traz o texto igual ao `infAdProd` do XML montado e o 2º vem sem ele.
- **CA10 (R8)** — Dado um `procNFe` com `infAdProd` num item, quando o DANFE é gerado, então o texto aparece abaixo da descrição na mesma fonte e tamanho, desenhado em cinza, e código e descrição continuam em preto; um item sem a tag não ganha linha a mais.
- **CA11 (R10)** — Dada uma emissão com texto nos itens, quando ela termina (autorizada ou rejeitada), então nenhum registro de auditoria contém o texto.
- **CA12 (R2, R3)** — Na tela (roteiro manual, R11): escolher um produto com texto padrão preenche a linha; "aplicar a todos" copia o texto da linha para as outras; trocar o produto da linha troca o texto pelo do novo produto.

## Casos de borda e erros
- Texto só com espaços e quebras, no cadastro ou na linha: sem texto (R4).
- Texto no limite (500): cabe no XSD (`maxLength` 500 do `infAdProd`).
- Produto sem texto padrão: a linha começa vazia.
- Produto desativado depois de escolhido: a linha é recusada como hoje (spec 0004); o texto não muda isso.
- Troca do produto da linha depois de editar o texto: o texto é substituído pelo padrão do novo produto (a edição se perde, como o preço sugerido hoje).
- "Aplicar a todos" com uma linha só: não faz nada visível.
- Texto longo no DANFE: quebra em linhas na coluna da descrição, e a linha do item cresce, como já acontece (spec 0004, R8); a paginação continua certa.
- Carta de correção: não muda nada aqui (o texto da nota autorizada só se corrige por CC-e, como hoje).

## Invariantes (o que não pode mudar)
- Nota sem texto nos itens: XML byte a byte igual ao de hoje, nas quatro variantes de IBS/CBS e nos dois regimes.
- Descrição, NCM, unidade e tributação continuam vindo do cadastro na montagem; só o texto da linha vem do formulário.
- XML só pelo gerador de `escrita.rs`, sem `format!`; a ordem dos grupos do XSD não muda.
- A CLI `nfe-poc` gera o mesmo XML de hoje.
- Erro de validação não consome número.
- O DANFE continua imprimindo só o que está no `procNFe`, sem deduzir nada.

## Restrições
- Sem dependência nova.
- Migração só com coluna nova (`ALTER TABLE produto ADD COLUMN`), sem mudar as existentes.
- O texto é dado da empresa e do cliente: só no banco cifrado, nunca em log, auditoria ou nome de arquivo.

## Questões em aberto
- Nenhuma.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-17 | Criação | Pedido da pessoa responsável: placa do veículo por item, como no Bling, e base para importar os produtos do Bling |
| 2026-12-17 | Status → aprovada | Aprovação da pessoa responsável |
| 2026-12-17 | Status → implementada | `/implement`: T1–T8 |
