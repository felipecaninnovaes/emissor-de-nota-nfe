# 0013 — Tributação por produto, Regime Normal e venda interestadual

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-13
- **ADRs relacionados:** [0009](../../adr/0009-notes-in-db-and-app-idempotency.md), [0011](../../adr/0011-production-environment-and-numbering.md); [0013](../../adr/0013-taxation-on-the-product.md) (tributação no produto em vez de perfis de tributação)

## Contexto e problema
Hoje a tributação da nota é fixa no `nfe-xml` e igual para todos os itens: CFOP 5102, `orig` 0, CSOSN 102 (`ICMSSN102`), PIS e COFINS com CST 49, IBS/CBS com CST 000 e `cClassTrib` 000001, `idDest` 1 e `CRT` 1 no `emit`. O produto só guarda código, descrição, NCM, unidade, preço e `cAtivSN` (`crates/nfe-db/src/produtos.rs`), e o destinatário só pode ser de SP (`crates/nfe-db/src/destinatarios.rs`, `uf_do_destinatario`).

Com isso, o app não atende:
- o produto com outro CSOSN (crédito do Simples, imune, isento, não tributado);
- a empresa do **Regime Normal** (CRT 3), que precisa do CST do ICMS e do ICMS próprio calculado;
- o produto com IBS/CBS diferente da tributação integral (alíquota reduzida, imunidade);
- a **venda para fora de SP**, com CFOP 6xxx.

A pessoa responsável pediu que o cadastro do produto tenha, como campos obrigatórios: NCM, CST (Regime Normal), CSOSN (Simples), CFOP (amarrado ao produto, outro para fora do estado), `cClassTrib`, código de benefício (`cBenef`) e CST do IBS/CBS. A [análise de requisitos](../../analise-de-requisitos.md) (RF-TRI-01, RF-TRI-02, RF-TRI-09) previa isso para o MVP, mas com perfis de tributação; esta spec põe a tributação direto no produto, como foi pedido.

## Objetivos
- Cada produto carrega a própria tributação, e a nota usa a do produto em cada item.
- Emitir como Regime Normal (CRT 3) com ICMS próprio calculado, sem ST.
- Emitir para destinatário de outra UF com o CFOP interestadual e a alíquota interestadual do ICMS.
- Nenhuma nota de hoje muda: com os valores padrão (R9), o XML do Simples sai byte a byte igual.

## Fora de escopo
- **ICMS-ST** (cálculo ou retido: CST 10, 30, 60, 70; CSOSN 201, 202, 203, 500, 900), **DIFAL** (`ICMSUFDest`), **FCP**, **IPI**, desoneração (`vICMSDeson`, `motDesICMS`).
- **PIS e COFINS do Regime Normal** (CST 01 com alíquota): o Regime Normal só emite em Produção a partir de 01/01/2027, quando PIS e COFINS deixam de existir (R14). PIS e COFINS ficam como hoje para todos.
- **CRT 2 (excesso de sublimite) e CRT 4 (MEI):** a emissão é recusada (R13). O MEI é o candidato à próxima spec: usa o CSOSN como o Simples, e falta confirmar a regra de IBS/CBS dele em 2027 (NT 2026.005).
- **DIFAL** fica para uma spec própria: exige a alíquota interna e o FCP de cada UF de destino (às vezes por NCM). Até lá, vale a recusa de R20.
- **Simples com opção pelo regime regular do IBS/CBS** (`tpRegimeIBSCBS`).
- **CST do IBS/CBS** além de 000, 200 e 410; crédito presumido, monofásico, diferimento do IBS/CBS.
- **Tabelas embutidas** de CFOP, `cClassTrib` e `cBenef`: o app confere o formato e a coerência (R2, R3, R5), não a existência do código na tabela oficial.
- **Natureza da operação configurável**, devolução, remessa, exportação (CFOP 7xxx) e operações de entrada.
- **"Não sei o CEP"** para outras UFs: continua só em SP.
- **Perfis de tributação** reaproveitáveis entre produtos.
- **CLI `nfe-poc`:** continua com CRT 1, CSOSN 102, CFOP 5102 e origem 0. O `[ibs_cbs]` do `nfe-poc.toml` passa pelos tipos desta spec (ver "Histórico de mudanças").
- **Notas já gravadas:** não são recalculadas.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Origem da mercadoria:** o produto ganha "Origem" (`orig`), uma lista de 0 a 8 com a descrição de cada uma, padrão 0. Vai no grupo do ICMS de todo item, no lugar do 0 fixo. | obrigatório |
| R2 | **CFOP no produto:** o produto ganha "CFOP dentro de SP" e "CFOP para fora de SP", obrigatórios, 4 dígitos; o primeiro tem de começar com 5 e o segundo com 6, com erro junto do campo. | obrigatório |
| R3 | **ICMS do Simples no produto:** quando o emitente é CRT 1, o produto ganha "CSOSN", obrigatório, numa lista com 101, 102, 103, 300 e 400 e a descrição de cada um. | obrigatório |
| R4 | **ICMS do Regime Normal no produto:** quando o emitente é CRT 3, o produto ganha "CST do ICMS", obrigatório, numa lista com 00, 20, 40, 41, 50, 51 e 90 e a descrição de cada um, e os campos que o CST pede: "Alíquota interna do ICMS (%)" (obrigatória em 00, 20 e 51; opcional em 90), "Redução da base (%)" (`pRedBC`, obrigatória em 20; opcional em 51 e 90) e "Percentual diferido (%)" (`pDif`, obrigatório em 51). Percentuais de 0 a 100, até 4 casas decimais. Campo que o CST não usa não é gravado. | obrigatório |
| R5 | **Código de benefício:** o produto ganha "Código de benefício fiscal (cBenef)", com 8 ou 10 caracteres sem espaço, ou o texto `SEM CBENEF`. É obrigatório quando o CST do ICMS é 20, 40, 41, 50, 51 ou 90; opcional nos demais. Quando preenchido, vai no `prod` do item. | obrigatório |
| R6 | **IBS/CBS no produto:** o produto ganha "CST do IBS/CBS", numa lista com 000 (tributação integral), 200 (alíquota reduzida) e 410 (imunidade e não incidência), e "cClassTrib", 6 dígitos que começam pelos 3 do CST (erro junto do campo quando não começam). Com CST 200, o produto ganha "Redução da alíquota do IBS/CBS (%)" (`pRedAliq`), obrigatória, maior que 0 e menor que 100, até 4 casas. | obrigatório |
| R7 | **Formulário do produto:** os campos de ICMS mostrados são os do CRT do emitente (R3 ou R4), e os campos condicionados (R4, R5, R6) aparecem e somem conforme o CST escolhido. Os erros vêm do Rust, junto do campo, como hoje. A tela Produtos e a busca de produto não mudam. | obrigatório |
| R8 | **Produto incompleto para o regime:** quando o emitente muda de CRT, os produtos não são alterados. Na emissão, item cujo produto não tem a tributação do CRT atual (CSOSN para CRT 1, CST do ICMS para CRT 3) é recusado com o número da linha e "complete a tributação do produto <código> no cadastro", antes de reservar número. | obrigatório |
| R9 | **Migração dos produtos existentes:** os produtos gravados antes desta spec passam a ter origem 0, CFOP 5102 e 6102, CSOSN 102, CST do IBS/CBS 000 e `cClassTrib` 000001, sem CST do ICMS nem `cBenef`. Migração nova, só aditiva. | obrigatório |
| R10 | **Destinatário de outra UF:** o destinatário pode ser de qualquer UF. A IE de SP continua conferida com o dígito verificador; a de outra UF é conferida só no formato (de 2 a 14 dígitos, ou ISENTO conforme o `indIEDest` de hoje). O município continua conferido na tabela do IBGE da UF escolhida. | obrigatório |
| R11 | **Destino da operação e CFOP do item:** a nota tem `idDest` 1 quando o destinatário é de SP e 2 quando é de outra UF. Cada linha de item começa com o CFOP do produto para esse destino (R2). Antes de revisar, a pessoa pode trocar o CFOP da linha por outro de 4 dígitos que comece com 5 (`idDest` 1) ou 6 (`idDest` 2); fora disso, a linha é recusada com o número dela. O CFOP escolhido fica no formulário guardado da nota e vale no reenvio da rejeitada; trocar o destinatário para outra UF volta as linhas ao CFOP do produto. | obrigatório |
| R12 | **XML do ICMS do Simples (CRT 1):** CSOSN 102, 103, 300 e 400 saem em `ICMSSN102` com `orig` e o CSOSN do produto. CSOSN 101 sai em `ICMSSN101` com `orig`, `CSOSN`, `pCredSN` do emitente (R15) e `vCredICMSSN` = `vProd` × `pCredSN`, arredondado meio para cima. Com algum item 101, o `infCpl` ganha, depois da menção do Simples, a frase do art. 60 da Res. CGSN 140/2018 com o crédito somado dos itens e a alíquota. | obrigatório |
| R13 | **CRT no XML:** o `emit` leva o CRT do emitente (1 ou 3), no lugar do 1 fixo de hoje, que faz um emitente CRT 2 ou 4 emitir como CRT 1 sem aviso. Com CRT 2 ou 4, revisar, confirmar e reenviar recusam com "o app emite só como Simples Nacional (CRT 1) ou Regime Normal (CRT 3)", e nada é reservado. O cadastro do emitente continua aceitando CRT 2 e 4 e, com um deles escolhido, mostra junto do campo o aviso "o app ainda não emite com este CRT", sem impedir de salvar. A menção do Simples no `infCpl` só vai com CRT 1. | obrigatório |
| R14 | **Regime Normal só com as regras de 2027:** em Produção, com CRT 3, a nota com `dhEmi` antes de 01/01/2027 00:00 de Brasília é recusada com "o Regime Normal só emite em Produção a partir de 01/01/2027"; em Homologação, sai com as regras de 2027 em qualquer data (como na spec 0012). Nada é reservado na recusa. | obrigatório |
| R15 | **Crédito do Simples no emitente:** o cadastro do emitente ganha "Percentual de crédito do ICMS no Simples (%)" (`pCredSN`), opcional, de 0 a 100 com até 4 casas, e a data da última mudança, junto das alíquotas efetivas da spec 0012. Nota com item 101 e emitente sem `pCredSN` é recusada com "informe o percentual de crédito do ICMS no Simples no cadastro do emitente"; com a data de mudança de um mês anterior ao do `dhEmi`, a revisão mostra o aviso de conferir o percentual, sem bloquear. | obrigatório |
| R16 | **Alíquota do ICMS do Regime Normal:** com `idDest` 1, vale a alíquota interna do produto. Com `idDest` 2, vale 4% quando a origem é 1, 2, 3 ou 8; senão 7% quando o destinatário é de AC, AL, AM, AP, BA, CE, ES, GO, MA, MS, MT, PA, PB, PE, PI, RN, RO, RR, SE ou TO (Norte, Nordeste, Centro-Oeste e ES; DF incluso no Centro-Oeste); senão 12%. | obrigatório |
| R17 | **XML do ICMS do Regime Normal (CRT 3):** `modBC` 3 (valor da operação) e `vBC` = `vProd` × (1 − `pRedBC`), `vICMS` = `vBC` × alíquota (R16), cada um arredondado meio para cima. CST 00 → `ICMS00` (`orig`, `CST`, `modBC`, `vBC`, `pICMS`, `vICMS`); 20 → `ICMS20` (com `pRedBC`); 40, 41 e 50 → `ICMS40` (`orig`, `CST`); 51 → `ICMS51` com `vICMSOp` = `vBC` × alíquota, `pDif`, `vICMSDif` = `vICMSOp` × `pDif` e `vICMS` = `vICMSOp` − `vICMSDif`; 90 → `ICMS90` com base e imposto só quando o produto tem alíquota, senão só `orig` e `CST`. `ICMSTot` leva `vBC` e `vICMS` somados dos itens; `vNF` continua a soma dos `vProd`. | obrigatório |
| R18 | **XML do IBS/CBS por item:** `IBSCBS` leva o CST e o `cClassTrib` do produto. CST 000: como hoje para o Simples (`gTribSN` ou o grupo do ano-teste, conforme a spec 0012) e, para o CRT 3, `gIBSCBS` com as alíquotas de 2027 fixas no app (R19). CST 200: `gIBSCBS` com `gRed` (`pRedAliq` e `pAliqEfet`) em IBS estadual, IBS municipal e CBS, só para CRT 3. CST 410: só `CST` e `cClassTrib`, sem grupo de valores, e o item fica fora de `vBCIBSCBS` e dos totais de IBS/CBS. Item do Simples com CST 200 é recusado com o número da linha (ver Questões em aberto). | obrigatório |
| R19 | **IBS/CBS do Regime Normal em 2027:** a base (`vBC` do `gIBSCBS`) é `vProd` − `vICMS` do item. As alíquotas de 2027 do regime regular ficam fixas no `nfe-xml`, como as do ano-teste hoje, com a fonte num comentário. Os totais `gIBS`/`gCBS` do `IBSCBSTot` são a soma dos itens. | obrigatório |
| R20 | **Interestadual para não contribuinte:** com CRT 3, nota com `idDest` 2 para destinatário não contribuinte (`indIEDest` 9) e consumidor final é recusada na revisão, na confirmação e no reenvio com "venda para consumidor final não contribuinte de outra UF exige DIFAL, que o app ainda não tem", antes de assinar e de reservar número, porque a SEFAZ rejeita sem o `ICMSUFDest` (cStat 694). Com CRT 1, a nota segue, e o roteiro de homologação (R23) tem um passo com esse caso: se a SEFAZ-SP responder 694, a recusa passa a valer também para o CRT 1, por mudança registrada nesta spec. | obrigatório |
| R21 | **Revisão:** cada item mostra CFOP, CST ou CSOSN e, no CRT 3, base, alíquota e valor do ICMS. O resumo mostra a base e o ICMS totais (CRT 3), o crédito do Simples (CSOSN 101) e as linhas de IBS/CBS de cada regra, com a do item imune fora da soma. O texto fixo de hoje ("CSOSN 102 … CFOP 5102") sai. | obrigatório |
| R22 | **DANFE:** cada item mostra o CST (`orig` + CST, 3 dígitos) ou o CSOSN (`orig` + CSOSN, 4 dígitos), o CFOP, a base, a alíquota e o valor do ICMS lidos do grupo do XML; o quadro "Cálculo do imposto" mostra a base e o ICMS do `ICMSTot`. Notas antigas saem como hoje. | obrigatório |
| R23 | **Documentação:** `CHANGELOG.md` `[Unreleased]`; `docs/architecture.md` (tributação no produto, CFOP por destino, ICMS do Regime Normal, IBS/CBS por CST); `docs/roteiro-app-homologacao-sp.md` com passos para: produto 101, produto 300, emitente CRT 3 com CST 00 e 20, nota para fora de SP, produto com IBS/CBS 200 e 410, e nota do Simples (CRT 1) para consumidor final não contribuinte de outra UF, anotando o `cStat` (R20). | obrigatório |

## Critérios de aceite
Os critérios de XML também têm teste de XSD com `xmllint` (`just test-xml`). Os *manuais* entram na conferência da pessoa responsável, em homologação.

- **CA1 (R9, invariante)** — Dado um banco com produtos e notas de antes desta spec, quando o cofre é aberto e uma nota é montada para um destinatário de SP com CRT 1, então o produto tem origem 0, CFOP 5102/6102, CSOSN 102, CST 000 e `cClassTrib` 000001, e o XML é igual, byte a byte, ao de hoje para as mesmas entradas.
- **CA2 (R2)** — Dado o formulário do produto, quando o CFOP dentro de SP é 6102, 510 ou "51a2", ou o de fora é 5102, então é recusado com o erro junto do campo; 5405 e 6405 são aceitos.
- **CA3 (R3, R4, R7)** — Dado um emitente CRT 1, quando o produto é salvo sem CSOSN ou com 500, então é recusado; dado um emitente CRT 3, quando o produto é salvo com CST 20 sem redução da base, ou com CST 51 sem percentual diferido, ou com CST 00 sem alíquota, então é recusado com o erro junto do campo.
- **CA4 (R5)** — Dado um produto CST 40 sem `cBenef`, quando é salvo, então é recusado; com `SP123456`, `SP12345678` ou `SEM CBENEF`, é aceito; com `SP1234` ou `SP 123456`, é recusado; com CST 00 e sem `cBenef`, é aceito.
- **CA5 (R6)** — Dado um produto com CST do IBS/CBS 200 e `cClassTrib` 000001, quando é salvo, então é recusado (não começa por 200); com 200 e `pRedAliq` 0 ou 100, é recusado; com 410 e `cClassTrib` 410001, é aceito.
- **CA6 (R8)** — Dado um emitente que passou de CRT 1 para CRT 3 e um produto sem CST do ICMS, quando a nota é revisada, então é recusada com o número da linha e o código do produto, e nenhum número é reservado.
- **CA7 (R10)** — Dado o cadastro de destinatário, quando a UF é MG com município de MG e IE "0623079040081", então é aceito; com UF MG e município de SP, é recusado; com UF SP e IE de SP com dígito errado, continua recusado.
- **CA8 (R11)** — Dado um produto com CFOP 5102/6102 e um destinatário de MG, quando a nota é montada, então o item sai com CFOP 6102 e a nota com `idDest` 2; trocando o CFOP da linha para 6108, sai 6108; para 5102, a linha é recusada; trocando o destinatário para um de SP, a linha volta a 5102 e a nota sai com `idDest` 1.
- **CA9 (R12, R15)** — Dado um emitente CRT 1 com `pCredSN` 1,25% e um item de R$ 100,00 de produto 101 com origem 0, quando o XML é gerado, então o item tem `ICMSSN101` com `orig` 0, `CSOSN` 101, `pCredSN` 1.2500 e `vCredICMSSN` 1.25, o `infCpl` tem a frase do crédito com R$ 1,25 e 1,25%, e o XML valida no XSD.
- **CA10 (R12)** — Dado produtos com CSOSN 103, 300 e 400 e origem 2, quando o XML é gerado, então cada item tem `ICMSSN102` com `orig` 2 e o CSOSN do produto, e valida no XSD.
- **CA11 (R15)** — Dado um emitente CRT 1 sem `pCredSN` e um item 101, quando se revisa, então é recusado com a mensagem de R15 e nada é reservado.
- **CA12 (R16, R17)** — Dado um emitente CRT 3, um destinatário de SP e um item de R$ 100,00 com CST 00 e alíquota 18%, quando o XML é gerado, então o item tem `ICMS00` com `modBC` 3, `vBC` 100.00, `pICMS` 18.0000 e `vICMS` 18.00, o `ICMSTot` tem `vBC` 100.00 e `vICMS` 18.00, o `vNF` é 100.00, o `emit` tem CRT 3, o `infCpl` não tem a menção do Simples, e o XML valida no XSD.
- **CA13 (R16)** — Dado o item de CA12 com destinatário de MG, então `pICMS` é 12.0000; com destinatário da BA, 7.0000; com origem 1 e destinatário da BA, 4.0000.
- **CA14 (R17)** — Dado um item de R$ 100,00 com CST 20, redução de 33,33% e alíquota 18%, então `ICMS20` tem `pRedBC` 33.3300, `vBC` 66.67 e `vICMS` 12.00; com CST 51, alíquota 18% e `pDif` 33,3333%, `ICMS51` tem `vICMSOp` 18.00, `vICMSDif` 6.00 e `vICMS` 12.00; com CST 40, `ICMS40` só com `orig` e `CST`, e o item fica fora do `vBC` do `ICMSTot`; com CST 90 sem alíquota, `ICMS90` só com `orig` e `CST`. Todos validam no XSD.
- **CA15 (R5)** — Dado um item com `cBenef` `SEM CBENEF`, quando o XML é gerado, então o `prod` tem `<cBenef>SEM CBENEF</cBenef>` na posição do XSD e valida; sem `cBenef`, a tag não aparece.
- **CA16 (R18, R19)** — Dado um emitente CRT 3 em Homologação e o item de CA12, quando o XML é gerado, então `IBSCBS` tem CST 000, `cClassTrib` 000001 e `gIBSCBS` com `vBC` 82.00 (100,00 − 18,00) e as alíquotas fixas de 2027; com CST 200 e `pRedAliq` 60%, cada grupo tem `gRed` com `pRedAliq` 60.0000 e `pAliqEfet` = alíquota × 0,4; com CST 410, só `CST` e `cClassTrib`, e o item fica fora do `vBCIBSCBS`. Todos validam no XSD.
- **CA17 (R18)** — Dado um emitente CRT 1 e um produto com IBS/CBS 200, quando a nota é revisada, então é recusada com o número da linha; com 410, sai sem `gTribSN` no item e fora dos totais do `gTribSN`.
- **CA18 (R13)** — Dado um emitente CRT 2 ou CRT 4, quando se revisa, confirma ou reenvia, então é recusado com a mensagem de R13 e nada é reservado.
- **CA18a (R13)** — Dado o formulário do emitente, quando o CRT escolhido é 2 ou 4, então o formulário mostra o aviso de R13 junto do campo e salva; com CRT 1 ou 3, não mostra o aviso.
- **CA19 (R14)** — Dado um emitente CRT 3 em Produção, quando a nota tem `dhEmi` em 31/12/2026 23:59:59 de Brasília, então é recusada com a mensagem de R14; com 01/01/2027 00:00:00, é aceita; em Homologação, em 13/12/2026, é aceita.
- **CA20 (R20)** — Dado um emitente CRT 3, um destinatário de MG com `indIEDest` 9 e consumidor final, quando se revisa, confirma ou reenvia, então é recusado com a mensagem de R20 e nada é assinado nem reservado; com `indIEDest` 1, é aceito; com destinatário de SP, é aceito; com CRT 1, é aceito.
- **CA21 (R21)** — Dado a nota de CA12, quando é revisada, então o item mostra "CFOP 5102", "CST 00" e "ICMS 18%: R$ 18,00", e o resumo mostra base R$ 100,00 e ICMS R$ 18,00, sem o texto fixo de CSOSN 102.
- **CA22 (R22)** — Dado o `procNFe` da nota de CA12 e o de CA9, quando o DANFE é gerado, então o item de CA12 mostra CST 000, CFOP 5102, base 100,00, alíquota 18,00 e ICMS 18,00, o quadro mostra base 100,00 e ICMS 18,00; o de CA9 mostra CSOSN 0101; o DANFE de uma nota de antes desta spec continua igual.
- **CA23 (R11, invariante)** — Dado uma nota rejeitada com o CFOP da linha trocado, quando é reenviada, então o reenvio usa o CFOP guardado no formulário, mesmo que o produto tenha mudado de CFOP depois.
- **CA24** *manual* — Dado emitentes de teste CRT 1 e CRT 3 em Homologação, quando a pessoa responsável segue o roteiro (R23), então a SEFAZ-SP autoriza (cStat 100) as notas com CSOSN 101 e 300, CST 00, 20 e 40, a nota para fora de SP e os itens com IBS/CBS 200 e 410; e anota o `cStat` da nota do Simples para consumidor final não contribuinte de outra UF (R20).

## Casos de borda e erros
- **Produto editado entre a revisão e a confirmação:** como hoje, a confirmação lê o cadastro de novo; o CFOP trocado na linha continua o da linha.
- **Mesmo produto em duas notas com destinos diferentes:** cada nota escolhe o CFOP pelo próprio destinatário.
- **Destinatário editado de SP para outra UF depois de uma nota rejeitada:** o reenvio usa o destinatário atual (como hoje); se o CFOP guardado não casa mais com o `idDest`, a linha é recusada com o número dela.
- **Valores no limite:** `vProd` máximo × alíquota máxima (100%) não estoura; percentuais com 4 casas não usam ponto flutuante (`_e4`, como hoje).
- **Arredondamento:** base, ICMS, crédito e diferimento são arredondados meio para cima por item; os totais são a soma dos itens (nunca o percentual sobre o total).
- **Redução de base de 100%:** `vBC` e `vICMS` 0.00; aceito, porque a redução vai de 0 a 100.
- **Alíquota interna 0 com CST 00:** aceita, sai `vICMS` 0.00.
- **Emitente CRT 3 sem produto com CST:** nenhuma nota sai até completar os produtos (R8); a tela Produtos não acusa a falta (ver Questões em aberto).
- **Virada de 31/12/2026 para 01/01/2027 durante a revisão (CRT 3, Produção):** a regra é conferida de novo na confirmação, com o `dhEmi` da nota (como na spec 0012).

## Invariantes (o que não pode mudar)
- Nota do Simples (CRT 1) para destinatário de SP com produto nos valores padrão (R9): XML, revisão e DANFE iguais aos de hoje, byte a byte para as mesmas entradas — exceto o texto fixo da revisão (R21).
- Notas já gravadas não mudam. Exportação, pasta das notas e DANFE de notas antigas usam o `procNFe` guardado.
- A validação acontece antes de reservar o número, e a nota é gravada antes do envio ([ADR 0009](../../adr/0009-notes-in-db-and-app-idempotency.md)).
- Regras de IBS/CBS por ambiente e data da spec 0012 para o Simples; barreira de 01/01/2029 em Produção.
- XML só pelo gerador de `nfe-xml`. `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).
- Migrações existentes não são editadas; colunas novas entram por migração nova, só aditiva.
- A CLI `nfe-poc` não muda com o `[ibs_cbs]` padrão (000/000001) nem sem ele.

## Restrições
- **Produção:** o agente não emite em Produção nem roda os roteiros. A primeira nota do Regime Normal em Produção é da pessoa responsável, a partir de 01/01/2027.
- **Precisão:** percentuais em décimos de milésimo (`_e4`) e valores em centavos; nada de ponto flutuante em valor fiscal.
- **Fiscal:** cada grupo novo do XML (`ICMSSN101`, `ICMS00`, `ICMS20`, `ICMS40`, `ICMS51`, `ICMS90`, `gRed`, `cBenef`) tem teste de XSD com `xmllint` sobre o PL_010h versionado.
- **Conteúdo fiscal é da contabilidade:** o app confere forma e coerência (dígitos, prefixos, CST × campos), não se o CST, o CFOP ou o `cClassTrib` são os certos para o produto.

## Questões em aberto
- [ ] **"Se for fora do estado muda o CST":** a spec assume que só o CFOP muda para fora de SP (dois CFOPs no produto) e que o CST/CSOSN é o mesmo nos dois destinos. Se o CST também precisa mudar, o produto ganha um segundo CST/CSOSN para fora de SP.
- [ ] **Alíquotas do IBS/CBS do regime regular em 2027 (R19):** a spec 0012 cita CBS de 10,4% e IBS 0,05% + 0,05%. Confirmar os números na fonte oficial (Resolução do Senado, LC 214/2025) antes de fixá-los.
- [ ] **Base do IBS/CBS sem o ICMS (R19):** a spec assume `vBC` = `vProd` − `vICMS` (exclusão do ICMS da base na transição, LC 214/2025, e regra de validação da NT 2025.002). Confirmar na NT e com a contabilidade.
- [ ] **`vNF` no Regime Normal em 2027:** a spec mantém `vNF` = soma dos `vProd`. Confirmar se alguma regra da NT 2025.002 passa a somar IBS/CBS ao total em 2027.
- [ ] **CST 200 do IBS/CBS no Simples (`gTribSN`):** a spec recusa (R18) porque não está claro como a redução entra no `gTribSN`. Confirmar na NT 2026.005.
- [ ] **Rejeição 694 no Simples:** confirmar se a SEFAZ-SP exige `ICMSUFDest` de emitente CRT 1 em venda a não contribuinte de outra UF. Resolve-se no passo do roteiro de homologação (R23, CA24); se exigir, R20 passa a valer também para CRT 1.
- [ ] **`cBenef` em SP:** conferir com a contabilidade se a SEFAZ-SP aceita/rejeita `cBenef` e se `SEM CBENEF` é o valor certo para os CST de R5 quando não há benefício.
- [x] **Tributação no produto × perfis de tributação:** a análise de requisitos recomendava perfis reaproveitáveis. Registrado no [ADR 0013](../../adr/0013-taxation-on-the-product.md): tributação no produto.
- [ ] **Aviso na tela Produtos** de produtos incompletos para o CRT atual (R8): fica de fora; pode virar spec pequena depois.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-13 | Status → aprovada, com R13 (aviso no cadastro do emitente) e R20 (recusa só no CRT 3, passo do Simples no roteiro) revistos | Aprovação da pessoa responsável |
| 2026-12-13 | Link do ADR 0013 nos ADRs relacionados e questão dos perfis de tributação resolvida | `/plan`: decisão registrada no ADR |
| 2026-12-13 | Status → implementada. Em R16, o DF entra na lista de 7%: a lista não traz a sigla, mas a nota "DF incluso no Centro-Oeste" e a Resolução do Senado 22/1989 o incluem. As questões em aberto continuam abertas e são conferidas no roteiro (CA24) | `/implement`: T1–T12 |
| 2026-12-13 | CLI: o `cst` e o `c_class_trib` do `[ibs_cbs]` passam pelos tipos de R6. Só 000, 200 e 410 são aceitos, e o `cClassTrib` tem de começar pelo CST. O 200 é recusado, porque a CLI não tem a redução da alíquota, e o 410 sai sem o `gIBSCBS`. Com o padrão (000/000001) ou sem a seção, o XML é o mesmo | `/review`: o item da NF-e passou a levar a classificação do IBS/CBS tipada, e manter o texto livre na CLI exigiria desfazer esse tipo no gerador |
