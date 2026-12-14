# 0013 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Abordagem
A tributação passa a ser do produto e de cada item da nota. O gerador ganha o grupo de ICMS por item (Simples e Regime Normal), o CFOP por item, o `cBenef`, o `CRT` do emitente, o `idDest` pela UF do destinatário e o IBS/CBS por item (CST 000, 200 e 410), além da variante do regime regular de 2027. As recusas novas ficam em `montagem::montar`, que roda antes de reservar o número nos três caminhos (preparar, confirmar e reenviar). A escolha de pôr a tributação no produto, e não em perfis, está no [ADR 0013](../../adr/0013-taxation-on-the-product.md).

**1. Tipos no `nfe-core`** (`cadastro.rs`). Seguem o padrão de `AtividadeSimples` (`cadastro.rs:206-276`): `TODAS`, `codigo()`, `descricao()`, `FromStr` com `ErroCadastro` que traz o campo, e serde pelo código.
- `Origem`: de 0 a 8, com padrão 0.
- `Csosn`: 101, 102, 103, 300 e 400.
- `CstIcms`: 00, 20, 40, 41, 50, 51 e 90. Os métodos `exige_aliquota()`, `exige_reducao()`, `exige_diferimento()`, `aceita_*()` e `exige_cbenef()` concentram a tabela de R4 e R5.
- `CstIbsCbs`: 000, 200 e 410.
- `Cfop::parse(campo, entrada, prefixo)`: 4 dígitos e o prefixo 5 ou 6, com o erro no campo (CA2).
- `CodigoBeneficio::parse`: 8 ou 10 caracteres de `!` a `ÿ`, ou `SEM CBENEF`. É o padrão do XSD `([!-ÿ]{8}|[!-ÿ]{10}|SEM CBENEF)`.
- `ClassTrib::parse(entrada, cst)`: 6 dígitos que começam pelos 3 do CST.
- `reducao_e4(campo, entrada)`: maior que 0 e menor que 100, para o `pRedAliq`. Reaproveita `decimal_e4_com_zero` (`cadastro.rs:379`). A alíquota, o `pRedBC`, o `pDif` e o `pCredSN` usam a `aliquota_e4_opcional` que já existe.
- `InscricaoEstadual::parse(entrada, uf)`: com SP, chama a `parse_sp`, que confere o dígito verificador; com outra UF, aceita de 2 a 14 dígitos ou ISENTO. `ie_do_destinatario` ganha o parâmetro `uf`, e o `try_from` do serde passa a conferir só o formato. O dígito verificador continua conferido na fronteira, pela UF.

**2. Banco `nfe-db`: duas migrações novas.**
- `0012_tributacao_produto.sql`, só aditiva:
  - na tabela `produto`:
    - `orig INTEGER NOT NULL DEFAULT 0` (de 0 a 8);
    - `cfop_interno TEXT NOT NULL DEFAULT '5102'` e `cfop_interestadual TEXT NOT NULL DEFAULT '6102'`, com CHECK de tamanho e de prefixo;
    - `csosn TEXT DEFAULT '102'` e `cst_icms`, `p_icms_e4`, `p_red_bc_e4`, `p_dif_e4` e `c_benef`, todos podendo ser nulos (o `csosn` dos produtos que já existem vira 102);
    - `cst_ibs_cbs TEXT NOT NULL DEFAULT '000'`, `c_class_trib TEXT NOT NULL DEFAULT '000001'` e `p_red_aliq_e4`, que pode ser nulo;
  - na tabela `empresa`: `p_cred_sn_e4` (CHECK de 0 a 1000000) e `p_cred_sn_alterado_em`.
- `0013_destinatario_qualquer_uf.sql`: `DROP COLUMN uf` e, em seguida, `ADD COLUMN uf TEXT NOT NULL DEFAULT 'SP' CHECK (uf IN (…27 UFs…))`. É o padrão que a 0010 usou com `empresa.ambiente`. O CHECK antigo é da própria coluna, e todo destinatário gravado é de SP, então nada se perde.
- `produtos.rs`:
  - `FormularioProduto` ganha os campos novos em texto, com `#[serde(default)]`;
  - `NovoProduto::de_formulario(f, crt)` confere o grupo de ICMS do CRT: CSOSN com CRT 1, 2 ou 4 e CST com CRT 3. Confere também os campos que o CST pede, e só esses são gravados (R4), além do `cBenef` (R5), do IBS/CBS (R6) e dos CFOPs (R2);
  - o `UPDATE` só regrava o grupo de ICMS do regime atual. O do outro regime fica como estava, e os produtos não mudam quando o emitente troca de CRT (R8);
  - `SELECT`, `INSERT` e `produto_de` passam a ter as colunas novas.
- `empresas.rs`: o `pCredSN` e a data da última mudança seguem o padrão das alíquotas do Simples da spec 0012: `*_em` com relógio injetável e `data_gravada`, e a data só muda quando o valor muda.
- `destinatarios.rs`: sai `uf_do_destinatario`. O município é conferido na tabela da UF escolhida (`municipio_oficial` já cobre as 27), e `destinatario_de` lê a IE pela UF.
- `app/src/servicos/cadastros.rs::salvar_produto` lê o CRT do emitente e o passa a `de_formulario`.

**3. Gerador `nfe-xml`** (`nfe.rs`):
- `Emitente.crt: Crt`. O `validar` recusa os CRTs 2 e 4, e o `<CRT>` sai do emitente, no lugar do 1 fixo (`nfe.rs:640`).
- O `Item` ganha:
  - `cfop: Cfop`, `origem: Origem` e `c_benef: Option<CodigoBeneficio>`;
  - `icms: IcmsItem`, um enum com as variantes `Simples(Csosn)` e `Normal { cst, p_icms_e4, p_red_bc_e4, p_dif_e4 }`. A alíquota já chega efetiva, porque R16 é resolvida no app;
  - `ibs_cbs: ClassificacaoIbsCbs { cst: CstIbsCbs, c_class_trib, p_red_aliq_e4 }`.
- `IbsCbs` vira `AliquotasIbsCbs`, só com as alíquotas, e mantém `ano_teste_2026()`. Ganha `regular_2027()`: CBS 10,4%, IBS estadual 0,05% e IBS municipal 0,05%, como cita a spec 0012, com a fonte num comentário. `TributacaoIbsCbs` passa a ter as variantes `AnoTeste2026`, `Simples` e `Regular2027` (nova).
- `DadosNfe` ganha `p_cred_sn_e4: Option<u32>`, exigido pelo item 101. O `idDest` é 1 quando a UF do destinatário é a do emitente, e 2 quando não é. `NfeInvalida::UfDiferente` sai, e o CFOP de cada item tem de casar com o `idDest` (5 ou 6).
- `calcular_valores` calcula por item, sempre arredondando meio para cima:
  - ICMS: `vBC` = `aplicar_aliquota(vProd, 1e6 − pRedBC)`, mais `vICMS`, `vICMSOp`, `vICMSDif` e `vCredICMSSN`;
  - IBS/CBS: a base é `vProd − vICMS` (com CRT 1, o `vICMS` é 0 e nada muda), e `pAliqEfet` = alíquota × (1 − `pRedAliq`), em `e4`. O item 410 fica fora da base e dos totais.

  `Valores` ganha `v_bc_icms`, `v_icms`, `v_cred_sn` e `v_bc_ibs_cbs`. Os totais continuam sendo a soma dos itens.
- Escrita:
  - `cBenef` no `prod`, depois de `NCM` (ordem do XSD: `CEST`, `indEscala`, `CNPJFab`, `cBenef`, `gCred`, …, `CFOP`);
  - um grupo de ICMS para cada caso: `ICMSSN101`, `ICMSSN102`, `ICMS00`, `ICMS20`, `ICMS40`, `ICMS51` e `ICMS90`, na ordem do XSD (no `ICMS90`, `vBC` vem antes de `pRedBC`);
  - `gRed` dentro de `gIBSUF`, `gIBSMun` e `gCBS`, depois de `gDevTrib`;
  - no CST 410, o `IBSCBS` só leva `CST` e `cClassTrib` (o choice do `TTribNFe` tem `minOccurs=0`);
  - o `ICMSTot` leva `vBC` e `vICMS` somados;
  - a menção do Simples em `infCpl` só sai com CRT 1. Com algum item 101, entra também a frase do art. 60 da Res. CGSN 140/2018 (constante nova).
- CLI `nfe-poc` (`config.rs:270`): só se adapta aos tipos novos, com CRT 1, CSOSN 102, CFOP 5102, origem 0 e a classificação do toml em cada item. O comportamento não muda.

**4. App: regras, montagem e revisão.** `montagem::montar` já é chamada por preparar, confirmar e reenviar antes da reserva (`servicos/notas.rs:120,357,485`). Por isso todas as recusas novas ficam ali, e nada é reservado.
- `regras.rs`:
  - `Regras::Simples2027` vira `Regras::Ano2027`;
  - a variante da nota sai do cruzamento do CRT com a regra do ano: CRT 1 → `AnoTeste2026` ou `Simples`; CRT 3 com `Ano2027` → `Regular2027`; CRT 3 com `AnoTeste2026` → recusa de R14. A recusa de R14 vem desse cruzamento, sem uma regra de data nova;
  - `aliquota_icms(origem, interna, id_dest, uf_dest)` (R16): 4% para as origens 1, 2, 3 e 8; 7% para as UFs da lista; senão 12%.
- Recusas, com as mensagens da spec:
  - R13: CRT 2 ou 4, logo no início;
  - R8: produto sem o grupo do CRT ("linha n: complete a tributação do produto X no cadastro");
  - R15: item 101 sem `pCredSN`;
  - R18: item do Simples com CST 200, com o número da linha;
  - R20: CRT 3, `idDest` 2, `indIEDest` 9 e consumidor final;
  - R11: CFOP fora do prefixo, com o número da linha.
- O aviso de R15 reaproveita `aviso_de_aliquota_antiga` (`montagem.rs:256`), que passa a receber o texto e a data.
- R11:
  - `LinhaEmissao.cfop: Option<String>` (`#[serde(default)]`). Com `None`, vale o CFOP do produto para o destino, o que cobre os formulários de notas guardados antes desta spec;
  - a tela sempre manda o CFOP da linha, e o reenvio usa o que foi guardado (CA23);
  - em `emitir.js`, cada linha ganha o campo CFOP, preenchido pelo produto conforme a UF do destinatário. Se a troca de destinatário muda o `idDest`, as linhas voltam ao CFOP do produto.
- R21:
  - `ItemRevisao` ganha `cfop`, `situacao` ("CST 00" ou "CSOSN 101") e `icms`, que é opcional e traz base, alíquota e valor;
  - `Revisao` ganha `icms_base_centavos`, `icms_centavos` e `credito_sn_centavos`;
  - `tributos` monta as linhas de cada regra, com o item imune fora da soma, e o texto fixo "CSOSN 102 … CFOP 5102" sai;
  - `mostrarRevisao` desenha os campos novos.

**5. Interface** (sem bundler, com o erro junto do campo, vindo do Rust):
- `opcoes_emissao` (`comandos.rs:321`) passa a mandar as listas de origens, CSOSN, CST do ICMS e CST do IBS/CBS, com as descrições, e os CRTs com a marca `emite`.
- `cadastros.js` e `index.html`:
  - no produto, os campos de R1 a R6. Os de ICMS são os do CRT do emitente atual, e os condicionados aparecem conforme o CST (R7), com uma tabela de visibilidade que espelha os `exige_*`;
  - no destinatário, as 27 UFs, a dica de IE por UF e o "não sei o CEP" só para SP.
- `empresas.js`: o campo `pCredSN` com a data da última mudança e, com CRT 2 ou 4, o aviso de R13 junto do campo, sem impedir de salvar.

**6. DANFE `nfe-pdf`.** `leitura.rs:229` já lê o primeiro filho de `ICMS`: CST ou CSOSN com a origem na frente, `vBC`, `pICMS` e `vICMS`. O quadro já mostra o `ICMSTot`. Por isso, R22 deve pedir só os testes de CA22; se faltar algo, o ajuste é em `danfe.rs:169` (CST/CFOP) ou em `danfe.rs:1065` (totais).

**Escolhas que a spec deixou em aberto:**
- Com CRT 2 ou 4, o formulário do produto pede o CSOSN, como com CRT 1: são regimes do Simples, e a emissão já é recusada por R13.
- A edição do produto só regrava o grupo de ICMS do CRT atual. O do outro regime fica guardado, e voltar ao CRT anterior não exige completar os produtos de novo.
- São duas migrações (produto e emitente na 0012, destinatário na 0013), para cada commit ter só o que usa.
- As alíquotas do regime regular em 2027 ficam num único lugar (`AliquotasIbsCbs::regular_2027`) e são provisórias até a questão em aberto ser resolvida. O roteiro de homologação é o teste real, como na spec 0012.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Perfis de tributação reaproveitáveis (RF-TRI-01 da análise de requisitos) | A pessoa responsável pediu a tributação direto no produto; ver [ADR 0013](../../adr/0013-taxation-on-the-product.md) |
| `TributacaoIbsCbs` por item, com as alíquotas em cada item | As alíquotas são da nota (regra do ano e do emitente); por item só mudam o CST, o `cClassTrib` e a redução |
| Alíquota interestadual (R16) no `nfe-xml` | É regra de negócio de quem emite, como a escolha da regra do ano; o gerador recebe a alíquota efetiva e só escreve |
| Um campo único "CST/CSOSN" no produto | Perde o grupo do outro regime quando o emitente troca de CRT, e R8 pede que os produtos não mudem |
| Recriar a tabela `destinatario` inteira | O CHECK de `uf` é da coluna: `DROP` e `ADD COLUMN` bastam, e as tabelas filhas (`nota` guarda o id no formulário) não são tocadas |
| Conferir a recusa de R14 por data, à parte de `regras.rs` | Duplicaria a virada de 2027, que já está em `regras_ibs_cbs`; o cruzamento do CRT com a regra do ano já a decide |
| CFOP da linha sempre recalculado pelo produto | Quebra CA23: o reenvio tem de usar o CFOP escolhido e guardado |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `crates/nfe-core/src/cadastro.rs`, `lib.rs` | `Origem`, `Csosn`, `CstIcms`, `CstIbsCbs`, `Cfop`, `CodigoBeneficio`, `ClassTrib`, `reducao_e4`, IE por UF | R1–R6, R10 |
| `crates/nfe-db/migrations/0012_tributacao_produto.sql` | colunas do produto e o `pCredSN` do emitente | R1–R6, R9, R15 |
| `crates/nfe-db/migrations/0013_destinatario_qualquer_uf.sql` | `uf` do destinatário com as 27 UFs | R10 |
| `crates/nfe-db/src/produtos.rs`, `empresas.rs`, `destinatarios.rs` | campos novos, validação pelo CRT, IE e município pela UF | R1–R6, R8, R10, R15 |
| `crates/nfe-xml/src/nfe.rs`, `lib.rs` | ICMS, CFOP, `cBenef` e IBS/CBS por item, `CRT`, `idDest`, `Regular2027`, `gRed`, `ICMSTot`, `infCpl` | R5, R11–R13, R17–R19 |
| `crates/nfe-poc/src/config.rs` | adaptação aos tipos, sem mudar o comportamento | — |
| `crates/app/src/emissao/regras.rs`, `montagem.rs` | variante pela regra e pelo CRT, R16, recusas, CFOP da linha, revisão | R8, R11, R13–R16, R18, R20, R21 |
| `crates/app/src/servicos/cadastros.rs`, `comandos.rs` | CRT no cadastro do produto, listas em `opcoes_emissao` | R3, R4, R7, R13 |
| `crates/app/ui/index.html`, `js/cadastros.js`, `js/empresas.js`, `js/emitir.js` | formulário do produto, UF do destinatário, `pCredSN` e aviso do CRT, CFOP da linha e revisão | R7, R10, R11, R13, R15, R21 |
| `crates/nfe-pdf/src/leitura.rs`, `danfe.rs` | testes de CA22; ajuste só se faltar algo | R22 |
| `CHANGELOG.md`, `docs/architecture.md`, `docs/roteiro-app-homologacao-sp.md` | documentação e passos do roteiro | R23 |

## Contratos alterados
- **`nfe-xml`**:
  - `Emitente.crt` e `DadosNfe.p_cred_sn_e4` são campos novos;
  - `Item` ganha `cfop`, `origem`, `c_benef`, `icms` e `ibs_cbs`;
  - `IbsCbs` vira `AliquotasIbsCbs`, sem `cst` e `c_class_trib`;
  - `TributacaoIbsCbs` ganha a variante `Regular2027`;
  - `NfeInvalida::UfDiferente` sai.

  O app e a CLI são os dois usuários e mudam junto.
- **`nfe-db`**:
  - as migrações 0012 (aditiva) e 0013 (`DROP` e `ADD` de `uf`, com os dados preservados);
  - campos novos em `FormularioProduto`, `Produto`, `NovoProduto`, `FormularioEmpresa` e `Empresa`;
  - `NovoProduto::de_formulario` passa a receber o CRT.

  O JSON do IPC ganha campos com `serde(default)`, então continua compatível.
- **`FormularioEmissao`** (guardado nas notas): `LinhaEmissao.cfop` opcional, com `serde(default)`. Formulários antigos continuam sendo lidos, com o CFOP do produto.
- **IPC da revisão**: `ItemRevisao` ganha `cfop`, `situacao` e `icms`, e `Revisao` ganha `icms_base_centavos`, `icms_centavos` e `credito_sn_centavos`.
- **`opcoes_emissao`**: ganha as listas de tributação e de CRTs.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R2, R5, R6 / CA2, CA4, CA5 (formatos) | unitário | `nfe-core` (`Cfop`, `CodigoBeneficio`, `ClassTrib`, `reducao_e4`) |
| R3, R4, R7 / CA3 | integração | `nfe-db/tests/produtos.rs` com CRT 1 e 3; `app/tests/cadastros.rs` com o CRT lido do emitente |
| R9 / CA1 (cadastro) | migração | `nfe-db/tests/migracao_tributacao.rs` (banco na 0011 com produtos → valores padrão), no padrão de `migracao_simples.rs` |
| R8 (cadastro) | integração | `nfe-db/tests/produtos.rs`: edição com outro CRT mantém o grupo do regime anterior |
| R10 / CA7 | unitário + integração + migração | `nfe-core` (IE por UF); `nfe-db/tests/destinatarios.rs`; migração 0013 preserva os destinatários de SP |
| R15 (cadastro) | integração | `nfe-db/tests/empresas.rs`: data só quando o `pCredSN` muda |
| R13 / CA18a | unitário | `comandos.rs`/`nfe-core`: CRTs 2 e 4 marcados como `emite = false` (o desenho do aviso é conferido à mão) |
| Invariante / CA1 (XML) | unitário | golden `tests/fixtures/nfe-fase0.xml` (`nfe.rs:929`) e testes do Simples 2027 sem edição |
| R12 / CA9, CA10 | unitário + XSD | `nfe-xml::nfe` (`ICMSSN101`, `ICMSSN102` com `orig` 2, frase do crédito) |
| R16, R17 / CA12, CA14 | unitário + XSD | `nfe-xml::nfe` (`ICMS00/20/40/51/90`, `ICMSTot`, CRT 3 sem menção do Simples) |
| R5 / CA15 | unitário + XSD | `nfe-xml::nfe` (`cBenef` na posição do XSD; ausente sem valor) |
| R18, R19 / CA16, CA17 (XML) | unitário + XSD | `nfe-xml::nfe` (`gIBSCBS` com base `vProd − vICMS`, `gRed`, 410 fora dos totais) |
| R16 / CA13 | unitário | `emissao/regras.rs` (`aliquota_icms`: MG 12%, BA 7%, origem 1 4%) |
| R14 / CA19 | unitário + integração | `regras.rs`; `app/tests/producao.rs` (31/12 23:59:59 recusa, 01/01 00:00 aceita, homologação aceita) |
| R8, R13, R15, R18, R20 / CA6, CA11, CA17, CA18, CA20 | integração | `app/tests/emissao.rs`, com `SefazSimulada`: recusa em preparar, confirmar e reenviar, numeração que não anda e nada enviado |
| R11 / CA8, CA23 | integração | `app/tests/emissao.rs`: MG → 6102 e `idDest` 2; 6108 aceito; 5102 recusado; SP → 5102; reenvio com o CFOP guardado; formulário sem `cfop` |
| R21 / CA21 | unitário + integração | `montagem.rs` (linhas de tributos); `app/tests/emissao.rs` (revisão do CRT 3) |
| R22 / CA22 | unitário | `nfe-pdf` com os `procNFe` de CA12 e CA9; os testes atuais da nota antiga continuam iguais |
| R23 / CA24 | manual | roteiro de homologação, pela pessoa responsável |

Os testes de XSD são `#[ignore]` e rodam com `just test-xml` (job `xml` do CI), sobre o PL_010h versionado.

## Riscos e mitigação
- **Invariante byte a byte (CA1).** O golden `nfe-fase0.xml` e os testes do Simples de 2027 têm de passar sem edição. Uma diferença neles bloqueia a tarefa.
- **A migração 0013 não é só `ADD`.** O `DROP COLUMN` segue o precedente da 0010 e roda numa transação do sqlx. O teste de migração confere os destinatários preservados com UF SP.
- **Testes do app com o formulário de emissão.** `tests/comum` passa a montar produtos com os valores padrão de R9 e linhas com CFOP. O comportamento de hoje (CRT 1 para SP) é coberto pelos testes atuais, que não mudam de expectativa.
- **Questões em aberto da spec** (alíquotas de 2027, base sem o ICMS, `vNF`, 694 no Simples, `cBenef` em SP). Ficam como a spec assume. O roteiro de homologação (CA24) decide, e uma rejeição vira ajuste antes da Produção, registrado na spec.
- **Tamanho da T6.** Se o gerador do ICMS não couber num commit legível, ele se divide em Simples (101/102) e Normal (00 a 90) sem mudar as outras tarefas.
- **Regime Normal em Produção.** A recusa de R14 depende do cruzamento em `regras.rs`. O teste de limite (31/12 23:59:59 × 01/01 00:00) e a barreira de 2029 sem mudança cobrem a Produção, e o agente nunca roda nada nela.

## Rollback
Reverter a versão do app. A migração 0012 é aditiva: uma versão anterior que abra o banco ignora as colunas novas. A 0013 deixa `uf` com o mesmo nome e os mesmos valores. Numa versão anterior, um destinatário de outra UF gravado depois dela, se tiver IE, falharia na leitura, porque a IE de outra UF não passa na `parse_sp`. O dado não se perde: o destinatário só fica bloqueado até a versão nova voltar. Notas autorizadas ficam com o `procNFe` gravado.

## Decisões que viram ADR
- → ADR 0013: tributação no produto em vez de perfis de tributação reaproveitáveis ([0013](../../adr/0013-taxation-on-the-product.md)).
