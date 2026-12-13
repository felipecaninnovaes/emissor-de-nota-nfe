# 0007 — DANFE no leiaute do MOC

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-09
- **ADRs relacionados:** —

## Contexto e problema
O DANFE que a CLI e o app geram (`nfe-pdf`) é um "DANFE simples", como diz o próprio módulo ([danfe.rs](../../../crates/nfe-pdf/src/danfe.rs)). Ele tem o cabeçalho com a chave e o código de barras, o destinatário resumido, quatro totais e oito colunas de item. Faltam quadros que o Manual de Orientação do Contribuinte (MOC, Anexo II) exige: canhoto, transportador e volumes, cálculo do imposto completo, colunas fiscais dos itens e dados adicionais. Os valores também saem crus do XML (`150.00`, data ISO, CNPJ sem máscara).

Quem sofre é o destinatário que recebe a mercadoria: o DANFE acompanha o transporte e serve de comprovante de entrega (canhoto), e um DANFE fora do leiaute é motivo de recusa na portaria e de questionamento na fiscalização de trânsito. Esta fatia cumpre RF-DAN-01 e RF-DAN-03 (no que se aplica ao que o app emite hoje) e parte de RF-DAN-02 da [análise de requisitos](../../analise-de-requisitos.md).

A menção obrigatória do Simples Nacional nasce no XML (`infAdic/infCpl`), e o DANFE só a imprime: o DANFE nunca mostra o que não está no XML autorizado.

## Objetivos
- DANFE retrato com todos os quadros do MOC e da NT 2026.010 (DANFE da Reforma Tributária) que se aplicam à NF-e que o app emite, preenchidos a partir do `procNFe`.
- Valores, documentos e datas no formato do MOC.
- NF-e de emitente do Simples Nacional sai com a menção legal em `infCpl`.

## Fora de escopo
- Fatura e duplicatas (o XML não gera `cobr`), o quadro do ISSQN e o QR Code (a NT 2026.010 os deixa facultativos ou condicionados, e o QR Code do modelo 55 depende de NT futura).
- Marca e dados de contingência (spec da contingência).
- DANFE paisagem, logotipo do emitente (F2) e DANFE simplificado (NT 2026.002).
- Campo de informações complementares digitado pelo usuário na emissão (outra spec).
- Cálculo do valor aproximado dos tributos (Lei 12.741, `vTotTrib`, tabela IBPT).
- Qualquer mudança de cálculo, de numeração, de transporte (`modFrete` continua 9) ou de envio.
- Reemitir ou alterar notas já autorizadas.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Canhoto** só na 1ª folha, no topo, separado por linha tracejada: "RECEBEMOS DE <razão social do emitente> OS PRODUTOS/SERVIÇOS CONSTANTES DA NOTA FISCAL ELETRÔNICA INDICADA AO LADO", "DATA DE RECEBIMENTO", "IDENTIFICAÇÃO E ASSINATURA DO RECEBEDOR" e o quadro "NF-e" com número e série. | obrigatório |
| R2 | **Identificação do emitente e da NF-e:** razão social, endereço completo (logradouro, número, complemento, bairro, município, UF, CEP e telefone, quando houver); quadro "0 - ENTRADA / 1 - SAÍDA" com o dígito de `tpNF` (não mais fixo em "1 - Saída"); natureza da operação; protocolo com data e hora; inscrição estadual, código do regime tributário (`CRT` com a descrição, ex.: "1 - SIMPLES NACIONAL"), inscrição estadual do substituto tributário (`IEST`, vazio quando não houver), CNPJ e o campo reservado "TIPO DE REGIME DE APURAÇÃO DO IBS E DA CBS", sempre vazio (NT 2026.010, 4.2). | obrigatório |
| R3 | **Destinatário/remetente:** nome, CNPJ/CPF, data de emissão, endereço, bairro, CEP, município, UF, telefone, inscrição estadual, data de saída/entrada e hora de saída (de `dhSaiEnt`; vazios quando o XML não tiver). | obrigatório |
| R4 | **Totais, nos três blocos da NT 2026.010:** "TOTAL DOS PRODUTOS E TOTAL DA NOTA" (produtos, frete, seguro, desconto, outras despesas e total da nota); "TOTAL DO ICMS / IPI" (base e valor do ICMS, base e valor do ICMS-ST, IPI, FCP e FCP retido por ST, e os condicionados DIFAL, FCP na UF de destino e ICMS monofásico); "TOTAL DO IBS / CBS / IS" (CBS, IBS UF, IBS Município, Imposto Seletivo e os condicionados IBS/CBS monofásicos). Lidos de `ICMSTot`, `IBSCBSTot` e `ISTot`. Campo sem tag no XML fica vazio, sem "0,00" deduzido; campo condicionado sem tag não aparece. | obrigatório |
| R5 | **Transportador/volumes transportados:** modalidade do frete com código e descrição (ex.: "9 - Sem Ocorrência de Transporte"), razão social, código ANTT, placa, UF, CNPJ/CPF, endereço, município, UF, inscrição estadual, quantidade, espécie, marca, numeração, peso bruto e peso líquido, lidos de `transp`; vazios quando o XML não tiver. O quadro aparece sempre. | obrigatório |
| R6 | **Dados dos produtos/serviços, na disposição da NT 2026.010:** descrição (com o código à frente, a informação adicional do item, NCM e cClassTrib abaixo), CST/CSOSN (origem + CST ou CSOSN, ex.: "CSOSN 0102") e CFOP, quantidade e unidade, valor unitário, valor total, bases de cálculo (ICMS, IBS/CBS, IS, IPI), alíquotas e valores dos tributos (ICMS/CBS, IBS UF/IPI, IBS Município/IS). Com `gRed`, a alíquota impressa é a efetiva (`pAliqEfet`). O tributo sem tag no item fica com o rótulo e o valor vazio, sem "0,00" deduzido (como no modelo da NT). As folhas de continuação, a quebra de linha sem corte e "Folha X/Y" da spec 0004 continuam valendo. | obrigatório |
| R7 | **Dados adicionais:** "INFORMAÇÕES COMPLEMENTARES" com o `infCpl` e "RESERVADO AO FISCO" com o `infAdFisco`, na 1ª folha, depois dos itens. O texto quebra em linhas e nunca é cortado: o que não couber continua num quadro "DADOS ADICIONAIS (continuação)" na folha seguinte. | obrigatório |
| R8 | **IBS/CBS (NT 2026.010 v1.00, em produção desde 01/12/2026):** totais no bloco "TOTAL DO IBS / CBS / IS" (R4) e, por item, cClassTrib, base, alíquotas e valores de IBS UF, IBS Município e CBS (R6); o CRT no quadro do emitente (R2). | obrigatório |
| R9 | **Formato:** valores com vírgula decimal e ponto de milhar ("1.234,56"); quantidade e valor unitário com as casas do XML (até 4); alíquotas com as casas do XML, sem zeros à direita depois da 2ª ("0,10%"); número "000.000.123" e série "001"; telefone "(00) 0000-0000"; CNPJ "00.000.000/0000-00" (com letras no alfanumérico), CPF "000.000.000-00", CEP "00000-000"; datas "dd/mm/aaaa" e horas "hh:mm:ss" no fuso do XML. | obrigatório |
| R10 | **Menção do Simples Nacional no XML:** a NF-e de emitente com CRT 1 sai com `infAdic/infCpl` contendo a menção legal "DOCUMENTO EMITIDO POR ME OU EPP OPTANTE PELO SIMPLES NACIONAL; NÃO GERA DIREITO A CRÉDITO FISCAL DE IPI", na posição do XSD. Vale para o app e para a CLI (`nfe-xml` é compartilhado). | obrigatório |
| R11 | **O DANFE só imprime o XML:** nenhum campo do DANFE é deduzido fora do `procNFe` (a nota antiga sem `infCpl` sai com o quadro de informações complementares vazio). Exceções que já existem: a marca "CANCELADA", decidida por quem gera, e a marca "SEM VALOR FISCAL", de `tpAmb`. | obrigatório |
| R12 | **Documentação:** passo de revisão visual no [roteiro do app](../../roteiro-app-homologacao-sp.md) (exportar o DANFE de uma nota com 1 item e de uma com itens suficientes para 3 folhas e conferir quadro a quadro contra o MOC e o modelo retrato da NT 2026.010), `docs/architecture.md` (DANFE no leiaute do MOC e da NT 2026.010, `infCpl`) e `CHANGELOG.md` `[Unreleased]`. | obrigatório |

## Critérios de aceite
- **CA1 (R1)** — Dado um `procNFe` autorizado com 3 folhas, quando o DANFE é gerado, então a 1ª folha tem o canhoto com a razão social do emitente, "DATA DE RECEBIMENTO", "IDENTIFICAÇÃO E ASSINATURA DO RECEBEDOR", o número e a série, e a 2ª e a 3ª folhas não têm canhoto.
- **CA2 (R2)** — Dado um `procNFe` com `tpNF` 1, quando o DANFE é gerado, então o quadro de tipo mostra "1"; dado o mesmo XML com `tpNF` 0 (fixture), então mostra "0". O cabeçalho tem o endereço completo do emitente, IE, "1 - SIMPLES NACIONAL", CNPJ formatado, o campo de IE do substituto vazio e o campo do regime de apuração do IBS/CBS vazio.
- **CA3 (R3, R9)** — Dado um destinatário com CNPJ, IE, telefone e endereço completo, quando o DANFE é gerado, então cada campo do quadro sai no seu rótulo, com CNPJ e CEP formatados e a data de emissão em "dd/mm/aaaa"; dado um destinatário com CPF e sem IE nem telefone, então o CPF sai formatado e os outros campos ficam vazios.
- **CA4 (R4, R9)** — Dado um `procNFe` do app (CSOSN 102, sem frete), quando o DANFE é gerado, então os três blocos de totais têm os campos do R4 com os valores do XML formatados ("0,00" onde a tag traz 0.00), o Imposto Seletivo vazio (sem `ISTot`), nenhum campo condicionado (DIFAL, FCP na UF de destino, monofásicos) e o total da nota igual a `vNF` formatado (ex.: "1.234,56").
- **CA5 (R5)** — Dado um `procNFe` com `modFrete` 9 e sem transportador, quando o DANFE é gerado, então o quadro de transporte aparece com "9 - Sem Ocorrência de Transporte" e os demais campos vazios; dado um fixture com `transporta` e `vol`, então razão social, CNPJ, quantidade, espécie e pesos saem nos seus campos.
- **CA6 (R6)** — Dado um item com origem 0 e CSOSN 102, quando o DANFE é gerado, então a linha tem "CSOSN 0102" e "CFOP 5102", "NCM" e "cClassTrib" abaixo da descrição, a base, as alíquotas e os valores de IBS UF, IBS Município e CBS do XML, e os rótulos de ICMS, IPI e IS com o valor vazio (sem tag no item); dado um fixture com `gRed`, então a alíquota impressa é a `pAliqEfet`; com 990 itens, todos aparecem em ordem e "Folha X/Y" continua certo.
- **CA7 (R7)** — Dado um `infCpl` curto, quando o DANFE é gerado, então o texto está em "INFORMAÇÕES COMPLEMENTARES" na 1ª folha; dado um `infCpl` de 5.000 caracteres, então o texto inteiro aparece, sem corte, continuando em "DADOS ADICIONAIS (continuação)" na folha seguinte, e o total de folhas conta essa continuação.
- **CA8 (R8)** — Dado um `procNFe` com `IBSCBSTot`, quando o DANFE é gerado, então "VALOR DA CBS", "VALOR DO IBS UF" e "VALOR DO IBS MUNICÍPIO" saem formatados no bloco "TOTAL DO IBS / CBS / IS", e cada item mostra os seus valores de IBS UF, IBS Município e CBS.
- **CA9 (R10)** — Dado uma NF-e montada pelo `nfe-xml` com CRT 1, quando o XML é gerado, então tem `infAdic/infCpl` com a menção do Simples Nacional, e o XML assinado passa no XSD oficial (`xmllint`, `just test-xml`).
- **CA10 (R11)** — Dado um `procNFe` sem `infAdic` (nota autorizada antes desta mudança), quando o DANFE é gerado, então o PDF sai sem erro e o quadro de informações complementares fica vazio, sem a menção.
- **CA11 (R9)** — Dado o CNPJ alfanumérico de teste, quando o DANFE é gerado, então ele sai com a máscara "XX.XXX.XXX/XXXX-XX" e o código de barras continua o da spec 0001.
- **CA12 (R11)** — Dado uma nota cancelada em homologação com 3 folhas, quando o DANFE é exportado, então todas as folhas continuam com "CANCELADA" e "SEM VALOR FISCAL" e a 1ª tem o canhoto.
- **CA13 (R1–R9, R12)** — Dado o roteiro manual, quando o usuário exporta o DANFE de uma nota com 1 item e de uma com 3 folhas na homologação da SEFAZ-SP, então confere quadro a quadro contra o MOC e o modelo retrato da NT 2026.010 e registra o resultado no roteiro. O usuário executa.

## Casos de borda e erros
- Campo ausente no XML: sai vazio, nunca "0,00" deduzido nem "erro"; campo condicionado ausente não aparece; o PDF é gerado.
- Texto longo em qualquer campo de uma linha (razão social, endereço, natureza): quebra ou reduz a fonte dentro do quadro, sem invadir o vizinho nem cortar caracteres.
- `infCpl` maior que o quadro: continua na folha seguinte (R7); pode criar uma folha só de dados adicionais.
- Nota com 1 item e `infCpl` curto: uma folha só, com todos os quadros.
- Item exatamente no fim da folha (spec 0004) continua valendo com o novo espaço dos quadros.
- `procNFe` sem `protNFe`, denegado ou rejeitado: os mesmos erros de hoje (`ErroPdf`).
- Fontes do sistema ausentes: o mesmo erro de hoje (`ErroFonte`).

## Invariantes (o que não pode mudar)
- `nfe_pdf::gerar_danfe` e `gerar_danfe_cancelada` continuam recebendo o `procNFe` e as fontes e devolvendo os bytes do PDF; a CLI e a exportação do app não mudam de chamada.
- O DANFE lê só o `procNFe`: sem certificado, rede nem banco.
- Código de barras CODE-128 da chave como na spec 0001 (subconjuntos C e B, módulo acima de 0,19 mm).
- Marcas "SEM VALOR FISCAL" e "CANCELADA" em todas as folhas; nota denegada continua sem DANFE.
- Exportação com `create_new`, sem sobrescrever; nomes de arquivo iguais.
- O XML só muda pela inclusão de `infAdic/infCpl` (R10): cálculo, chave, assinatura e demais grupos ficam iguais; tudo pelo gerador de `escrita.rs`, sem `format!`.
- Nenhuma dependência nova sem justificativa no PR (o PDF continua no `krilla`).

## Restrições
- Leiaute: MOC 7.0, Anexo II (DANFE retrato A4), e NT 2026.010 v1.00 (modelo de referência retrato), por aproximação: mesma ordem, rótulos e agrupamento, rótulo com 5,5 pt ou mais e valor com 7 pt ou mais (nas células do quadro de produtos, 6 pt, como no modelo, para o par de tributos caber numa linha). Acabamento do modelo: cada quadro com moldura e o título em negrito e caixa alta dentro, linhas de campos ocupando a largura toda e, nos itens, rótulo e valor ligados por pontilhado. O PDF da NT fica em `docs/referencias/`, fora do git.
- 990 itens geram o PDF em tempo aceitável (hoje o teste de várias folhas roda em segundos; não piorar a ordem de grandeza).
- Sem dados do destinatário em logs ou auditoria (a exportação já registra só série, número, chave e `cStat`).

## Questões em aberto
- [x] **NT 2026.010:** v1.00, em produção desde 01/12/2026 e sem fase de teste. O DANFE segue a NT inteira: totais em três blocos, colunas de IBS/CBS por item e CRT no emitente (R2, R4, R6, R8). O detalhe está no [plano](plan.md#leiaute-da-nt-2026010).
- [x] **Texto da menção do Simples Nacional:** "DOCUMENTO EMITIDO POR ME OU EPP OPTANTE PELO SIMPLES NACIONAL; NÃO GERA DIREITO A CRÉDITO FISCAL DE IPI" (Resolução CGSN 140/2018, art. 59, § 4º, II, "a" e "b"). A frase de crédito de ICMS (art. 60) não se aplica ao CSOSN 102. O texto foi conferido só em fonte secundária, e o roteiro tem um passo para conferi-lo no texto consolidado.
- [x] **Medidas do MOC:** por aproximação (ver Restrições).

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-09 | Criação | Entrevista após comparar o DANFE simples com o MOC |
| 2026-12-09 | R1 (texto do canhoto), R2 (CRT e campo reservado do regime do IBS/CBS), R4 (três blocos de totais; sai o valor aproximado dos tributos, que o modelo não tem; campo sem tag fica vazio em vez de "0,00"), R6 (colunas agrupadas, código na descrição), R8 (resolvido), R9 (alíquota, número, série e telefone), R10 (texto da menção), R12 e CA13 (conferência contra a NT), CA2, CA4, CA6, CA8, Casos de borda, Objetivos, Fora de escopo, Restrições e as três questões em aberto | `/plan`: leitura da NT 2026.010 v1.00, em produção desde 01/12/2026; a NT proíbe imprimir informação deduzida e não tem `vTotTrib` nem coluna de código no modelo |
| 2026-12-09 | R6 e CA6 (tributo sem tag no item: rótulo fica, valor vazio), Restrições (acabamento do modelo e 6 pt nas células dos itens) | Comparação do DANFE gerado com o modelo da NT e com o DANFE do portal do Sebrae-SP: faltavam molduras com título, as linhas de campos tinham buracos e os itens não tinham o pontilhado do modelo |
| 2026-12-13 | Status → implementada | Entregue no PR #21, em 10/12/2026; o status tinha ficado como aprovada |
