# 0012 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Abordagem
A regra do IBS/CBS passa a ser escolhida na montagem da nota, pelo ambiente e pelo `dhEmi`, e o gerador ganha a variante do Simples Nacional (`gTribSN`, NT 2026.005, XSD PL_010h). As alíquotas efetivas ficam no emitente e o `cAtivSN` no produto. A barreira de Produção passa de 2027 para 2029.

**1. Tipos no `nfe-core`** (`cadastro.rs`, tipos entre crates):
- enum `AtividadeSimples` (01, 02, 03, 04, 90), com `codigo()`, `descricao()`, `FromStr`, `Default` = 01 e Serialize/Deserialize pelo código.
- `aliquota_e4_opcional(campo, entrada) -> Result<Option<u32>, ErroCadastro>`: vazio vira `None`; de 0 a 100, até 4 casas, com vírgula ou ponto. Ela reaproveita o parser de `decimal_e4` (`cadastro.rs:285`), extraído para uma função interna que aceita zero. A `decimal_e4` pública não muda.

**2. Gerador `nfe-xml`** (`nfe.rs`):
- `DadosNfe.ibs_cbs: IbsCbs` passa a ser `DadosNfe.tributacao: TributacaoIbsCbs`, com as variantes `AnoTeste2026(IbsCbs)` (o XML de hoje, inalterado) e `Simples(IbsCbsSimples { cst, c_class_trib, p_ibs_sn_e4, p_cbs_sn_e4 })`.
- `Item` ganha `atividade_simples: AtividadeSimples`. O `<cAtivSN>` sai em `prod`, logo depois de `indTot`, **só** na variante `Simples`, o que preserva o byte a byte de 2026.
- `calcular_valores` usa `aplicar_aliquota` por item nas duas variantes. Na `Simples`, `v_ibs` é o `vIBSSN` e `v_cbs` o `vCBSSN`, com `v_ibs_uf` e `v_ibs_mun` em 0; os totais continuam a soma dos itens. A alíquota acima de 100% é recusada (`pIBSSN`/`pCBSSN`).
- Escrita na variante `Simples`: no item, `IBSCBS` com CST, `cClassTrib` e `gTribSN/gIBSSN(pIBSSN,vIBSSN)/gCBSSN(pCBSSN,vCBSSN)`, sem `gIBSCBS`. No total, `IBSCBSTot` com `vBCIBSCBS` e `gTribSN(vIBSSN,vCBSSN)`, sem `gIBS`/`gCBS` (o `TIBSCBSMonoTot` permite). `emit`, ICMS, PIS e COFINS não mudam.
- A CLI `nfe-poc` (`config.rs:267,298`) só é adaptada aos tipos: `AnoTeste2026(cfg.ibs_cbs()?)` e o item com 01. O comportamento não muda.

**3. Banco `nfe-db`**:
- Migração nova `0011_simples_2027.sql`, só aditiva:
  - `empresa`: `p_ibs_sn_e4 INTEGER NULL`, `p_cbs_sn_e4 INTEGER NULL` (CHECK de 0 a 1000000) e `aliquotas_sn_alteradas_em TEXT NULL`.
  - `produto`: `c_ativ_sn TEXT NOT NULL DEFAULT '01' CHECK (IN '01','02','03','04','90')`.
- `FormularioEmpresa` ganha `aliquota_ibs_simples` e `aliquota_cbs_simples` (`Option<String>`, `#[serde(default)]`). `NovaEmpresa` e `Empresa` ganham `p_ibs_sn_e4` e `p_cbs_sn_e4` (`Option<u32>`), e `Empresa` também `aliquotas_sn_alteradas_em: Option<String>`.
- `cadastrar_empresa_em` e `atualizar_empresa_em(…, momento)` (os atuais delegam com `Utc::now()`). A data só é gravada quando alguma alíquota difere da gravada (CA8), com `data_gravada(momento)` (`lib.rs:65`).
- `FormularioProduto.atividade_simples: Option<String>`: `None` vira 01, e texto fora da lista (inclusive vazio) é recusado com o campo. `Produto`/`NovoProduto` ganham `atividade_simples`, e `SELECT`/`INSERT`/`UPDATE` passam a incluir `c_ativ_sn`.

**4. App: regra, montagem e revisão**:
- O `emissao/regras.rs` novo tem `regras_ibs_cbs(ambiente, dh_emi) -> Regras { AnoTeste2026, Simples2027 }`: Homologação → 2027; Produção → 2027 desde 01/01/2027 00:00 -03:00 (compara o instante, como `inicio_de_2027` em `barreira.rs`).
- `montagem::montar` (`montagem.rs:198`) já recebe `ambiente` e `emissao` e é chamada por preparar, confirmar e reenviar (`servicos/notas.rs:120`) antes de reservar o número. Por isso, ali dentro:
  - escolhe a regra;
  - na `Simples2027`, exige as duas alíquotas da `Empresa` (senão, a mensagem exata de R6);
  - monta `TributacaoIbsCbs::Simples` e passa `produto.atividade_simples` a cada item.

  Com isso, R1, R6 e CA3 valem nos três caminhos sem tocar em `notas.rs`, e nada é reservado.
- `Revisao` ganha `avisos: Vec<String>`. O aviso de R7 sai quando (ano, mês) de `aliquotas_sn_alteradas_em`, no fuso de Brasília, é anterior ao (ano, mês) do `dhEmi`.
- R8: na `Simples2027`, `tributos` traz "IBS no Simples (x%): R$ …" e "CBS no Simples (y%): R$ …" (reusa `percentual`/`reais`) no lugar das três linhas de hoje. `ibs_centavos`/`cbs_centavos` continuam os totais.
- `barreira.rs`: `inicio_de_2029` e uma `MENSAGEM_2029` nova (R10). A chamada fica igual em `notas.rs:76,161,355,473`.

**5. Interface** (sem bundler, erro junto do campo, `chamar`):
- `empresas.js`: dois campos de alíquota com a dica do DAS, o mapeamento dos campos de erro e, no detalhe do emitente, as duas alíquotas com a data da última mudança. O `DetalheEmpresa` já achata a `Empresa`.
- `cadastros.js`: um `<select>` de cAtivSN com as descrições no formulário do produto. A lista e a busca não mudam.
- `emitir.js` (`mostrarRevisao`, :461): mostra `r.avisos` sem bloquear o "Confirmar".

**6. DANFE `nfe-pdf`** (decisão do responsável para R9, já que a NT 2026.010 não trata do Simples e só tem campos de IBS UF e IBS MUN):
- `leitura.rs`: lê `IBSCBS/gTribSN` do item para `ibs_sn_aliquota`/`ibs_sn_valor` (`Option`) e preenche `cbs_aliquota`/`cbs_valor` com o `gCBSSN` quando não há `gCBS`. Nos totais, lê `v_ibs_sn: Option` e o `v_cbs` com o `gTribSN/vCBSSN` como alternativa.
- `danfe.rs` (`aliquotas`/`valores` :216-232, totais :1088): com `ibs_sn` presente, o rótulo "IBS UF" vira "IBS SN" (item) e "VALOR DO IBS UF" vira "VALOR DO IBS (SIMPLES NACIONAL)" (totais), com esse valor; os campos de IBS MUN ficam com o rótulo e vazios. Sem `gTribSN`, o código segue o caminho de hoje.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| `IbsCbs` com campos opcionais em vez de um enum de tributação | Deixa estados inválidos (gIBSCBS e gTribSN juntos) e espalha `if`s pelo gerador |
| Escolher a regra em `servicos/notas.rs` | Teria de repetir nos três caminhos; `montar` já recebe ambiente e `dhEmi` e roda antes da reserva |
| `cAtivSN` sempre no XML | Quebra o invariante byte a byte das notas de 2026 em Produção |
| Data da mudança via trigger SQL | Comparar no Rust deixa o relógio injetável (CA8) e segue `agora()`/`data_gravada` |
| DANFE com o IBS do Simples no campo "IBS UF", sem trocar o rótulo | Sugere que o IBS é todo estadual |
| DANFE com um campo condicionado novo para o IBS do Simples | Acrescenta linha ao item e campo aos totais sem ganho sobre a troca de rótulo |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `crates/nfe-core/src/cadastro.rs` | `AtividadeSimples`, `aliquota_e4_opcional` | R2, R3 |
| `crates/nfe-xml/src/nfe.rs` | `TributacaoIbsCbs`, `IbsCbsSimples`, `Item.atividade_simples`, `gTribSN` no item e no total, `cAtivSN` | R4, R5 |
| `crates/nfe-poc/src/config.rs` | adaptação aos tipos, sem mudar comportamento | — |
| `crates/nfe-db/migrations/0011_simples_2027.sql` | colunas das alíquotas e do `c_ativ_sn` | R2, R3 |
| `crates/nfe-db/src/empresas.rs`, `produtos.rs` | campos novos, `_em` com relógio | R2, R3 |
| `crates/app/src/emissao/regras.rs` (novo), `montagem.rs` | regra por ambiente e data, R6, avisos, linhas da revisão | R1, R4, R6, R7, R8 |
| `crates/app/src/emissao/barreira.rs` | barreira em 2029 | R10 |
| `crates/app/ui/js/empresas.js`, `cadastros.js`, `emitir.js` | campos, detalhe e avisos | R2, R3, R7, R8 |
| `crates/nfe-pdf/src/leitura.rs`, `danfe.rs` | leitura e desenho do `gTribSN` | R9 |
| `CHANGELOG.md`, `docs/architecture.md`, roteiros | documentação | R11 |

## Contratos alterados
- `nfe-xml`: `DadosNfe.tributacao` (antes `ibs_cbs`), `Item.atividade_simples` e o tipo novo `TributacaoIbsCbs`/`IbsCbsSimples`. Usam o app e a CLI.
- `nfe-db`: migração 0011 (aditiva) e campos novos em `FormularioEmpresa`/`Empresa`/`FormularioProduto`/`Produto`. O JSON do IPC ganha campos com `serde(default)`, compatível. O `formulario` guardado nas notas (`FormularioEmissao`) **não muda**.
- `Revisao.avisos` é campo novo no IPC.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R3 / CA9 (código) | unitário | `nfe-core` cadastro (`AtividadeSimples::from_str`) |
| R2 / CA7 | unitário | `nfe-core` (`aliquota_e4_opcional`: -1, 100,0001, "abc", 5 casas, vazio, 0, 100) |
| R4 / CA4, CA5 | unitário | `nfe-xml::nfe` (XML do item, arredondamento por item, soma) |
| R5 / CA6 | unitário + XSD | `nfe-xml` (`valida_no_xsd_oficial_simples_2027`, `#[ignore]`, `just test-xml`) |
| Invariante 2026 / CA1 | unitário | golden `tests/fixtures/nfe-fase0.xml` (`nfe.rs:820`) continua igual |
| R2 / CA8 | integração | `nfe-db/tests/empresas.rs` com `atualizar_empresa_em` em 05/12 e 10/12 |
| R3 / CA9 | migração | `nfe-db/tests/migracao_simples.rs` (banco na 0010 com produtos → 01), no padrão de `migracao_ambiente.rs` |
| R1 / CA1, CA2, CA3 | unitário + integração | `emissao/regras.rs` (limites de instante); `app/tests/producao.rs` e `emissao.rs` com relógio injetado (`preparar_em`/`confirmar_em`/`reenviar_em`) |
| R6 / CA10 | integração | `app/tests/emissao.rs`: sem alíquota, recusa e a numeração não avança, sem chamada à `SefazSimulada`; em Produção 2026, aceita |
| R7 / CA11 | unitário | `montagem.rs` (20/12 → 05/01 avisa; 25/12 homologação não) |
| R8 / CA12 | unitário | `montagem.rs` (linhas de `tributos`) |
| R9 / CA13 | unitário | `nfe-pdf` leitura e quadro com o `procNFe` de CA4; nota de 2026 igual (testes atuais) |
| R10 / CA14 | unitário + integração | `barreira.rs`; `producao.rs` (ca13_* reescritos para 2029) |
| R4 / CA15 | manual | roteiro de homologação (pessoa responsável) |

## Riscos e mitigação
- **Testes do app em homologação hoje (dez/2026) passam a usar 2027** e exigiriam as alíquotas. Por isso, `tests/comum::formulario_empresa` ganha as alíquotas, e os testes que conferem 0,9%/0,1% em homologação passam para Produção com `dhEmi` de 2026 ou para os valores de 2027.
- **Questões em aberto da spec** (CST/cClassTrib com `gTribSN`, PIS/COFINS em 2027, `cAtivSN` 90): ficam como a spec assume. A homologação (CA15) é o teste real, e uma rejeição vira ajuste antes da Produção.
- **Largura do rótulo "VALOR DO IBS (SIMPLES NACIONAL)"** num quarto da página: um teste confere que cabe, como os rótulos atuais.
- **NT 2026.005 v1.01 com XSD novo**: se sair antes, ele é baixado e registrado em `xsd/README.md` (restrição da spec).

## Rollback
Reverter a versão do app. A migração 0011 é aditiva: uma versão anterior que abra o banco só não lê as colunas novas. Notas já autorizadas ficam com o `procNFe` gravado. A versão anterior volta a ter a barreira de 2027 em Produção.

## Decisões que viram ADR
- Nenhuma. A regra por ambiente e data e as colunas novas cabem nas ADRs 0009 e 0011 e na spec, e a migração é aditiva.
