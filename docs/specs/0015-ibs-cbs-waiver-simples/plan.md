# 0015 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Abordagem
A dispensa é escolhida na montagem da nota, como a regra do ano (spec 0012): `montagem::montar` já roda em preparar, confirmar e reenviar antes de reservar o número, então R3 e CA9 valem nos três caminhos sem tocar em `servicos/notas.rs`. O gerador ganha uma variante de tributação sem o grupo, e o emitente ganha uma coluna booleana.

**1. Regra (`crates/app/src/emissao/regras.rs`)**
- `fim_da_dispensa_do_simples() -> DateTime<FixedOffset>` = `inicio_do_ano(2027)`: o único lugar da data (R2), com um comentário que aponta as Questões em aberto da spec.
- `na_dispensa_do_simples(crt, opcao, dh_emi) -> bool`: `crt == SimplesNacional && opcao && dh_emi < fim` (compara o instante, em qualquer fuso, como `regras_ibs_cbs`). Não depende do ambiente (R3).
- `Regras`, `regras_ibs_cbs` e `conferir_regime` não mudam; o regime continua conferido antes de tudo.

**2. Gerador (`crates/nfe-xml/src/nfe.rs`)**
- `TributacaoIbsCbs::DispensaSimples` (sem dados), aceita só com CRT 1 (`regime_ok` de `validar`).
- `calcular_valores`: na variante nova, o item fica só com o ICMS (`v_bc_ibs_cbs`, `v_ibs_uf`, `v_ibs_mun`, `v_ibs` e `v_cbs` em zero) e a redução do item não é lida; os totais continuam a soma dos itens.
- `validar`: na variante nova, não confere o CST/`cClassTrib` nem a redução do item (R5).
- Escrita: o `cAtivSN` continua só com `Simples`; sem `IBSCBS` no `det` e sem `IBSCBSTot` no `total`. ICMS, PIS, COFINS, `vNF`, `emit` e `infCpl` iguais (R4). Tudo pelo `Xml` de `escrita.rs`, nenhum `format!` novo.

**3. Banco (`nfe-db`)**
- Migração `0014_dispensa_simples.sql`, só aditiva: `empresa.dispensa_ibs_cbs_sn INTEGER NOT NULL DEFAULT 0 CHECK (dispensa_ibs_cbs_sn IN (0, 1))`. Os emitentes gravados ficam desligados (CA1).
- `FormularioEmpresa.dispensa_ibs_cbs_simples: bool` (`#[serde(default)]`); `NovaEmpresa` e `Empresa` ganham `dispensa_ibs_cbs_sn: bool`. A opção é gravada como veio, mesmo com CRT ≠ 1 (borda "CRT 1 → 3": fica sem efeito e volta a valer com CRT 1). `SELECT_EMPRESA`, `INSERT` e `UPDATE` incluem a coluna.

**4. Montagem (`crates/app/src/emissao/montagem.rs`)**
- `let dispensa = regras::na_dispensa_do_simples(empresa.crt, empresa.dispensa_ibs_cbs_sn, emissao)`, logo depois de `conferir_regime`.
- `itens(…, dispensa)`: com a dispensa, pula a recusa do CST 200 no Simples (R5). A classificação do produto continua no `Item`; o gerador a ignora.
- `tributacao(empresa, regras, dispensa)`: com a dispensa, `DispensaSimples` antes do `match` das regras, sem exigir as alíquotas efetivas (R5). A ordem das demais recusas não muda.
- `tributos`: na variante nova, "IBS/CBS: não informado (dispensa do Simples Nacional)" no lugar das linhas de IBS e CBS e sem a linha dos itens imunes; ICMS, crédito e PIS/COFINS ficam (R6).
- O aviso de alíquota antiga já só sai com `Simples`: basta o `match` exaustivo.
- `Revisao.ibs_cbs_informado: bool` (falso na dispensa), para a tela esconder as caixas "IBS total" e "CBS total".

**5. Interface**
- `comandos::opcoes_emissao` ganha `dispensaSimples: { fim, ultimoDia }` ("2027-01-01T00:00:00-03:00" e "31/12/2026"), lidos de `fim_da_dispensa_do_simples`.
- `index.html` (bloco do Simples) e `empresas.js`: a caixa "Emitir sem IBS/CBS durante a dispensa do Simples Nacional", visível só com CRT 1 (no `change` do CRT) e lida em `lerFormulario` mesmo escondida. Dica: "Vale no app para notas emitidas até {ultimoDia}. A decisão é da contabilidade."; depois do `fim`, "A dispensa no app terminou em {ultimoDia}; a opção não tem mais efeito."
- `detalhe.js`: com CRT 1, "Sem IBS/CBS na dispensa do Simples: sim/não".
- `emitir.js` (`mostrarRevisao`): sem as duas caixas de IBS/CBS quando `!r.ibsCbsInformado`.

**6. DANFE (`nfe-pdf`)**: `leitura.rs` já lê os campos com `texto_em` (vazio na falta) e os do Simples como `Option`. Primeiro o teste de CA8; `leitura.rs`/`danfe.rs` só mudam se ele falhar.

**7. Documentação (R8)**: `CHANGELOG.md` `[Unreleased]`; `docs/architecture.md` (a opção no emitente, a escolha em `montar` e a variante nova); `docs/roteiro-app-homologacao-sp.md` com o passo de CA10.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Terceiro valor em `Regras` | `Regras` é do ambiente e da data; a dispensa depende também do emitente, e `conferir_regime` ganharia um caso sem ganho |
| `Option<TributacaoIbsCbs>` no `DadosNfe` | Perde a conferência do CRT 1 no gerador e espalha `if let` na escrita |
| Data final no banco ou na tela | Fora de escopo (spec): uma constante, trocada por versão |
| Zerar a opção ao trocar o CRT | A spec quer a opção gravada sem efeito e de volta ao voltar a CRT 1 |
| Decidir a dispensa em `servicos/notas.rs` | Repetiria nos três caminhos; `montar` já recebe o emitente e o `dhEmi` e roda antes da reserva |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `crates/nfe-xml/src/nfe.rs` | variante `DispensaSimples`: valores, validação e escrita sem o grupo | R4, R5 |
| `crates/nfe-db/migrations/0014_dispensa_simples.sql` | coluna `dispensa_ibs_cbs_sn` | R1 |
| `crates/nfe-db/src/empresas.rs` | campo no formulário, na `NovaEmpresa` e na `Empresa` | R1 |
| `crates/app/src/emissao/regras.rs` | fim da dispensa e `na_dispensa_do_simples` | R2, R3 |
| `crates/app/src/emissao/montagem.rs` | escolha da tributação, CST 200, linhas e `ibs_cbs_informado` | R3, R5, R6 |
| `crates/app/src/comandos.rs` | `dispensaSimples` em `opcoes_emissao` | R1 |
| `crates/app/ui/index.html`, `js/empresas.js`, `js/detalhe.js`, `js/emitir.js` | caixa, dica, detalhe e revisão | R1, R6 |
| `crates/nfe-pdf` (testes; código só se preciso) | DANFE sem o grupo | R7 |
| `CHANGELOG.md`, `docs/architecture.md`, `docs/roteiro-app-homologacao-sp.md` | documentação | R8 |

## Contratos alterados
- `nfe-xml`: variante nova em `TributacaoIbsCbs` (o `match` exaustivo da CLI não existe: ela só constrói `AnoTeste2026`).
- `nfe-db`: migração 0014 (aditiva); campo novo em `FormularioEmpresa` (`serde(default)`, compatível), `NovaEmpresa` e `Empresa`.
- IPC: `Revisao.ibsCbsInformado` e `opcoes_emissao.dispensaSimples` novos. O `FormularioEmissao` guardado nas notas não muda.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R1 / CA1 | migração + integração | `nfe-db/tests/migracao_dispensa.rs` (banco na 0013 com emitentes → desligada), `nfe-db/tests/empresas.rs` (novo desligado; ligar, salvar e reler) |
| R2, R3 / CA2, CA4 | unitário + integração | `regras.rs` (limites de instante, CRT 3); `app/tests/producao.rs` com relógio injetado |
| R3 / CA3 | integração | `app/tests/emissao.rs` (Homologação, com e sem a opção) |
| R4 / CA5 | unitário + XSD | `nfe-xml::nfe` (dois itens sem o grupo) e `valida_no_xsd_oficial_dispensa_simples` (`#[ignore]`, `just test-xml`) |
| R5 / CA6 | integração | `app/tests/emissao.rs` (sem alíquotas efetivas e produto CST 200) |
| R6 / CA7 | unitário | `montagem.rs` (linhas de `tributos`, `ibs_cbs_informado`, sem aviso) |
| R7 / CA8 | unitário | `nfe-pdf` (leitura e quadro do `procNFe` sem o grupo); nota de 2026 nos testes atuais |
| R3 / CA9 | integração | `app/tests/producao.rs` (revisão 31/12 23:59, confirmação 01/01 00:00 sem alíquotas → recusa) |
| Invariante | unitário | golden `tests/fixtures/nfe-fase0.xml` e os testes atuais intactos |
| R8 / CA10 | manual | roteiro de homologação (pessoa responsável) |

## Riscos e mitigação
- **SEFAZ-SP rejeitar a nota sem o grupo** (Questões em aberto da spec): a opção nasce desligada, e CA10 em homologação vem antes de alguém ligar em Produção.
- **Data final errada** (31/12/2026 ou 28/02/2027): uma constante só; trocar é uma mudança de uma linha com os testes de limite.
- **`match` exaustivo** em `nfe.rs` e `montagem.rs`: o compilador aponta cada ponto.

## Rollback
Reverter a versão do app. A migração 0014 é aditiva: uma versão anterior que abra o banco só não lê a coluna nova. Notas já autorizadas ficam com o `procNFe` gravado.

## Decisões que viram ADR
- Nenhuma. A opção é um campo do emitente e cabe na ADR 0013 e na spec; a migração é aditiva.
