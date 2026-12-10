# 0007 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Questões em aberto da spec, resolvidas
1. **NT 2026.010.** Está em produção desde 01/12/2026, sem fase de teste. A NT reorganiza o DANFE retrato:
   - o "Cálculo do imposto" se divide em três blocos: "Total dos produtos e total da nota", "Total do ICMS / IPI" e "Total do IBS / CBS / IS";
   - o quadro de produtos agrupa, por item, bases, alíquotas e valores de ICMS, IBS UF, IBS Município, CBS, IS e IPI; NCM e cClassTrib descem para baixo da descrição;
   - o quadro do emitente mostra o CRT e um campo reservado, sem conteúdo, para o regime de apuração do IBS/CBS;
   - campo ausente no XML não é preenchido.

   **Decisão:** seguir a NT inteira, que já incorpora o MOC. O detalhe, conferido no PDF oficial no T0, está em [Leiaute da NT 2026.010](#leiaute-da-nt-2026010).
2. **Menção do Simples Nacional.** O texto é `DOCUMENTO EMITIDO POR ME OU EPP OPTANTE PELO SIMPLES NACIONAL; NÃO GERA DIREITO A CRÉDITO FISCAL DE IPI` (Resolução CGSN 140/2018, art. 59, § 4º, II, "a" e "b"). A frase de crédito de ICMS (art. 60) não entra, porque o CSOSN 102 não dá crédito. O texto foi conferido só em fonte secundária, e o roteiro ganha um passo para conferi-lo no texto consolidado.
3. **Medidas.** Por aproximação: A4 retrato, margens de 1 cm, a mesma ordem, rótulos e agrupamento do modelo, rótulo com 5,5 pt ou mais e valor com 7 pt ou mais. A conferência visual fica no roteiro (CA13).

## Leiaute da NT 2026.010
Fonte: NT 2026.010 v1.00 (outubro de 2026), item 4 e modelo de referência retrato (p. 8). O PDF fica em `docs/referencias/NFe_NT_2026.010_v1_00_DANFE_RTC.pdf`, fora do git. A produção começou em 01/12/2026, sem fase de teste. As fontes secundárias acertaram a estrutura geral e erraram o detalhe dos itens: as bases ficam empilhadas, e as alíquotas e os valores, em pares.

### Regras gerais (item 4.4)
- Campo facultativo ou condicionado cuja informação não existe no XML **não é preenchido**. A faculdade de exibir não autoriza criar, inferir nem imprimir informação ausente do XML.
- **Decisão deste plano** a partir dessa regra:
  - **campo condicionado sem a tag:** o campo sai do quadro, e uma linha de quadro que fica vazia some. São os condicionados de 4.4: vICMSUFDest, vFCPUFDest, qBCMono, vICMSMono, qBCMonoReten, vICMSMonoReten, vIBSMono, vCBSMono, vIBSMonoReten e vCBSMonoReten;
  - **campo comum sem a tag:** a caixa e o rótulo ficam, e o valor sai vazio. Nada vira "0,00" por dedução; o vIS é um exemplo;
  - **tag presente com 0.00:** sai "0,00". Os campos obrigatórios do `ICMSTot` estão sempre no XML (vFCP e vFCPST inclusive).
- **Quadros suprimidos nas notas do app:**
  - fatura/duplicatas: o XML não tem `cobr`;
  - cálculo do ISSQN: não se aplica;
  - QR Code: o XML não tem `qrCode`; o espaço não é reservado.
- **Canhoto:** é facultativo na NT, mas a spec o mantém (R1).

### Quadros da 1ª folha, na ordem do modelo retrato
| Quadro | Campos impressos (rótulo → origem) |
|---|---|
| Canhoto | "RECEBEMOS DE {emit/xNome} OS PRODUTOS/SERVIÇOS CONSTANTES DA NOTA FISCAL ELETRÔNICA INDICADA AO LADO"; "DATA DE RECEBIMENTO"; "IDENTIFICAÇÃO E ASSINATURA DO RECEBEDOR"; caixa "NF-e" com "Nº {nNF}" e "SÉRIE {serie}". Linha tracejada abaixo. |
| Emitente | {xNome}; "{xLgr}, {nro}[ {xCpl}] – {xBairro}"; "{xMun}/{UF} – CEP {CEP}"; "Fone: {fone}" (só com `fone`) |
| DANFE | "DANFE"; "DOCUMENTO AUXILIAR DA NOTA FISCAL ELETRÔNICA"; "0 - ENTRADA 1 - SAÍDA" com a caixa {tpNF}; "Nº {nNF}"; "SÉRIE {serie} FOLHA X/Y" |
| Chave | código de barras; "CHAVE DE ACESSO"; chave em grupos de 4; "Consulte a autenticidade no portal nacional da NF-e www.nfe.fazenda.gov.br/portal ou no site da SEFAZ autorizadora" |
| Natureza e protocolo | NATUREZA DA OPERAÇÃO → natOp; PROTOCOLO DE AUTORIZAÇÃO DE USO → "{nProt} – {dhRecbto dd/mm/aaaa hh:mm:ss}" |
| Inscrições | INSCRIÇÃO ESTADUAL → emit/IE; CÓDIGO DO REGIME TRIBUTÁRIO → "{CRT} - {descrição}" (1 SIMPLES NACIONAL, 2 SIMPLES NACIONAL - EXCESSO DE SUBLIMITE, 3 REGIME NORMAL, 4 SIMPLES NACIONAL - MEI); INSCRIÇÃO ESTADUAL DO SUBSTITUTO TRIBUTÁRIO → emit/IEST; CNPJ / CPF → emit/CNPJ; TIPO DE REGIME DE APURAÇÃO DO IBS E DA CBS → **vazio** (campo reservado) |
| Destinatário / remetente | NOME / RAZÃO SOCIAL, CNPJ / CPF, DATA DE EMISSÃO (dhEmi); ENDEREÇO ("{xLgr}, {nro}[ {xCpl}]"), BAIRRO / DISTRITO, CEP, DATA DE ENTRADA / SAÍDA (dhSaiEnt); MUNICÍPIO, FONE / FAX, UF, INSCRIÇÃO ESTADUAL, HORA DE SAÍDA (dhSaiEnt) |
| Total dos produtos e total da nota | VALOR TOTAL DOS PRODUTOS (vProd), VALOR DO FRETE (vFrete), VALOR DO SEGURO (vSeg), DESCONTO (vDesc), OUTRAS DESPESAS (vOutro), VALOR TOTAL DA NOTA (vNF) |
| Total do ICMS / IPI | BASE DE CÁLCULO DO ICMS (vBC), VALOR DO ICMS (vICMS), BASE DE CÁLCULO DO ICMS ST (vBCST), VALOR DO ICMS ST (vST), VALOR DO IPI (vIPI); VALOR DO FCP (vFCP), VALOR DO FCP RETIDO POR ST (vFCPST); condicionados: VALOR DO DIFAL NA UF DE DESTINO (vICMSUFDest), VALOR DO FCP NA UF DE DESTINO (vFCPUFDest), BC DO ICMS MONOFÁSICO (qBCMono), VALOR DO ICMS MONOFÁSICO (vICMSMono), BC DO ICMS MONOFÁSICO POR RETENÇÃO (qBCMonoReten), VALOR DO ICMS MONOFÁSICO POR RETENÇÃO (vICMSMonoReten) |
| Total do IBS / CBS / IS | VALOR DA CBS (IBSCBSTot/gCBS/vCBS), VALOR DO IBS UF (gIBS/gIBSUF/vIBSUF), VALOR DO IBS MUNICÍPIO (gIBS/gIBSMun/vIBSMun), VALOR DO IMPOSTO SELETIVO (ISTot/vIS); condicionados: VALOR DO IBS MONOFÁSICO (gMono/vIBSMono), VALOR DA CBS MONOFÁSICA (gMono/vCBSMono), VALOR DO IBS MONOFÁSICO POR RETENÇÃO (gMono/vIBSMonoReten), VALOR DA CBS MONOFÁSICA POR RETENÇÃO (gMono/vCBSMonoReten) |
| Transportador / volumes transportados | RAZÃO SOCIAL (transporta/xNome), FRETE POR CONTA ("{modFrete} - {descrição}": 0 Remetente, 1 Destinatário, 2 Terceiros, 3 Próprio por conta do Remetente, 4 Próprio por conta do Destinatário, 9 Sem Ocorrência de Transporte), CÓDIGO ANTT (veicTransp/RNTC), PLACA DO VEÍCULO (veicTransp/placa), UF (veicTransp/UF), CNPJ / CPF (transporta); ENDEREÇO (xEnder), MUNICÍPIO (xMun), UF (transporta/UF), INSCRIÇÃO ESTADUAL (transporta/IE); QUANTIDADE (vol/qVol), ESPÉCIE (esp), MARCA (marca), NUMERAÇÃO (nVol), PESO BRUTO (pesoB, "{n} kg"), PESO LÍQUIDO (pesoL, "{n} kg"). Pelo R5, o quadro aparece sempre com as três linhas. |
| Dados dos produtos / serviços | ver abaixo |
| Dados adicionais | INFORMAÇÕES COMPLEMENTARES (infAdic/infCpl), RESERVADO AO FISCO (infAdic/infAdFisco) |

### Colunas do quadro de produtos (8 colunas; cada célula empilha linhas)
| Coluna | Linhas da célula |
|---|---|
| DESCRIÇÃO DO PRODUTO / SERVIÇO | "{cProd} - {xProd}"; {infAdProd} (se houver); "NCM {NCM} cClassTrib {cClassTrib}" |
| CST / CFOP | "CST {orig}{CST}" ou "CSOSN {orig}{CSOSN}" (ex.: "CSOSN 0102"); "CFOP {CFOP}" |
| QTD / UN | {qCom}; {uCom} |
| VLR UNIT | {vUnCom} |
| VLR TOTAL | {vProd} |
| BASES DE CÁLCULO | "ICMS {vBC}"; "IBS / CBS {gIBSCBS/vBC}"; "IS {IS/vBCIS}"; "IPI {IPITrib/vBC}" |
| ALÍQUOTAS | "ICMS {pICMS}% / CBS {pCBS}%"; "IBS UF {pIBSUF}% / IPI {pIPI}%"; "IBS MUN {pIBSMun}% / IS {pIS}%" |
| VALOR DOS TRIBUTOS | "ICMS {vICMS} / CBS {vCBS}"; "IBS UF {vIBSUF} / IPI {vIPI}"; "IBS MUN {vIBSMun} / IS {vIS}" |

- **Alíquota efetiva:** com `gIBSUF/gRed`, `gIBSMun/gRed` ou `gCBS/gRed`, imprime-se o `pAliqEfet` do grupo, e não o pIBSUF, o pIBSMun ou o pCBS. O IS usa sempre o pIS.
- **Tributo sem tag no item** (ICMS, IPI ou IS na nota do Simples): o rótulo fica e o valor sai vazio, como no modelo, sem deduzir "0,00" (revisto depois do `/implement`; antes a parte não era impressa). Na nota do app, a célula de alíquotas tem "ICMS / CBS 0,90%", "IBS UF 0,10% / IPI" e "IBS MUN 0,00% / IS".
- **Acabamento do modelo** (revisto depois do `/implement`, comparando com o modelo da NT e com o DANFE do portal do Sebrae-SP): cada quadro tem moldura e o título em negrito dentro; natureza e inscrições continuam a moldura do cabeçalho; as linhas de campos são esticadas para ocupar a largura toda; nos itens, rótulo e valor ligados por pontilhado (`Linha::Pontilhado`), o par que não cabe vira duas linhas, células em 6 pt como no modelo; os dados adicionais vêm logo abaixo dos itens na 1ª folha.
- **Código do produto:** o modelo da NT não tem coluna de código, e o MOC exige o código. Ele vai no início da descrição.
- **Formato das alíquotas:** as casas do XML, sem zeros à direita depois da 2ª casa ("0.1000" → "0,10%"; "17.1234" → "17,1234%").
- **Folhas de continuação:** a NT não muda. Seguem o cabeçalho de hoje (emitente, DANFE, chave) e o corpo de continuação.

## Abordagem

**1. `nfe-xml`: `infAdic/infCpl`** (`crates/nfe-xml/src/nfe.rs`)
- Nova `const MENCAO_SIMPLES_NACIONAL`. Em `gerar_nfe`, o grupo `infAdic` com `infCpl` entra entre `pag` (`:651`) e `infRespTec` (`:653`), na ordem do XSD (`xsd/nfe-v4.00/leiauteNFe_v4.00.xsd:6220`). Sai sempre, porque o `nfe-xml` só emite CRT 1 (`:487`), e é escrito pelo `escrita.rs`.
- A fixture `tests/fixtures/nfe-fase0.xml` não muda. O `xml_da_fase_0_nao_muda` passa a conferir duas coisas: que o XML novo sem o trecho `<infAdic>…</infAdic>` é igual à fixture byte a byte, e que o trecho fica entre `</pag>` e `<infRespTec>`. Assim o teste prova a invariante "o XML só muda pelo `infAdic`".

**2. `nfe-pdf`: `formato.rs`** (novo, só com funções puras)
- `valor("1234.56")` → `"1.234,56"`. `decimal` mantém as casas do XML (até 4), com vírgula e ponto de milhar. Valor vazio sai `""`.
- `cnpj` (aceita letras, por causa do alfanumérico), `cpf`, `cep` e `fone` (10 ou 11 dígitos) só aplicam a máscara quando o tamanho está certo; fora dele, o valor sai cru.
- `aliquota("0.1000")` → `"0,10%"`: as casas do XML, sem zeros à direita depois da 2ª. `numero_nf("123")` → `"000.000.123"`; `serie("1")` → `"001"`.
- `data` e `hora` fatiam o ISO do XML (`2026-12-01T10:00:00-03:00` → `01/12/2026` e `10:00:00`), no fuso do próprio XML. Não usam `chrono` nem dependência nova.

**3. `nfe-pdf`: `leitura.rs`** (recebe `ler`, `DadosDanfe`, `ItemDanfe` e os helpers `e`, `achar` e `texto`, que hoje estão em `danfe.rs:45-203`)
- `DadosDanfe` guarda os valores crus do XML, e a formatação acontece no desenho (R11). Entram:
  - emitente: endereço em partes (com `xCpl` e `fone`), `IEST` e `CRT`;
  - `ide`: `tpNF` e `dhSaiEnt`;
  - `dest`: CNPJ ou CPF, IE, fone e endereço em partes;
  - totais: os campos de `ICMSTot` dos dois primeiros blocos (com os condicionados como `Option`, para distinguir tag ausente de tag com 0.00), o `IBSCBSTot` (vCBS, vIBSUF, vIBSMun e o `gMono`) e o `ISTot/vIS`;
  - `transp`: `modFrete`, `transporta`, `veicTransp` e `vol`;
  - `infAdic`: `infCpl` e `infAdFisco`.
- `ItemDanfe` ganha:
  - CST/CSOSN, como `orig` + `CST`/`CSOSN` de qualquer grupo `ICMS*`;
  - vBC, pICMS e vICMS; pIPI e vIPI;
  - `infAdProd`, cClassTrib e a vBC do IBS/CBS;
  - pIBSUF, vIBSUF, pIBSMun, vIBSMun, pCBS e vCBS, com o `pAliqEfet` do `gRed` de cada grupo quando houver;
  - vBCIS, pIS e vIS.

  Elemento ausente sai `""`. Os erros não mudam (`ErroPdf::Campo`, `NaoAutorizada`).

**4. `nfe-pdf`: quadros e paginação** (`danfe.rs`)
- **1ª folha**, de cima para baixo:
  1. canhoto, separado por linha tracejada;
  2. cabeçalho: emitente completo com CRT; quadro DANFE com `tpNF`, número, série e folha; chave e código de barras;
  3. natureza da operação e protocolo;
  4. IE, CRT, IE do substituto, CNPJ e o campo reservado do regime do IBS/CBS;
  5. destinatário;
  6. os três blocos de totais da NT. As linhas de campos condicionados sem tag somem, então a altura do quadro varia, e o início dos itens na 1ª folha é calculado, não fixo;
  7. transportador e volumes;
  8. produtos;
  9. no rodapé, dados adicionais (informações complementares e reservado ao fisco), com altura fixa.
- **Folhas seguintes:** cabeçalho e corpo de continuação. As marcas, o código de barras e o "Folha X/Y" ficam como hoje (`cabecalho`, `danfe.rs:430`).
- **Colunas como dados:** `COLUNAS` (`danfe.rs:216`) passa a ser uma tabela `(largura, rótulo, fn(&ItemDanfe) -> Vec<String>)`. Uma célula pode ter linhas empilhadas, e `LinhaItem.celulas: Vec<Vec<String>>` já aceita isso. A disposição da NT fica só no conteúdo da tabela.
- **Campo de uma linha que estoura** (razão social, endereço, natureza): `Pintor::campo` reduz a fonte de 8 até 6 pt. Se ainda não couber, quebra em duas linhas com `quebrar` (`danfe.rs:243`), sem cortar.
- **Dados adicionais:** `quebrar` divide o `infCpl` na largura do quadro. As linhas que cabem ficam na 1ª folha, e o resto vai para "DADOS ADICIONAIS (CONTINUAÇÃO)", no topo da 2ª folha.
- **Paginação:** `paginar` (`danfe.rs:305`) passa a distribuir uma sequência de peças com altura: primeiro as linhas de continuação dos dados adicionais, depois as linhas de item. Cada bloco que começa numa folha soma a altura do seu título, então pode surgir uma folha só de dados adicionais. A área de itens da 1ª folha encolhe com os quadros novos, e as constantes continuam nomeadas.
- `gerar_danfe` e `gerar_danfe_cancelada` não mudam de assinatura. `gerar_com_textos` continua devolvendo os textos de cada folha para os testes.

**5. Documentação:** `docs/architecture.md`, `CHANGELOG.md` (`[Unreleased]`) e, no roteiro, passos para conferir quadro a quadro o DANFE de 1 item e o de 3 folhas, mais a conferência do texto da menção.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| MOC clássico agora e NT 2026.010 depois | A NT já vale desde 01/12/2026 e mexe nos mesmos quadros: seria desenhar o cálculo do imposto e os itens duas vezes. |
| Montar o leiaute pelas fontes secundárias | As fontes divergem na disposição das colunas por item (pilha de quatro tributos ou pares). O PDF oficial resolve. |
| Formatar os valores já no `ler` | O `DadosDanfe` cru deixa o R11 testável ("o DANFE só imprime o XML"), e a formatação fica testada à parte. |
| `chrono` para data e hora | O ISO do XML já traz o fuso; fatiar a string basta e evita dependência nova. |
| Continuação dos dados adicionais depois do último item | O R7 pede a continuação "na folha seguinte". |
| Menção do Simples no DANFE e não no XML | O R11 e a regra do CGSN põem a menção no documento fiscal, ou seja, no XML. |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `crates/nfe-xml/src/nfe.rs` | `infAdic/infCpl` com a menção | R10 |
| `crates/nfe-pdf/src/formato.rs` (novo) | máscaras e números no formato do MOC | R9 |
| `crates/nfe-pdf/src/leitura.rs` (novo) | `ler` com todos os campos | R2–R8, R11 |
| `crates/nfe-pdf/src/danfe.rs` | quadros da NT, colunas como dados, dados adicionais, paginação | R1–R9, R11 |
| `crates/nfe-pdf/src/lib.rs` | módulos novos; reexportações iguais | — |
| `docs/architecture.md`, `CHANGELOG.md`, `docs/roteiro-app-homologacao-sp.md` | documentação e passo manual | R12 |

## Contratos alterados
- **XML da NF-e:** ganha `infAdic/infCpl`. Nenhum outro grupo muda, e as notas já autorizadas não são tocadas.
- **`nfe-pdf`:** `DadosDanfe` e `ItemDanfe` ganham campos. `gerar_danfe` e `gerar_danfe_cancelada` mantêm a assinatura.
- **Sem mudança:** CLI, exportação do app (`servicos/exportar.rs:108`), `nfe-cert`, `c14n.rs`, `assinatura.rs`, `escrita.rs`, `code128.rs` e `nfe-sefaz`.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R10 / CA9 | unitário + `xmllint`/`xmlsec1` | `nfe_xml::nfe::tests::{mencao_do_simples_em_infcpl, xml_da_fase_0_nao_muda, valida_no_xsd_oficial}` (`just test-xml`) |
| R9 / CA11 | unitário (puro) | `nfe_pdf::formato::tests::*` |
| R2–R8, R11 / CA10 | unitário (leitura) | `nfe_pdf::leitura::tests::*` |
| R1 / CA1, CA12 | geração, textos por folha | `nfe_pdf::danfe::tests::{canhoto_so_na_primeira, cancelada_tem_a_marca_em_todas_as_folhas}` |
| R2 / CA2 | geração | `nfe_pdf::danfe::tests::tipo_da_nota_e_emitente` |
| R3, R9 / CA3 | geração | `nfe_pdf::danfe::tests::destinatario_cnpj_e_cpf` |
| R4, R8 / CA4, CA8 | geração | `nfe_pdf::danfe::tests::totais_da_nt` |
| R5 / CA5 | geração | `nfe_pdf::danfe::tests::transporte_sem_e_com_transportador` |
| R6 / CA6 | paginação pura + geração | `nfe_pdf::danfe::tests::{colunas_fiscais_do_item, tres_folhas_em_ordem, item_no_fim_da_folha, gera_pdf_de_varias_folhas}` |
| R7 / CA7 | paginação pura + geração | `nfe_pdf::danfe::tests::{infcpl_curto_na_primeira, infcpl_longo_continua}` |
| Casos de borda | geração | `campo_longo_nao_invade`, `um_item_uma_folha` |
| Desempenho | geração | DANFE de 990 itens na casa dos segundos |
| R12 / CA13 | manual (usuário) | `docs/roteiro-app-homologacao-sp.md` |

## Riscos e mitigação
- **PDF oficial diferente das fontes secundárias.** O T0 vem antes do código, e a tabela de colunas isola o impacto.
- **1ª folha apertada.** Os quadros novos deixam pouco espaço para os itens. Os testes usam as constantes reais, e o caso de 1 item com `infCpl` curto numa folha só tem teste.
- **Acentos no `infCpl`.** O XSD aceita, e o `just test-xml` (assinatura e `xmlsec1`) prova que a assinatura continua válida.

## Rollback
Não há Produção: basta reverter os commits. As notas emitidas com `infCpl` continuam válidas, e o DANFE antigo as leria sem erro.

## Decisões que viram ADR
- Nenhuma. O leiaute segue norma externa, não há dependência nova e a mudança é fácil de reverter.
