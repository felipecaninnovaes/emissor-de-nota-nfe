# 0014 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Abordagem
O texto digitado entra no formulário da emissão. O app o normaliza e o valida em `montagem::montar`, que roda antes de reservar o número em preparar, confirmar e reenviar. O gerador recebe o texto pronto e compõe o `infCpl` com as partes automáticas. A revisão usa a mesma função de composição do gerador, então nunca diverge do XML.

**1. `nfe-core` (`tipos.rs`).** Ao lado de `texto_tstring_valido`, entra `primeiro_fora_do_tstring(s) -> Option<char>`. Ela devolve o primeiro caractere que não é espaço nem imprimível do `TString` e alimenta a mensagem de R3, que nomeia o caractere. As duas funções compartilham o mesmo teste de caractere, e `texto_tstring_valido` não muda de comportamento.

**2. Gerador `nfe-xml` (`nfe.rs`).**
- `DadosNfe.informacoes_complementares: Option<String>`, com o texto já normalizado;
- `MAX_INFORMACOES_COMPLEMENTARES = 4_500`;
- `texto_inf_cpl(d, valores) -> Option<String>` junta, separadas por `"; "`, as partes que existirem: a menção (CRT 1), a frase do crédito (CRT 1, `pCredSN` e item 101) e o texto. O bloco que hoje escreve o `infAdic` passa a usar essa função, e o texto sai pelo `x.campo` de `escrita.rs`, com o escape;
- `validar`, como defesa: o texto tem de ser `TString` e ter no máximo 4.500 caracteres;
- a CLI `nfe-poc` passa `None` e não muda.

**3. App (`emissao/montagem.rs`).**
- `FormularioEmissao.informacoes_complementares: String` com `#[serde(default)]`: o formulário guardado antes da spec é lido como vazio (R1).
- `informacoes_complementares(texto)` faz R2 e R3:
  - troca `\r\n`, `\r`, `\n` e `\t` por espaço e junta os espaços seguidos. Não usa `split_whitespace`, que engoliria o NBSP e outros espaços Unicode que R3 tem de recusar;
  - recusa com o prefixo `informacoesComplementares: `, pelo tamanho ou pelo primeiro caractere fora do `TString`. Caractere invisível ou de controle sai como `U+XXXX`.
- `Revisao.informacoes_complementares: Option<String>` vem de `texto_inf_cpl`, o mesmo do XML (R5).

**4. Interface** (`index.html`, `emitir.js`):
- a caixa de texto `informacoesComplementares`, com o contador de caracteres restantes sobre o texto normalizado pela mesma regra;
- `erroNoCampo` marca o campo no erro de R3;
- o quadro "Informações complementares" na revisão;
- o reenvio abre o campo preenchido, e "Limpar" o esvazia.

**5. DANFE e privacidade.** O DANFE já imprime o `infCpl` inteiro (spec 0007, R7), então não muda. Nem a auditoria nem os `tracing::info!` da emissão levam o formulário (R7), e um teste prova isso.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Compor o `infCpl` no app e passar a string inteira ao gerador | A menção e a frase do crédito são regras do leiaute que o gerador já conhece; a CLI teria de repetir a composição |
| `split_whitespace` na normalização | Também troca NBSP e outros espaços Unicode por espaço comum, e R3 pede que eles sejam recusados |
| `maxlength` de 4.500 na caixa de texto | A normalização pode encurtar o texto: o limite vale sobre o texto normalizado, e o contador mostra isso |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `crates/nfe-core/src/tipos.rs`, `lib.rs` | `primeiro_fora_do_tstring` | R3 |
| `crates/nfe-xml/src/nfe.rs`, `lib.rs` | campo novo, `texto_inf_cpl`, validação | R3, R4 |
| `crates/nfe-poc/src/config.rs` | `informacoes_complementares: None` | — |
| `crates/app/src/emissao/montagem.rs` | campo do formulário, normalização, validação, revisão | R1, R2, R3, R5 |
| `crates/app/tests/*.rs` | literais com o campo novo e testes de CA5 a CA11 | R1–R3, R5–R7 |
| `crates/app/ui/index.html`, `js/emitir.js` | campo, contador, erro no campo, revisão, reenvio | R1, R3, R5, R6 |
| `CHANGELOG.md`, `docs/architecture.md`, `docs/roteiro-app-homologacao-sp.md` | documentação | R8 |

## Contratos alterados
- **`nfe-xml`**: `DadosNfe.informacoes_complementares`, `texto_inf_cpl` e `MAX_INFORMACOES_COMPLEMENTARES`.
- **`FormularioEmissao`** (guardado nas notas): campo novo com `serde(default)`. O formulário antigo continua legível, e o app antigo ignora o campo novo, porque nada usa `deny_unknown_fields`.
- **IPC da revisão**: `Revisao.informacoesComplementares`, opcional.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R4 / CA1, CA2, CA3, CA8 | unitário + XSD + `xmlsec1` | `nfe-xml::nfe` |
| Invariante / CA4 | unitário | golden `nfe-fase0.xml` e os testes atuais, sem mudar as fixtures |
| R2 / CA5 | unitário | `montagem.rs` |
| R3 / CA6, CA7 | unitário + integração + XSD | `nfe-core::tipos`; `app/tests/emissao.rs` (preparar e confirmar recusam sem reservar); XSD com 4.500 caracteres |
| R1, R6 / CA9 | unitário + integração | `montagem.rs` (JSON sem o campo); `app/tests/emissao.rs` (reenvio com o texto) |
| R5 / CA10 | integração | `app/tests/emissao.rs` |
| R7 / CA11 | integração | `app/tests/emissao.rs` (auditoria sem o texto) |
| R8 | manual | roteiro de homologação, pela pessoa responsável |

## Riscos e mitigação
- **Invariante byte a byte (CA4):** sem texto, o código escreve o mesmo `infAdic` de hoje. O golden e os testes do Simples de 2027 passam sem edição.
- **Muitos literais de `FormularioEmissao` nos testes:** a mudança é mecânica e vai no mesmo commit do campo.

## Rollback
Reverter a versão do app. Uma versão anterior ignora o campo extra no JSON do formulário guardado. As notas autorizadas ficam com o `procNFe` gravado. Não há migração.

## Decisões que viram ADR
- Nenhuma.
