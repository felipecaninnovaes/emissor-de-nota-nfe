# 0019 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Respostas às questões em aberto da spec
- **Formato do JSON do Siscomex.** Baixado em 18/12/2026 do download público do Portal Único (`portalunico.siscomex.gov.br/classif/api/publico/nomenclatura/download/json?perfil=PUBLICO`, 3,1 MB). É um objeto com `Data_Ultima_Atualizacao_NCM` (`"Vigente em 18/12/2026"`), `Ato` (`"Resolução Gecex nº 948/2026"`) e `Nomenclaturas`: 15.157 entradas com `Codigo` (com pontos: `01`, `01.01`, `0101.2`, `0101.21.00`), `Descricao`, `Data_Inicio`, `Data_Fim` e o ato de início. Níveis pelo número de dígitos: 2 (96 capítulos), 4 (957), 5 (1.024), 6 (1.661), 7 (903) e 8 (10.516 códigos). Todas as entradas têm `Data_Fim` `31/12/9999`, ou seja, o arquivo traz só os vigentes; o gerador mesmo assim descarta o que não está vigente na data da tabela. As descrições têm marcação HTML (`<i>`, `<sup>`, `<sub>`), que o gerador tira.
- **Tamanho do TSV.** Estimado em 1,5 a 2 MB com as descrições compostas; sem compactação. A medida real fica em "Notas de desvio" do `tasks.md`.
- **Ajustes na R2** (decididos com a pessoa responsável, no Histórico da spec): entra também a subposição de 1º nível (5 dígitos, `0101.2` "- Cavalos:"), e sai o ponto final de cada nível.

## Abordagem

### 1. Gerador (R3)
`crates/nfe-core/examples/gerar_ncm.rs`: `cargo run -p nfe-core --example gerar_ncm -- <ncm.json> [saída.tsv]`, com saída padrão `crates/nfe-core/dados/ncm.tsv`. Lê com o `serde_json` (já dependência de desenvolvimento). A regra fica numa função pura, `gerar_tsv(json) -> Result<(String, usize), String>`, testada no próprio exemplo: o `Cargo.toml` do `nfe-core` declara `[[example]] name = "gerar_ncm"` com `test = true`, para os testes rodarem no `cargo test --workspace`.
- Nível pelo número de dígitos do código sem pontos; o capítulo (2) não entra.
- Texto limpo: marcação HTML fora, espaços colapsados (nada de tab ou quebra no TSV), hifens e espaços do começo fora, `:` e `.` do fim fora.
- Código de 8 dígitos: os textos dos prefixos de 4, 5, 6 e 7 dígitos que existem, mais o próprio, juntos por " › ", pulando o texto igual ao último mantido.
- Vigência: só entra quem tem `Data_Inicio ≤ data da tabela ≤ Data_Fim`.
- Cabeçalho `# data: DD/MM/AAAA` e `# ato: …`; linhas `código\tdescrição` em ordem de código. Campo ausente ou data fora do formato: erro com o nome do campo.

### 2. Tabela no `nfe-core` (R1, R2, R4)
`crates/nfe-core/src/ncm.rs` (`pub mod ncm`) e `crates/nfe-core/dados/ncm.tsv`, no molde de `municipios.rs` (`OnceLock`, `por_codigo` por busca binária):
- `ItemNcm { codigo, descricao }` (`Serialize`), `data()`, `ato()`, `itens()`, `por_codigo()`, `descricao()`.
- `buscar(termo, limite)`: só dígitos (com `.`, `-` e espaço) → códigos que começam com eles; texto → descrição com todas as palavras; nos dois casos em ordem de código; vazio ou só pontuação → nada.
- O `normalizar` de `municipios.rs` vai para `texto.rs` (`normalizar_busca`), sem mudar o comportamento, e serve aos dois.
- `Ncm::parse` não muda.

### 3. App (R4, R7, R8)
- `servicos/consultas.rs`: `buscar_ncm(termo) -> NcmBusca { data, ato, itens }`, até 30, sem sessão (como `buscar_municipios`: não lê dado do usuário). Comando `buscar_ncm`, registrado no `generate_handler!`.
- `servicos/cadastros.rs`: `ProdutoComNcm { #[serde(flatten)] produto, descricao_ncm }` (`descricaoNcm` no JSON) nas respostas de `listar_produtos`, `buscar_produtos`, `produtos_por_id` e `salvar_produto`. O `nfe-db` e a montagem não mudam.

### 4. Interface (R5, R6, R7, R8)
- `index.html`: o NCM do diálogo de produto ocupa a linha (`c12`), num `.busca.campo-ncm` com `.resultados`, sem `maxlength` nem `inputmode="numeric"`, e com `#prod-ncm-descricao` (`aria-live`) embaixo.
- `componentes.js`: `ligarCampoNcm(campo, ajuda)`, no molde de `ligarCampoMunicipio` (sequência contra respostas fora de ordem, `ligarCombobox`); opção com o código formatado e a descrição; escolher põe o código formatado no campo. Com 8 dígitos: a descrição ou "NCM não encontrado na tabela do Siscomex de <data>; confira o código".
- `cadastros.js`: liga o campo; `abrirProduto` descreve o NCM ao abrir (editar e copiar); a lista põe `title` com a descrição no NCM.
- `emitir.js`: a linha pequena da opção de produto ganha "NCM 6109.10.00 · <descrição>".

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Descrição do NCM dentro do `Produto` do `nfe-db` | A leitura do banco e a emissão passariam a carregar a tabela; a spec quer a emissão independente dela. |
| Gerador num binário ou crate à parte | Mais um alvo para um arquivo que muda poucas vezes por ano; o exemplo usa o que já existe. |
| Compactar o TSV | Dependência nova para ~2 MB. |
| Ordenar a busca por relevância, como a de municípios | A spec pede ordem de código, que mostra a hierarquia junta. |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `nfe-core/examples/gerar_ncm.rs`, `Cargo.toml` | gerador e seus testes | R2, R3 |
| `nfe-core/src/{ncm,texto,municipios,lib}.rs`, `dados/ncm.tsv` | tabela e busca | R1, R2, R4 |
| `app/src/servicos/{consultas,cadastros}.rs`, `comandos.rs`, `main.rs` | comando e descrição nas respostas | R4, R7, R8 |
| `app/ui/{index.html,estilo.css,js/componentes.js,js/cadastros.js,js/emitir.js}` | campo, lista e emissão | R5 a R8 |
| `docs/architecture.md`, `CHANGELOG.md` | documentação | R9 |

## Contratos alterados
- **`nfe-core`:** módulo `ncm` (`ItemNcm`, `data`, `ato`, `itens`, `por_codigo`, `descricao`, `buscar`).
- **App:** comando novo `buscar_ncm`; as respostas de produto ganham `descricaoNcm` (`null` fora da tabela). O formulário é o mesmo.
- **Sem mudança:** `Ncm::parse`, `nfe-db`, migrações, montagem e XML, CLI `nfe-poc`, `nfe-cert`, `c14n.rs`, `assinatura.rs`, `escrita.rs`.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R2, R3 / CA2 | unitário | exemplo `gerar_ncm` (`test = true`) |
| R1, R2, R4 / CA1, CA3, CA4, CA5; desempenho | unitário | `nfe-core` `ncm::testes` |
| R4 (comando) | unitário | `emissor_nfe::servicos::consultas` |
| R7, R8 / CA6 | integração | `app/tests/cadastros.rs` |
| R5, R6, R7, R8 / CA7, CA8 | manual | conferência em homologação |

## Riscos e mitigação
- **Busca lenta no build de teste:** ~10 mil descrições; se passar de 50 ms, guardar as descrições normalizadas num texto só, com o início de cada item, e procurar nele.
- **Formato do JSON mudar:** o gerador falha com o nome do campo; os testes de CA1 travam a data e o ato da tabela embutida.
- **Enter no campo NCM não salva:** o `ligarCombobox` consome o Enter, como no município. Aceito.

## Rollback
Reverter os commits. Nada muda no banco nem no XML.

## Decisões que viram ADR
- Nenhuma: nada difícil de reverter.
