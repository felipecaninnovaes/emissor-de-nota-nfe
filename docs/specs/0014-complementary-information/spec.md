# 0014 — Informações complementares digitadas na emissão

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-14
- **ADRs relacionados:** [0009](../../adr/0009-notes-in-db-and-app-idempotency.md) (formulário guardado na nota)

## Contexto e problema
Hoje o `infAdic/infCpl` da NF-e só leva o que o app escreve sozinho: a menção do Simples Nacional com CRT 1 ([spec 0007](../0007-danfe-moc-layout/spec.md), R10) e, com item de CSOSN 101, a frase do crédito ([spec 0013](../0013-per-product-taxation/spec.md), R12). A pessoa que emite não tem onde escrever o número do pedido, as condições de entrega, os dados bancários, a referência a um contrato ou qualquer outra observação da nota. A spec 0007 deixou o campo digitado "para outra spec", e a [análise de requisitos](../../analise-de-requisitos.md) o prevê no MVP (RF-EMI-06). A pessoa responsável pediu essa opção.

## Objetivos
- A tela de emissão tem um campo livre de informações complementares, que vai no `infCpl` da nota e, por ele, no DANFE.
- A menção legal do Simples continua automática e não pode ser apagada pela pessoa.
- Texto que a SEFAZ recusaria é barrado antes de reservar o número.

## Fora de escopo
- **Texto padrão por emitente** que já venha preenchido no campo.
- **Informações adicionais do produto** (`infAdProd`, no item).
- **Informações de interesse do fisco** (`infAdFisco`) e os grupos `obsCont`, `obsFisco` e `procRef`.
- **Variáveis no texto** (como as da descrição do Emissor de NFS-e).
- **Conversão automática** de caracteres fora do `TString` (aspas curvas, travessão, `€`): eles são recusados (R3).
- **CLI `nfe-poc`:** continua só com a menção automática.
- **Notas já gravadas:** não mudam.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Campo na emissão:** a tela Emitir tem "Informações complementares", caixa de texto de várias linhas, opcional e vazia por padrão, com o número de caracteres restantes de 4.500. O texto vai no formulário da emissão (`FormularioEmissao.informacoes_complementares`), guardado na nota; o formulário guardado antes desta spec, sem o campo, é lido como vazio. | obrigatório |
| R2 | **Normalização:** antes de validar e de montar, o Rust troca cada quebra de linha (`\r\n`, `\n`, `\r`) e cada tabulação por espaço, junta os espaços seguidos num só e tira os das pontas. Texto vazio depois disso conta como sem texto. A revisão e o XML usam o texto normalizado. | obrigatório |
| R3 | **Validação antes de reservar número:** revisar, confirmar e reenviar recusam o texto normalizado com mais de 4.500 caracteres (a mensagem diz o tamanho) e o que tiver caractere fora do padrão `TString` do leiaute (a mensagem nomeia o primeiro). O erro vem com o prefixo do campo (`informacoesComplementares: motivo`), para a tela mostrá-lo junto do campo. Nada é reservado nem gravado. | obrigatório |
| R4 | **XML:** o `infCpl` junta, nesta ordem e separadas por `"; "`, as partes que existirem: a menção do Simples (CRT 1), a frase do crédito do CSOSN 101 e o texto digitado. Com CRT 3 e texto, o `infAdic` sai só com ele; sem nenhuma parte, não há `infAdic`, como hoje. O texto é escrito pelo gerador de `escrita.rs` (com o escape de `&`, `<` e `>`), no lugar do XSD já usado. | obrigatório |
| R5 | **Revisão:** "Revisar" devolve e mostra o `infCpl` final, como vai no XML (a parte automática mais o texto). Sem `infCpl`, a revisão não mostra o quadro. | obrigatório |
| R6 | **Reenvio e nova emissão:** "Corrigir e reenviar" abre o formulário com o texto guardado na nota, editável, e o reenvio usa o texto do formulário. "Limpar" e "Emitir outra para este destinatário" deixam o campo vazio. | obrigatório |
| R7 | **Privacidade:** o texto fica só no banco cifrado (no formulário e no XML da nota). A auditoria e o log nunca o levam. | obrigatório |
| R8 | **Documentação:** passo no [roteiro do app](../../roteiro-app-homologacao-sp.md) (emitir com texto de várias linhas e com `&`, conferir o `infCpl` no XML e no DANFE), `docs/architecture.md` (campo do formulário e composição do `infCpl`) e `CHANGELOG.md` `[Unreleased]`. | obrigatório |

## Critérios de aceite
Cada critério vira pelo menos um teste.

- **CA1 (R4)** — Dado um emitente CRT 1, itens sem CSOSN 101 e o texto "Pedido 123", quando o XML é gerado, então o `infCpl` é a menção do Simples seguida de `"; Pedido 123"`, e o XML assinado valida no XSD (`just test-xml`).
- **CA2 (R4)** — Dado um emitente CRT 1 com `pCredSN`, um item de CSOSN 101 e um texto, quando o XML é gerado, então o `infCpl` é menção, `"; "`, frase do crédito, `"; "`, texto, e o XML valida no XSD.
- **CA3 (R4)** — Dado um emitente CRT 3 e um texto, quando o XML é gerado, então há `infAdic/infCpl` só com o texto, sem a menção, entre `pag` e `infRespTec`, e o XML valida no XSD; sem texto, o XML não tem `infAdic`.
- **CA4 (R4)** — Dado um formulário sem texto, quando o XML é gerado, então ele é byte a byte igual ao gerado antes desta spec (os testes de XML existentes, como `xml_da_fase_0_nao_muda`, passam sem mudar as fixtures).
- **CA5 (R2)** — Dado o texto `"  Linha 1\r\nLinha 2\n\n\tLinha 3  "`, quando a nota é montada, então o texto usado é `"Linha 1 Linha 2 Linha 3"`; dado `" \n \t "`, então a nota sai como sem texto.
- **CA6 (R3)** — Dado um texto normalizado de 4.501 caracteres, quando se revisa ou se confirma, então a emissão é recusada com `informacoesComplementares:` e o tamanho, e a numeração não muda; dado um texto de 4.500 caracteres com acentos, num emitente CRT 1 com item de CSOSN 101, então a nota é montada e o XML valida no XSD.
- **CA7 (R3)** — Dado um texto com `“` (aspas curvas) ou `€`, quando se revisa, então a emissão é recusada com `informacoesComplementares:` e o caractere, e nada é reservado.
- **CA8 (R4)** — Dado o texto `"A & B <C>"`, quando o XML é gerado, então o `infCpl` tem `A &amp; B &lt;C&gt;`, e o XML assinado valida no XSD com a assinatura conferida pelo `xmlsec1`.
- **CA9 (R1, R6)** — Dado um formulário guardado em JSON sem o campo, quando é lido, então o texto é vazio; dada uma nota rejeitada emitida com texto, quando é reenviada, então a nova tentativa sai com o texto do formulário.
- **CA10 (R5)** — Dado um emitente CRT 1 e um texto, quando se revisa, então a revisão devolve o `infCpl` igual ao do XML montado; dado um emitente CRT 3 sem texto, então a revisão não tem `infCpl`.
- **CA11 (R7)** — Dada uma emissão com texto, quando ela termina (autorizada ou rejeitada), então nenhum registro de auditoria contém o texto.

## Casos de borda e erros
- Texto só com espaços e quebras: sem texto (R2), como o campo vazio.
- Texto no limite (4.500): sempre cabe nos 5.000 do XSD, porque a parte automática não passa de 300 caracteres.
- Texto colado de editor com aspas curvas ou travessão: recusado com o caractere (R3); a pessoa troca e revisa de novo.
- Texto mudado entre a revisão e a confirmação: a confirmação monta de novo com o formulário enviado, como os outros campos.
- O DANFE já imprime o `infCpl` inteiro e continua na folha seguinte o que não couber (spec 0007, R7): não muda.

## Invariantes (o que não pode mudar)
- Nota sem texto: XML byte a byte igual ao de hoje, nos dois regimes e nas duas regras de IBS/CBS.
- A menção do Simples e a frase do crédito continuam automáticas, primeiro no `infCpl`, e só com CRT 1.
- XML só pelo gerador de `escrita.rs`, sem `format!`; a ordem dos grupos do XSD não muda.
- A CLI `nfe-poc` gera o mesmo XML de hoje.
- Erro de validação não consome número.

## Restrições
- Sem dependência nova.
- O texto é dado da empresa e do cliente: só no banco cifrado, nunca em log, auditoria ou nome de arquivo.

## Questões em aberto
- Nenhuma.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-14 | Criação | Pedido da pessoa responsável: informações complementares na emissão |
| 2026-12-15 | Status → implementada. O caractere invisível (controle, espaço especial) é nomeado pelo código (`U+00A0`) na mensagem de R3 | `/implement`: T1–T5 |
