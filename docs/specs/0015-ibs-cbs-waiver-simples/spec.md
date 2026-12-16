# 0015 — NF-e do Simples Nacional sem o grupo IBS/CBS durante a dispensa

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-15
- **ADRs relacionados:** [0013](../../adr/0013-taxation-on-the-product.md)

## Contexto e problema
O app sempre põe o IBS/CBS na NF-e do Simples Nacional (CRT 1). Em Produção, até 31/12/2026, vai o `gIBSCBS` do ano-teste (CBS 0,9% e IBS estadual 0,1%); a partir de 01/01/2027, o `gTribSN` com as alíquotas efetivas e o `cAtivSN` em cada item (spec 0012, R1). Não há como desligar.

A contabilidade de um emitente orientou que o Simples Nacional está dispensado de informar o IBS/CBS por enquanto, e perguntou se o app tem uma opção para não preencher o grupo enquanto a dispensa valer. Hoje a nota sai com o grupo do regime regular, que não é o do Simples. Isso aconteceu numa nota de Produção de 15/12/2026: foi autorizada, mas sem seguir a tabela da NT 2026.005 v1.01 (ver a spec 0012, Questões em aberto).

O leiaute permite omitir: no XSD do PL_010h, `imposto/IBSCBS`, `total/IBSCBSTot` e `prod/cAtivSN` têm `minOccurs="0"` (`xsd/nfe-v4.00/leiauteNFe_v4.00.xsd`). A NT 2026.005 não rejeita a falta deles no CRT 1. Falta conferir a NT 2025.002 v1.61 e testar na homologação da SEFAZ-SP (ver Questões em aberto).

## Objetivos
- Deixar o emitente do Simples escolher emitir sem o grupo IBS/CBS enquanto a dispensa valer.
- Fazer a opção parar de valer sozinha no fim da dispensa, sem depender de alguém lembrar de desligar.
- Não mudar nada para quem não ligar a opção.

## Fora de escopo
- **CRT 2, 3 e 4.** O CRT 2 e o 4 continuam recusados (spec 0013, R13); o Regime Normal continua com o grupo.
- **Decidir se a dispensa vale e para quem.** O app só oferece a opção; quem decide é a pessoa responsável, com a contabilidade.
- **Mudar a regra de R1 da spec 0012** (o `gTribSN` em Produção desde 14/12/2026). Isso continua como questão em aberto naquela spec.
- **Refazer notas já autorizadas** (cancelar e reemitir).
- **CLI `nfe-poc`.** Continua com o grupo do ano-teste.
- **Data final configurável na tela.** A data fica no código (R2).

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Opção no emitente:** o cadastro do emitente ganha a caixa "Emitir sem IBS/CBS durante a dispensa do Simples Nacional", desligada por padrão. Os emitentes já gravados ficam com ela desligada. Ela só aparece com CRT 1. Uma dica junto da caixa diz até quando a dispensa vale no app (R2) e que a decisão é da contabilidade. O detalhe do emitente mostra se a opção está ligada. | obrigatório |
| R2 | **Fim da dispensa no app:** o fim fica numa constante só, com a data e a hora de Brasília em que a dispensa deixa de valer. O valor inicial é 01/01/2027 00:00 (só notas de 2026), até a contabilidade confirmar outra data (ver Questões em aberto). A nota com `dhEmi` antes desse instante está na dispensa; desde ele, não está. | obrigatório |
| R3 | **Quando vale:** a nota sai sem o grupo quando o emitente tem CRT 1, a opção está ligada e o `dhEmi` está na dispensa (R2), em Produção e em Homologação. Fora disso, sai como hoje (spec 0012, R1). A regra é escolhida pelo `dhEmi` que vai no XML, na revisão e de novo na confirmação, e vale também em "Corrigir e reenviar". | obrigatório |
| R4 | **XML sem o grupo:** a nota não tem `imposto/IBSCBS` em nenhum item, nem `total/IBSCBSTot`, nem `prod/cAtivSN`. O `emit` continua com CRT 1 e sem `tpRegimeIBSCBS`. ICMS, PIS, COFINS, `vNF` e a menção do Simples (`infCpl`) ficam como hoje. O XML assinado valida no XSD do PL_010h. | obrigatório |
| R5 | **O que deixa de ser exigido:** com a nota sem o grupo, a falta das alíquotas efetivas do emitente não recusa a emissão (spec 0012, R6), e o IBS/CBS do produto (CST, `cClassTrib` e redução) não entra na nota nem recusa a emissão (spec 0013, CST 200 no Simples). As demais conferências do produto e do destinatário continuam. | obrigatório |
| R6 | **Revisão:** com a nota sem o grupo, a revisão mostra "IBS/CBS: não informado (dispensa do Simples Nacional)" no lugar das linhas de IBS e CBS, e não mostra o aviso de alíquota antiga (spec 0012, R7). | obrigatório |
| R7 | **DANFE:** o DANFE de uma nota sem o grupo sai com os campos de IBS, CBS e IS dos totais e dos itens vazios, sem quebrar o quadro. Notas com o grupo saem como hoje. | obrigatório |
| R8 | **Documentação:** `CHANGELOG.md` `[Unreleased]`; `docs/architecture.md` (a opção no emitente e a escolha da regra); `docs/roteiro-app-homologacao-sp.md` com um passo para emitir em Homologação com a opção ligada e anotar o `cStat`. | obrigatório |

## Critérios de aceite
Os critérios de regra viram testes sem janela, com o relógio injetável, como nas specs 0008 e 0012. Os de XML também têm teste de XSD com `xmllint` (`just test-xml`). Os critérios *manuais* entram na conferência da pessoa responsável, em homologação.

- **CA1 (R1)** — Dado um banco com emitentes gravados antes desta spec, quando o cofre é aberto, então todos têm a opção desligada; um emitente novo também começa com ela desligada; ligada e salva, ela continua ligada ao reabrir.
- **CA2 (R2, R3)** — Dado um emitente com CRT 1 e a opção ligada, em Produção, quando a nota tem `dhEmi` em 31/12/2026 23:59:59 de Brasília, então sai sem o grupo; com 01/01/2027 00:00:00 de Brasília (ou 03:00:00 UTC), sai com as regras de 2027 (`gTribSN`).
- **CA3 (R3)** — Dado o emitente de CA2 em Homologação, quando a nota tem `dhEmi` em 15/12/2026, então sai sem o grupo; dado o mesmo emitente com a opção desligada, então sai com o `gTribSN`, como hoje.
- **CA4 (R3)** — Dado um emitente com CRT 3 que tinha a opção ligada quando era CRT 1, quando emite com as regras de 2027, então a nota sai com o `gIBSCBS` do regime regular, como hoje.
- **CA5 (R4)** — Dado uma nota sem o grupo com dois itens, quando o XML é gerado, então não há `IBSCBS` em nenhum `det`, nem `IBSCBSTot` em `total`, nem `cAtivSN` em `prod`; o `emit` tem CRT 1 e não tem `tpRegimeIBSCBS`; o `vNF` é a soma dos `vProd`; o `infCpl` tem a menção do Simples; o XML assinado valida no XSD do PL_010h.
- **CA6 (R5)** — Dado um emitente com a opção ligada e sem as alíquotas efetivas, quando revisa uma nota na dispensa com um produto de CST 200, então a revisão é aceita; com a opção desligada, a mesma nota é recusada como hoje (spec 0012, R6, ou spec 0013, CST 200 no Simples).
- **CA7 (R6)** — Dado a nota de CA5, quando é revisada, então a revisão mostra "IBS/CBS: não informado (dispensa do Simples Nacional)", não mostra linhas de IBS e CBS e não traz o aviso de alíquota antiga.
- **CA8 (R7)** — Dado o `procNFe` da nota de CA5, quando o DANFE é gerado, então os campos de IBS, CBS e IS dos totais e dos itens estão vazios e o PDF é gerado sem erro; o DANFE de uma nota de 2026 com o grupo continua igual ao de hoje.
- **CA9 (R3)** — Dado uma revisão de 31/12/2026 23:59 com a opção ligada, quando é confirmada em 01/01/2027 00:00, então a confirmação usa as regras de 2027 e exige as alíquotas efetivas.
- **CA10 (R1, R3, R8)** *manual* — Dado um emitente de teste em Homologação com CRT 1 e a opção ligada, quando a pessoa responsável segue o passo novo do roteiro, então anota o `cStat` da nota sem o grupo (esperado: 100); a caixa só aparece com CRT 1, e a revisão e o DANFE seguem R6 e R7.

## Casos de borda e erros
- **Opção ligada depois do fim da dispensa:** a caixa continua gravada, mas não tem efeito (R3). A dica mostra que a dispensa no app terminou.
- **Emitente que muda de CRT 1 para 3:** a opção fica gravada, sem efeito (CA4); se voltar a CRT 1, ela volta a valer.
- **Virada durante a revisão:** a regra é conferida de novo na confirmação (CA9), como na spec 0012.
- **Nota rejeitada reenviada:** "Corrigir e reenviar" escolhe a regra pelo `dhEmi` novo; uma rejeitada sem o grupo pode voltar com o `gTribSN` depois do fim da dispensa.
- **Rejeição da SEFAZ por falta do grupo:** se a homologação rejeitar (CA10), a opção não vai para Produção; o `cStat` e o `xMotivo` vão para as Questões em aberto e a spec é revista.

## Invariantes (o que não pode mudar)
- Com a opção desligada, o XML é o de hoje, byte a byte para as mesmas entradas, nos dois ambientes.
- Notas já autorizadas não mudam, nem o XML nem o DANFE gerado de novo.
- CRT 3 e a CLI `nfe-poc` não mudam.
- A ordem das recusas antes de reservar número (`montagem::montar`) continua a mesma; nada é reservado quando a nota é recusada.

## Restrições
- XML só pelo gerador e escape de `nfe-xml` (`escrita.rs`).
- A opção é só um campo do emitente; nenhum dado novo sai do computador.

## Questões em aberto
- [ ] **Data final da dispensa (R2):** 31/12/2026 ou 28/02/2027 (o IBS/CBS do Simples exigido a partir de 01/03/2027, segundo textos de terceiros sobre o Ato Conjunto RFB/CGIBS 7/2026)? Confirmar com a contabilidade e no texto oficial do ato. A spec começa com o fim em 01/01/2027 00:00, o mais curto.
- [ ] **Base legal da dispensa:** qual ato dispensa o Simples de informar o IBS/CBS na NF-e. Registrar aqui quando a contabilidade informar.
- [ ] **NT 2025.002 v1.61:** conferir se alguma regra de validação exige o `IBSCBS` ou o `IBSCBSTot` por data ou por CRT. A NT 2026.005 v1.01 não exige.
- [ ] **Aceite da SEFAZ-SP:** o `cStat` da nota sem o grupo em homologação (CA10).

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-15 | Número 0014 → 0015 | A 0014 é a das informações complementares, que entrou na `main` antes |
| 2026-12-15 | Status → implementada. As Questões em aberto continuam abertas; o CA10 (homologação) vem antes de ligar a opção em Produção | Entregue na branch desta spec |
