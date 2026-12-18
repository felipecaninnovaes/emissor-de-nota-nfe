# 0018 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Abordagem
O texto padrão fica no cadastro do produto. A tela copia esse texto para a linha da emissão, e a linha guarda o texto no formulário da nota. O app normaliza e valida o texto de cada linha em `montagem::montar`, que roda antes de reservar o número. O gerador escreve o `infAdProd` do item. A revisão mostra o texto do `Item` que vai para o gerador, então nunca diverge do XML.

**1. `nfe-core` (`texto.rs`): a regra comum.**
- `normalizar_texto_livre(texto)`: hoje é o `normalizar_informacoes` privado do app (spec 0014, R2). Troca as quebras de linha e as tabulações por espaço, junta os espaços seguidos e tira os das pontas. Não usa `split_whitespace`, que engoliria o NBSP.
- `nome_do_caractere(c)` dá `"€"`, ou `U+XXXX` para caractere invisível.
- `MAX_INF_AD_PROD = 500`, o `maxLength` do XSD.

O `nfe-db` (cadastro) e o app (linha e `infCpl`) usam essa regra. O `nfe-db` não depende do `nfe-xml`, por isso ela fica no `nfe-core`.

**2. Gerador `nfe-xml` (`nfe.rs`).**
- `Item.informacoes_adicionais: Option<String>`, já normalizado.
- `validar`, como defesa do leiaute: o texto tem de ser `TString` e ter no máximo 500 caracteres.
- No `det`: a dispensa do Simples deixa de sair com `continue` e só pula o `IBSCBS`. Todas as variantes fecham o `imposto`, escrevem o `infAdProd` opcional (`x.opcional`, com o escape de `escrita.rs`) e fecham o `det`.
- Sem texto, o XML não muda.

**3. `nfe-db` (`produtos.rs`, migração 0015).**
- Coluna `produto.informacoes_adicionais TEXT`, nula nos produtos gravados.
- `FormularioProduto.informacoes_adicionais` com `serde(default)`.
- `NovoProduto::de_formulario` normaliza e recusa com o campo `informacoesAdicionais`. O texto vazio é gravado como `NULL`.
- A auditoria continua só com o id e o código.

**4. App (`emissao/montagem.rs`).**
- `LinhaEmissao.informacoes_adicionais: String` com `serde(default)`.
- `itens()` normaliza e valida cada linha, com o erro `linha N: informações adicionais: ...`.
- `ItemRevisao.informacoes_adicionais: Option<String>` vem do `Item` montado.
- A tela de emissão preenche a linha com o texto do produto e tem o botão "Aplicar a todos".
- O reenvio e a cópia já abrem as linhas do formulário guardado.

**5. DANFE (`nfe-pdf/src/danfe.rs`).**
- A variante `Linha::Info(String)` é o texto corrido do `infAdProd`. Ela quebra como `Linha::Texto` e é desenhada com a mesma fonte e o mesmo tamanho, em cinza.
- O `Registro` do pintor guarda o que saiu em cinza, para o teste.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Ler o texto do cadastro na montagem | A placa muda a cada venda e o reenvio tem de manter o texto da tentativa (R2, CA8) |
| Normalização duplicada em `nfe-db` e no app | As duas regras divergiriam; a da spec 0014 já existe e passa a ser a mesma |
| Linha extra na tabela (`<tr>`) para o texto | `linhas()` e a numeração das linhas supõem uma `<tr>` por item; o campo vai na célula do produto |
| Cor do `infAdProd` como parâmetro da `Linha::Texto` | Mudaria todos os usos de `Texto`; a variante própria deixa o resto da célula igual |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `crates/nfe-core/src/texto.rs`, `lib.rs` | normalização, nome do caractere, limite | R4, R5 |
| `crates/nfe-xml/src/nfe.rs` | campo do item, validação, `infAdProd` | R6 |
| `crates/nfe-poc/src/config.rs` | `informacoes_adicionais: None` | — |
| `crates/nfe-db/migrations/0015_*.sql`, `src/produtos.rs` | coluna, formulário, validação | R1 |
| `crates/app/src/emissao/montagem.rs`, `crates/app/tests/*.rs` | campo da linha, validação, revisão | R2, R4, R5, R7, R9, R10 |
| `crates/nfe-pdf/src/danfe.rs` | `Linha::Info` em cinza | R8 |
| `crates/app/ui/index.html`, `js/cadastros.js`, `js/emitir.js` | campos, "Aplicar a todos", revisão | R1, R2, R3, R9 |
| `CHANGELOG.md`, `docs/architecture.md`, `docs/roteiro-app-homologacao-sp.md` | documentação | R11 |

## Contratos alterados
- **`nfe-xml`**: `Item.informacoes_adicionais`.
- **`nfe-core`**: `normalizar_texto_livre`, `nome_do_caractere` e `MAX_INF_AD_PROD`.
- **Banco**: coluna nova `produto.informacoes_adicionais`. O app antigo ignora a coluna.
- **`FormularioEmissao`** (guardado nas notas): campo novo na linha, com `serde(default)`. O app antigo ignora o campo (não há `deny_unknown_fields`).
- **IPC**: `Produto.informacoesAdicionais`, `FormularioProduto.informacoesAdicionais`, `LinhaEmissao.informacoesAdicionais` e `ItemRevisao.informacoesAdicionais`.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R6 / CA1, CA3, CA5 (XSD) | unitário + XSD + `xmlsec1` | `nfe-xml::nfe` |
| Invariante / CA2 | unitário | golden e testes atuais, sem mudar as fixtures |
| R4 / CA4 | unitário | `nfe-core::texto`, `montagem.rs` |
| R5 / CA5, CA6 | integração | `app/tests/emissao.rs` (recusa sem reservar) |
| R1 / CA7 | integração | `app/tests/cadastros.rs` |
| R2, R9 / CA8 | unitário + integração | `montagem.rs` (JSON sem o campo); `emissao.rs` (reenvio) |
| R7 / CA9 | integração | `emissao.rs` |
| R8 / CA10 | unitário | `nfe-pdf::danfe` |
| R10 / CA11 | integração | `emissao.rs` |
| R3 / CA12 | manual | roteiro de homologação |

## Riscos e mitigação
- **XML byte a byte (CA2):** a mudança no fim do `det` mantém a ordem das tags. O golden e os testes da dispensa provam.
- **Paginação do DANFE:** `Linha::Info` quebra e mede como o texto corrido, então a altura do item não muda.

## Rollback
Reverter a versão do app. A versão anterior ignora a coluna nova e o campo extra das linhas. As notas autorizadas ficam com o `procNFe` gravado.

## Decisões que viram ADR
- Nenhuma.
