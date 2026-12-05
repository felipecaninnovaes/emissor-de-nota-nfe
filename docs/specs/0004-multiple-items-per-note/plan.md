# 0004 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Abordagem

O limite de 1 item está em três camadas:
- `DadosNfe.item: Item` no `nfe-xml` (`nfe.rs:152`, com `det nItem="1"` fixo em `:442`);
- `FormularioEmissao` do app (`emissao/montagem.rs:31-44`), gravado como JSON em `nota.formulario`;
- `DadosDanfe` do `nfe-pdf` (`danfe.rs:55-62`), que lê só o primeiro `det` (`:128`) e desenha uma página.

**1. `nfe-xml`: lista de itens e cálculo por item** (`crates/nfe-xml/src/nfe.rs`)
- **Lista.** `DadosNfe.item: Item` vira `itens: Vec<Item>`, com `const MAX_ITENS: usize = 990`.
  - Erro novo `NfeInvalida::QuantidadeDeItens` (lista vazia ou acima de 990), conferido em `validar()` (`:278`).
  - A validação de texto por item (`:319-322`) passa a rodar num laço.
- **Cálculo.** Função pública nova `calcular_valores(&DadosNfe) -> Result<Valores, NfeInvalida>`. Ela devolve `Valores { itens: Vec<ValoresItem>, totais }`; cada `ValoresItem` tem `v_prod`, `v_ibs_uf`, `v_ibs_mun`, `v_ibs` e `v_cbs`.
  - Por item, usa `valor_do_item` (`:219`) e `aplicar_aliquota` (`:236`), como hoje.
  - Os totais são a soma exata dos itens, em `u128`, e o `vNF` é a soma dos `vProd`.
  - Uma soma acima de `MAX_VALOR_CENTAVOS` (`:205`) gera `ValorGrandeDemais("vNF")`.
  - Um item com `vProd` 0 gera `ValorZero`.
- **Geração.** `gerar_nfe` (`:359`) usa `calcular_valores` e escreve um `det` por item, com `nItem` de 1 a n (`:441-505`).
  - `ICMSTot`, `IBSCBSTot` e `detPag/vPag` (`:508-587`) recebem os totais.
  - Para 1 item, os números e a ordem dos elementos não mudam. O teste de referência `xml_da_fase_0_nao_muda` (`:716`) prova isso.
- **CLI.** O `nfe-poc` (`config.rs:296`) passa `itens: vec![self.item()?]`. O TOML e o comportamento não mudam.
- **Exemplo.** `dados_de_exemplo()` continua com 1 item. Os testes que mexem em `d.item` passam a mexer em `d.itens[0]`.

**2. App: formulário em lista** (`crates/app/src/emissao/montagem.rs`, `servicos/notas.rs`)
- **Formulário.** `FormularioEmissao` perde `produto_id`, `quantidade` e `preco_unitario`. No lugar, ganha `itens: Vec<LinhaEmissao>`, e cada `LinhaEmissao` tem `produto_id`, `quantidade` e `preco_unitario` (em camelCase, como hoje).
- **Montagem.** `servicos::notas::montar` (`:78-106`) carrega o produto de cada linha. `montagem::montar` (`:128`) recebe `&[Produto]` na ordem das linhas. As validações abaixo ficam antes de reservar número, e as de linha levam o prefixo `"linha N: …"`:
  - lista vazia: "adicione pelo menos um item";
  - mais de 990 linhas;
  - produto repetido;
  - produto inativo ou de outro emitente (`:142-144`);
  - quantidade e preço por `decimal_e4` (`nfe-core/cadastro.rs:282`);
  - valor da linha que dá R$ 0,00.
- **Revisão.** `Revisao.item` vira `itens: Vec<ItemRevisao>`.
  - Cada `ItemRevisao` ganha `valor_centavos`.
  - A `Revisao` ganha `ibs_centavos` e `cbs_centavos`.
  - Os tributos da revisão saem de `nfe_xml::calcular_valores`, e não mais do `tributo()` duplicado (`:104-106`). Assim a revisão e o XML não divergem (CA8).
- **Totais e detalhe.** O `valor_total_centavos` da nota é o `vNF`. `DetalheNota` ganha `quantidade_itens` (R7), tirado do formulário.
- **Confirmação e reenvio.** `confirmar` e `reenviar` não mudam de fluxo. O reenvio relê o cadastro atual de cada produto (R5), como o `montar` já faz.

**3. `nfe-db`: migração `0007_formulario_itens.sql`** (0001 a 0006 intactas)
- **Execução.** A migração roda pelo `sqlx::migrate!` (`nfe-db/src/lib.rs:86`), numa transação própria. Se ela falha, o cofre não abre e a versão 0007 não fica registrada.
- **Conferência.** Uma tabela temporária com `CHECK (ok = 1)` recebe um `INSERT … SELECT` que confere cada `nota.formulario`: `json_valid` e o tipo de `produtoId`, `quantidade` e `precoUnitario`. Um formulário fora do formato quebra o CHECK, e a migração inteira volta.
- **Reescrita.** Um único `UPDATE`:
  ```sql
  UPDATE nota SET formulario = json_set(
    json_remove(formulario, '$.produtoId', '$.quantidade', '$.precoUnitario'),
    '$.itens',
    json_array(json_object('produtoId', …, 'quantidade', …, 'precoUnitario', …))
  )
  ```
  O JSON1 já vem no SQLCipher embutido, e o teste da migração prova isso.

**4. Interface** (`crates/app/ui/index.html`, `js/emitir.js`, `js/notas.js`, `estilo.css`)
- **Linhas.** O formulário de emissão troca os campos de item por uma tabela de linhas. Cada linha tem produto (`select`), quantidade, preço, o valor da linha e o botão Remover. "Adicionar item" fica desabilitado na 990ª linha.
- **Valores na tela.** O valor da linha e o total são calculados em JS com `BigInt` sobre os valores com 4 casas, meio para cima, como o `valor_do_item`. São só informativos: a revisão é que vale.
- **Revisão.** Mostra uma tabela com todas as linhas (código, descrição, NCM, unidade, quantidade, preço e valor), o total, os tributos e o IBS e a CBS totais.
- **Reenvio.** `corrigirEReenviar` recria as linhas a partir de `formulario.itens`. Uma linha cujo produto não está entre os ativos fica marcada com "produto desativado ou de outro emitente: troque ou remova". O servidor recusa o envio mesmo assim.
- **Detalhe.** O detalhe da nota mostra a quantidade de itens.
- **Estilo.** Só classes, sem `style=`, por causa da CSP (lição da spec 0003). As classes novas ficam no `estilo.css`.

**5. `nfe-pdf`: DANFE com folhas** (`crates/nfe-pdf/src/danfe.rs`)
- **Leitura.** `DadosDanfe` troca os `item_*` por `itens: Vec<ItemDanfe>`, e `ler` (`:104`) percorre todos os `det`.
- **Quebra de texto.** Função pura nova `quebrar(texto, largura, medir) -> Vec<String>`. Ela quebra nos espaços e parte a palavra maior que a coluna. `medir` é um `Fn(&str) -> f32`; em produção, `Fonte::largura` (`fontes.rs:34`).
- **Paginação.** Função pura nova `paginar(itens, medir) -> Vec<Folha>`. Ela distribui as linhas, de altura variável, entre a área de itens da 1ª folha e a das folhas de continuação. Os limites ficam em constantes nomeadas.
- **Desenho.** `gerar_danfe` (`:341`) abre uma página por folha.
  - A 1ª folha traz todos os quadros, como hoje.
  - As seguintes trazem o cabeçalho: emitente, DANFE/nº/série e a chave com o código de barras.
  - Os itens são desenhados com uma linha de cabeçalho de colunas e depois as linhas de valor.
  - "Folha X/Y" fica no quadro DANFE.
  - A marca d'água de homologação aparece em todas as folhas.
- **Dependências.** Nenhuma nova: o `krilla` já faz várias páginas.

**6. Documentação** (R9)
- `CHANGELOG.md`, em `[Unreleased]`.
- `docs/architecture.md`: formulário em lista e DANFE paginado.
- `docs/roteiro-app-homologacao-sp.md`: um passo com 3 ou mais itens (CA14, executado pelo usuário).

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| IBS/CBS calculado sobre o total e rateado | A spec (R2) pede o arredondamento por item e os totais como soma, que é o que a SEFAZ confere. |
| Serde que aceita o formulário antigo, sem migração | A spec pede migração (R6), e dois formatos vivos complicam o reenvio. |
| Migração em Rust fora do `sqlx::migrate!` | Exigiria um mecanismo novo de versão. O SQL com JSON1 e o CHECK resolve o caso numa transação. |
| Valor da linha calculado por comando IPC a cada tecla | Faz chamadas demais com 990 linhas. O `BigInt` em JS dá o mesmo valor, e a revisão confirma. |
| Ler o PDF nos testes para contar folhas | Exigiria uma dependência nova. O teste fica na paginação pura e no PDF gerado; as páginas são contadas nos bytes se o krilla não comprimir os objetos de página. |

## Contratos alterados
- **`nfe-xml`:** `DadosNfe.itens: Vec<Item>`, `NfeInvalida::QuantidadeDeItens` e `calcular_valores`/`Valores` públicos. A API interna quebra e a CLI se ajusta; o XML de 1 item não muda.
- **JSON de `nota.formulario`:** `{…, "itens":[{"produtoId","quantidade","precoUnitario"}]}`. A migração 0007 converte os registros antigos.
- **IPC:** o `FormularioEmissao` e a `Revisao` mudam de forma, e o `DetalheNota` ganha `quantidadeItens`. Os comandos mantêm os nomes.
- **`nfe-pdf`:** `DadosDanfe.itens`. `gerar_danfe` mantém a assinatura.
- **Sem mudança:** `nfe-cert`, `c14n.rs`, `assinatura.rs`, `escrita.rs`, `nfe-sefaz`, a CLI, as migrações 0001 a 0006 e as ADRs 0005 e 0009.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R1 / CA1 | referência byte a byte + testes da CLI | `nfe-xml::nfe::tests::xml_da_fase_0_nao_muda`, `nfe-poc/tests/*` |
| R1 / CA2 | unitário | `nfe-xml::nfe::tests::recusa_zero_ou_991_itens` |
| R1, R2 / CA3, CA4 | `xmllint` (`#[ignore]`, `just test-xml`) | `nfe-xml::nfe::tests::valida_no_xsd_oficial` (3 itens e 990 itens) |
| R2 / CA5 | unitário | `nfe-xml::nfe::tests::totais_sao_soma_dos_itens` (3 × R$ 0,33) |
| R2 / CA6 | unitário | `nfe-xml::nfe::tests::soma_acima_do_teto_recusada` |
| R3 / CA7 | integração | `app/tests/emissao.rs::linhas_invalidas_recusadas_sem_reservar` |
| R3, R4 / CA8 | integração | `app/tests/emissao.rs::revisao_com_tres_linhas` (compara com o XML gerado) |
| R3 / CA9 | integração com `SefazSimulada` | `app/tests/emissao.rs::autorizada_com_tres_itens` |
| R5 / CA10, CA11 | integração | `app/tests/reconciliacao.rs::{reenvio_troca_itens, reenvio_com_produto_desativado}` |
| R6 / CA12 | integração: migrador só com 0001 a 0006, depois o completo | `nfe-db/tests/migracao_formulario.rs` (inclui JSON inválido, que falha sem registrar a versão 7); `app/tests/reconciliacao.rs::rejeitada_antiga_reenviada` |
| R7 | integração | `app/tests/emissao.rs` (`quantidade_itens` no detalhe) |
| R8 / CA13 | unitário (puro) + geração do PDF | `nfe-pdf::danfe::tests::{um_item_uma_folha, tres_folhas_em_ordem, quebra_descricao_longa, item_no_fim_da_folha, gera_pdf_de_varias_folhas}` |
| Desempenho (990 itens) | integração | `app/tests/emissao.rs` com 990 linhas e `ValidadorAceita`; DANFE de 990 itens no `nfe-pdf` |
| R3, R9 / CA14 | manual (usuário) | `docs/roteiro-app-homologacao-sp.md` |

Os construtores de formulário dos testes existentes mudam: `emissao.rs:14`, `reconciliacao.rs:16`, `fluxo_emissao.rs:25` e `exportar.rs:16,135`. O `Cenario` (`tests/comum/mod.rs:154`) ganha um helper para cadastrar vários produtos.

## Riscos e mitigação
- **Rejeição por soma divergente.** Os totais somam os mesmos valores escritos nos `det`, sem recalcular. CA5 e CA14 conferem.
- **JSON1 ausente no SQLCipher embutido.** O teste da migração falha cedo. Se faltar, a migração passa a ser em Rust, com ADR.
- **990 itens:** um XML de ~1 MB. Assinatura, `xmllint` e DANFE rodam fora da thread da janela, como hoje, e há teste de que terminam.
- **Tabela de 990 linhas no DOM.** As linhas são simples e a tabela não é redesenhada inteira a cada tecla.
- **CSP.** Ela bloqueia `style=`, então só classes.

## Rollback
Não há Produção: basta reverter os commits. A migração 0007 é só para frente, e o banco de homologação pode ser recriado.

## Decisões que viram ADR
- Nenhuma: tudo cabe nas ADRs 0004, 0005 e 0009. Se o JSON1 faltar e a migração precisar ser em Rust → ADR.
