# 0012 — IBS e CBS de 2027 na NF-e do Simples Nacional

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-11
- **ADRs relacionados:** [0009](../../adr/0009-notes-in-db-and-app-idempotency.md), [0011](../../adr/0011-production-environment-and-numbering.md)

## Contexto e problema
A NF-e do app sai com o grupo `IBSCBS` do ano-teste de 2026: CST 000, `cClassTrib` 000001, CBS 0,9%, IBS estadual 0,1% e IBS municipal 0% (`IbsCbs::ano_teste_2026`, em `nfe-xml`). Esses valores valem só para 2026. Por isso a spec 0008 (R9) pôs uma barreira: a partir de 01/01/2027 (horário de Brasília), o app recusa toda emissão em Produção (`crates/app/src/emissao/barreira.rs`). Sem esta spec, quem emite em Produção fica parado na virada do ano.

O app só emite como Simples Nacional (CRT 1, CSOSN 102). Em 2027 muda o seguinte para esse emitente:
- **Alíquotas cheias não valem para ele.** A CBS do regime regular passa a 10,4% (alíquota de referência de 10,5% fixada pelo Senado, Resolução 61/2026, menos 0,1 p.p.), e o IBS vai a 0,05% estadual e 0,05% municipal (LC 214/2025). O optante que fica no DAS recolhe IBS e CBS dentro do DAS, numa alíquota efetiva que depende da faixa de receita.
- **Grupo próprio do Simples (NT 2026.005).** O item leva `gTribSN`, com a alíquota efetiva e o valor do IBS (`gIBSSN`) e da CBS (`gCBSSN`). O total leva `gTribSN` (`vIBSSN`, `vCBSSN`). A rejeição vem quando o total falta, sobra ou não bate com a soma dos itens (cStat 1275, 1276, 1277 e 1284). O XSD já está no repositório (PL_010h).
- **Código de atividade por item (`cAtivSN`, no `prod`).** 01: revenda ou venda de mercadoria industrializada pelo contribuinte (Anexo I). 02: demais bens sem ICMS (Anexo I). 03 e 04: Zona Franca de Manaus (Anexo II). 90: operação não tributável.

Fontes: XSD do PL_010h em `xsd/nfe-v4.00/`, notícias do Senado sobre a Resolução 61/2026, a NT 2026.005 v1.01 (PDF do Portal Nacional da NF-e, em `docs/referencias/`, fora do git, lido em 15/12/2026) e textos de terceiros sobre o Ato Conjunto RFB/CGIBS 7/2026, cujo texto ainda não foi lido na fonte oficial (ver Questões em aberto).

## Objetivos
- Emitir em Produção em 2027 com o grupo do Simples Nacional, sem a barreira de 01/01/2027.
- Testar o XML de 2027 na homologação da SEFAZ ainda em dezembro de 2026.
- Não mudar nada nas notas com data de 2026 em Produção.

## Fora de escopo
- **Simples com opção pelo regime regular do IBS/CBS** (`tpRegimeIBSCBS` 1, `gIBSCBS` com as alíquotas cheias), regime normal (CRT 3), excesso de sublimite (CRT 2) e MEI (CRT 4).
- **Cálculo da alíquota efetiva** pela receita bruta (RBT12), pelo anexo ou pela partilha do DAS (Res. CGSN 190/2026). Quem informa a alíquota é a pessoa, ou a contabilidade por ela.
- **CST e `cClassTrib` configuráveis**, monofásico (CST 620), crédito presumido, compras governamentais, devolução e outros CST.
- **PIS e COFINS:** os grupos continuam como hoje (CST 49). Ver Questões em aberto.
- **CLI `nfe-poc`:** continua com as alíquotas de 2026 ou as do arquivo de configuração.
- **Regras de 2029 em diante** (transição do ICMS para o IBS): ficam para outra spec, e a barreira passa para essa data (R10).
- **Recalcular ou reemitir notas já autorizadas.**

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Qual regra vale:** em Produção, a nota com `dhEmi` antes de 01/01/2027 00:00 (horário de Brasília) sai com as regras de 2026, como hoje, e a nota com `dhEmi` desde essa data sai com as regras do Simples de 2027 (R4, R5). Em Homologação, toda nota sai com as regras de 2027, inclusive em 2026 (antecipação para testar). A regra é escolhida pelo ambiente da nota e pelo `dhEmi` que vai no XML, na revisão e de novo na confirmação. Vale também para "Corrigir e reenviar". | obrigatório |
| R2 | **Alíquota efetiva no emitente:** o cadastro do emitente ganha "Alíquota efetiva do IBS no Simples (%)" e "Alíquota efetiva da CBS no Simples (%)", opcionais, de 0 a 100 com até 4 casas decimais, com erro junto do campo. O app guarda a data da última mudança de qualquer uma das duas e mostra as duas alíquotas e essa data no detalhe do emitente. Uma dica no formulário diz que os valores vêm da apuração do DAS (contabilidade) e mudam com a faixa de receita. | obrigatório |
| R3 | **Código de atividade no produto:** o cadastro do produto ganha "Atividade no Simples (cAtivSN)", uma lista com 01, 02, 03, 04 e 90 e a descrição de cada um, com 01 como padrão. Os produtos já gravados passam a ter 01. A tela Produtos e a busca de produto não mudam. | obrigatório |
| R4 | **XML do item com as regras de 2027:** cada `det` leva `cAtivSN` com o código do produto em `prod` e, em `imposto/IBSCBS`, `CST` 000, `cClassTrib` 000001, sem `gIBSCBS`, e `gTribSN` com `gIBSSN` (`pIBSSN`, `vIBSSN`) e `gCBSSN` (`pCBSSN`, `vCBSSN`). As alíquotas são as do emitente na hora da emissão. O valor é `vProd` do item × alíquota, arredondado meio para cima, como o cálculo de hoje (`aplicar_aliquota`). O `emit` continua com CRT 1 e sem `tpRegimeIBSCBS`. ICMS (CSOSN 102), PIS e COFINS ficam como hoje. | obrigatório |
| R5 | **Totais com as regras de 2027:** `IBSCBSTot` leva `vBCIBSCBS` (soma dos `vProd`, como hoje) e `gTribSN` com `vIBSSN` e `vCBSSN`, a soma dos valores dos itens, sem `gIBS` e `gCBS`. O `vNF` continua a soma dos `vProd`. | obrigatório |
| R6 | **Emitente sem alíquota:** quando a nota sai com as regras de 2027 e o emitente não tem as duas alíquotas efetivas, "Revisar", "Confirmar" e "Corrigir e reenviar" recusam com "informe as alíquotas efetivas do IBS e da CBS no Simples no cadastro do emitente". Nada é reservado, gravado nem enviado. Vale nos dois ambientes. | obrigatório |
| R7 | **Aviso de alíquota antiga:** quando a nota sai com as regras de 2027 e a data da última mudança das alíquotas (R2) é de um mês anterior ao do `dhEmi`, a revisão mostra um aviso pedindo para conferir as alíquotas com a contabilidade. O aviso não bloqueia a emissão. | obrigatório |
| R8 | **Revisão:** com as regras de 2027, a revisão mostra "IBS no Simples (x%): R$ …" e "CBS no Simples (y%): R$ …", somados de todos os itens, no lugar das linhas de IBS estadual, IBS municipal e CBS. Com as regras de 2026, a revisão fica como hoje. | obrigatório |
| R9 | **DANFE:** o DANFE de uma nota com `gTribSN` mostra, nos campos de IBS e CBS do quadro de totais e dos itens, os valores e as alíquotas do `gTribSN`. O quadro não quebra nem fica com campos de IBS estadual e municipal inventados. Notas antigas saem como hoje. | obrigatório |
| R10 | **Barreira para 2029:** a barreira da spec 0008 passa a recusar a emissão em Produção com `dhEmi` desde 01/01/2029 00:00 (horário de Brasília), com a mensagem de que as regras de 2029 ainda não estão no app. Homologação, cancelamento e CC-e continuam sem barreira. | obrigatório |
| R11 | **Documentação:** `CHANGELOG.md` `[Unreleased]`; `docs/architecture.md` (regra escolhida por ambiente e data; alíquota efetiva no emitente; `cAtivSN` no produto); `docs/roteiro-app-homologacao-sp.md` com um passo para emitir em Homologação com as regras de 2027 e conferir a autorização; `docs/roteiro-app-producao-sp.md` com a conferência das alíquotas efetivas antes da primeira nota de 2027. | obrigatório |

## Critérios de aceite
Os critérios de regra viram testes sem janela, com o relógio injetável como na spec 0008. Os de XML também têm teste de XSD com `xmllint` (`just test-xml`). Os critérios *manuais* entram na conferência da pessoa responsável, em homologação.

- **CA1 (R1)** — Dado um emitente em Produção, quando a nota tem `dhEmi` em 31/12/2026 23:59:59 de Brasília, então o XML é o de hoje, byte a byte para as mesmas entradas; com 01/01/2027 00:00:00 de Brasília (ou 03:00:00 UTC), sai com as regras de 2027.
- **CA2 (R1)** — Dado um emitente em Homologação, quando a nota tem `dhEmi` em 11/12/2026, então sai com as regras de 2027.
- **CA3 (R1, R6)** — Dado uma nota rejeitada em Produção com `dhEmi` em 2026, quando é corrigida e reenviada com `dhEmi` em 2027, então o reenvio usa as regras de 2027 e exige as alíquotas do emitente.
- **CA4 (R4)** — Dado um emitente com IBS 0,5% e CBS 3,25%, e uma nota de 2027 com um item de R$ 100,00 de um produto com `cAtivSN` 01, quando o XML é gerado, então o item tem `<cAtivSN>01</cAtivSN>` em `prod`, `IBSCBS` com CST 000 e `cClassTrib` 000001, sem `gIBSCBS`, e `gTribSN` com `pIBSSN` 0.5000, `vIBSSN` 0.50, `pCBSSN` 3.2500 e `vCBSSN` 3.25; o `emit` tem CRT 1 e não tem `tpRegimeIBSCBS`; o XML valida no XSD do PL_010h.
- **CA5 (R4, R5)** — Dado três itens de R$ 0,33 e CBS de 1%, quando o XML é gerado, então cada `vCBSSN` é 0.00 e o total `vCBSSN` é 0.00 (soma dos itens, não o valor sobre o total); com itens de R$ 10,00, R$ 20,00 e R$ 30,55, `vIBSSN` e `vCBSSN` do total são a soma dos itens e o `vNF` é 60.55.
- **CA6 (R5)** — Dado uma nota com as regras de 2027, quando o XML é gerado, então `IBSCBSTot` tem `vBCIBSCBS` e `gTribSN`, e não tem `gIBS` nem `gCBS`; o XML valida no XSD.
- **CA7 (R2)** — Dado o cadastro do emitente, quando a alíquota é -1, 100,0001, "abc" ou tem 5 casas decimais, então é recusada com o erro junto do campo; vazia é aceita; 0 e 100 são aceitas.
- **CA8 (R2)** — Dado um emitente salvo com as alíquotas em 05/12/2026, quando é salvo de novo em 10/12/2026 sem mudar as alíquotas, então a data da última mudança continua 05/12/2026; mudando uma delas, passa a ser 10/12/2026.
- **CA9 (R3)** — Dado um banco com produtos gravados antes desta spec, quando o cofre é aberto, então todos têm `cAtivSN` 01; um produto novo sem escolha também tem 01; um código fora da lista (05, vazio) é recusado.
- **CA10 (R6)** — Dado um emitente sem alíquota da CBS e uma nota com as regras de 2027, quando se revisa ou confirma, então é recusado com a mensagem de R6, nenhum número é reservado e nada vai à SEFAZ; com `dhEmi` de 2026 em Produção, a mesma nota é aceita.
- **CA11 (R7)** — Dado alíquotas mudadas pela última vez em 20/12/2026, quando uma nota de 2027 é revisada em 05/01/2027, então a revisão traz o aviso de conferir as alíquotas; em 25/12/2026, em Homologação, não traz.
- **CA12 (R8)** — Dado a nota de CA4, quando é revisada, então a revisão mostra "IBS no Simples (0,5%): R$ 0,50" e "CBS no Simples (3,25%): R$ 3,25", e não mostra IBS estadual, IBS municipal nem CBS.
- **CA13 (R9)** — Dado o `procNFe` da nota de CA4, quando o DANFE é gerado, então os campos de IBS e CBS dos totais e do item mostram R$ 0,50 e R$ 3,25 com as alíquotas 0,50% e 3,25%; o DANFE de uma nota de 2026 continua igual ao de hoje.
- **CA14 (R10)** — Dado um emitente em Produção, quando a nota tem `dhEmi` em 31/12/2028 23:59:59 de Brasília, então é aceita; com 01/01/2029 00:00:00, é recusada com a mensagem de R10; em Homologação, em 2029, é aceita.
- **CA15 (R1, R4, R11)** *manual* — Dado um emitente de teste em Homologação com alíquotas cadastradas, quando a pessoa responsável segue o roteiro de homologação, então a SEFAZ-SP autoriza a nota com `gTribSN` (cStat 100), e o DANFE e a revisão mostram os valores do Simples.

## Casos de borda e erros
- **Virada do ano durante a revisão:** a regra é conferida de novo na confirmação, com o `dhEmi` que vai na nota. Uma revisão de 31/12 confirmada em 01/01 pode passar a exigir as alíquotas (R6) e mudar os valores.
- **Emitente que volta de Produção para Homologação:** passa a emitir com as regras de 2027 (R1), mesmo em 2026.
- **Alíquota 0:** aceita, e a nota sai com `vIBSSN`/`vCBSSN` 0.00. Pode ser a da faixa ou um erro de digitação; o aviso de R7 não trata disso.
- **Alíquota mudada entre a revisão e a confirmação:** a confirmação usa a alíquota gravada naquele momento, e a nota guarda o que saiu no XML.
- **Nota rejeitada de 2026 reenviada em Homologação:** sai com as regras de 2027 (R1).
- **Item com `cAtivSN` 90 (não tributável):** sai com o código e com as alíquotas do emitente, como os demais. Ver Questões em aberto.
- **Valores grandes:** o produto de valor máximo pela alíquota máxima não estoura (mesma conta de `aplicar_aliquota`, já testada no limite).

## Invariantes (o que não pode mudar)
- Notas com `dhEmi` em 2026 em Produção: XML, revisão e DANFE iguais aos de hoje, byte a byte para as mesmas entradas.
- Notas já gravadas não mudam. Exportação, pasta das notas e DANFE de notas antigas usam o `procNFe` guardado.
- A validação acontece antes de reservar o número, e a nota é gravada antes do envio ([ADR 0009](../../adr/0009-notes-in-db-and-app-idempotency.md)).
- Numeração por emitente e ambiente ([ADR 0011](../../adr/0011-production-environment-and-numbering.md)).
- XML só pelo gerador de `nfe-xml`. `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).
- Migrações existentes não são editadas; colunas novas entram por migração nova, só aditiva.
- A CLI `nfe-poc` não muda.

## Restrições
- **Prazo:** a versão precisa estar instalada antes de 01/01/2027, e o roteiro de homologação deve rodar antes disso.
- **Produção:** o agente não emite em Produção nem roda os roteiros. A primeira nota de 2027 em Produção é da pessoa responsável.
- **Precisão:** alíquotas em décimos de milésimo de ponto percentual (`_e4`), como hoje; nada de ponto flutuante em valor fiscal.
- **XSD:** o teste de XSD usa o PL_010h já versionado. Se sair um pacote novo da NT 2026.005 (v1.01) até a implementação, ele é baixado e registrado em `xsd/README.md`.

## Questões em aberto
- [ ] **Regra em Produção entre 14/12 e 31/12/2026 (R1):** a NT 2026.005 v1.01 pôs os campos do Simples em Produção em 14/12/2026 (Cronograma, pág. 3), e a tabela da seção 2.3 (pág. 6) não tem condição de ano nem de `dhEmi`: o CRT 1 sem regime regular não informa `tpRegimeIBSCBS` nem `gIBSCBS`, e informa `cAtivSN` e `gTribSN` (`gIBSSN` e `gCBSSN`). R1 só adota essas regras em Produção a partir de 01/01/2027, então a nota de Produção de 14/12 a 31/12/2026 sai com `gIBSCBS` (0,9%/0,1%), sem `gTribSN` e sem `cAtivSN`, fora da tabela da NT. A SEFAZ-SP autoriza assim (uma nota de 15/12/2026 recebeu cStat 100), porque as únicas regras de validação da NT (seção 4, pág. 10) conferem os totais do `gTribSN` (1275, 1276, 1277 e 1284) e nenhuma rejeita o `gIBSCBS` no CRT 1 nem a falta do `gTribSN` ou do `cAtivSN`. Antes de mudar R1, falta saber com a contabilidade que alíquota efetiva vai no `gTribSN` em dezembro de 2026, quando o DAS ainda não tem IBS/CBS; a NT não diz.
- [ ] **CST e `cClassTrib` do Simples com `gTribSN`:** a spec assume CST 000 e `cClassTrib` 000001, os de hoje. A NT 2026.005 v1.01 não diz: a tabela da seção 2.3 só diz que o `gIBSCBS` vai "caso seja exigido pelo CST" e que, no CRT 1 sem regime regular, não é informado. Confirmar no informe da tabela de `cClassTrib` ou com a contabilidade antes do roteiro de Produção.
- [x] **Data e versão da NT 2026.005:** v1.01, publicada no portal em 02/12/2026 (a capa diz novembro de 2026). A v1.01 só mudou a implantação em Produção dos campos do Simples, de 16/11/2026 para 14/12/2026. O evento "Tributação do Simples Nacional" (412140), gerado pelo fisco, tem implantação futura. Ver a questão da regra entre 14/12 e 31/12/2026.
- [ ] **Ato Conjunto RFB/CGIBS 7/2026 e 01/03/2027:** a NT 2026.005 não fala em exigir o IBS/CBS do Simples só a partir de 01/03/2027. Falta ler o texto oficial do Ato Conjunto.
- [ ] **PIS e COFINS em 2027:** extintos para fatos geradores desde 01/01/2027 (LC 214/2025). Os grupos são opcionais no XSD. Falta saber se a NF-e do Simples de 2027 ainda deve levá-los (CST 49) ou omiti-los, e se alguma regra da SEFAZ rejeita uma das duas formas. A spec mantém como hoje.
- [ ] **DANFE (NT 2026.010) e o `gTribSN`:** a spec assume que os campos de IBS e CBS mostram os valores do Simples (R9). Conferir no PDF da NT 2026.010 em `docs/referencias/`.
- [ ] **`cAtivSN` 90 e alíquota:** confirmar se o item não tributável leva `gTribSN` com alíquota 0 ou não leva o grupo. A NT 2026.005 v1.01 não diz.
- [x] **Outras regras da NT 2026.005, fora do escopo desta spec:** o MEI (CRT 4) não informa o grupo `IBSCBS` (seção 2.3, pág. 7); o CRT 2 sem regime regular informa `gIBSCBS` com a CBS de alíquota zero e o `gTribSN` só com `gCBSSN`; o CRT 1 ou 2 com regime regular informa `tpRegimeIBSCBS` 1 e `gIBSCBS`, sem `gTribSN`; o CST 620 (monofásico) leva `gIBSCBSMono` e não leva `gTribSN`; na devolução e no retorno por recusa, o `IBSCBS` do item espelha o da nota referenciada (seção 2.4).

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-15 | Fontes e Questões em aberto: data e versão da NT 2026.005 resolvidas; nova questão sobre a regra em Produção entre 14/12 e 31/12/2026 (R1); o que a NT diz e não diz sobre CST/`cClassTrib`, `cAtivSN` 90 e os regimes fora do escopo. R1 não muda até a contabilidade dizer a alíquota de dezembro de 2026 | Leitura do PDF oficial da NT 2026.005 v1.01, depois de uma nota de Produção de 15/12/2026 com CRT 1 e `gIBSCBS` ser autorizada |
| 2026-12-13 | Status → implementada. As questões em aberto continuam abertas: dependem da NT 2026.005, da NT 2026.010 ou da contabilidade, e devem ser conferidas antes da primeira nota de 2027 em Produção | Entregue no PR #27, em 12/12/2026 |
