# 0020 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Abordagem
A importação tem três partes. O app lê o CSV e faz o de-para. O `nfe-db` confere as linhas e grava tudo numa transação só. A interface mostra a prévia. A regra de validação é uma só, `NovoProduto::de_formulario`, e roda na prévia, no "Conferir" e de novo dentro da transação da gravação.

**1. Leitor do CSV do Bling (`crates/app/src/csv_produtos.rs`, novo; R3, R4).**
O módulo é puro, sem disco: recebe os bytes já lidos e devolve as linhas ou o motivo da recusa.
- `registros(texto) -> Result<Vec<Registro>, ErroArquivo>`: um leitor de CSV pequeno, com `;` como separador, campos entre aspas, `""` dentro das aspas e quebra de linha dentro das aspas. Aceita CRLF e LF. Cada `Registro` guarda o número da linha física onde começa (o cabeçalho é a linha 1, a 1ª linha de dados é a 2). As linhas em branco do fim são descartadas.
- `ler(bytes) -> Result<Vec<LinhaImportacao>, ErroArquivo>`, nesta ordem:
  - recusa acima de 10.000 linhas de dados;
  - `String::from_utf8` (o arquivo em Windows-1252 é recusado aqui) e tira o BOM;
  - acha as colunas pelo nome, sem os espaços das pontas e sem diferenciar maiúsculas. Coluna desconhecida é ignorada. Coluna obrigatória ausente ou repetida recusa o arquivo, com o nome dela;
  - recusa a linha com outro número de campos, com o número dela, e o arquivo sem linha de dados;
  - faz o de-para de R4 em cada linha.
- **De-para (R4):**
  - código, descrição e unidade com `trim()`, que também tira a tabulação;
  - NCM como veio;
  - no preço, os pontos saem só quando há vírgula;
  - origem vazia vira `"0"`;
  - situação: `"inativo"` (sem diferenciar maiúsculas) vira `ativo = false`;
  - informações adicionais com `nfe_core::normalizar_texto_livre`.
- O leitor não valida o produto: a validação é do passo 2, para a regra ficar num lugar só.
- O limite de 10 MB é conferido pelo serviço (passo 3) antes de ler o arquivo, como o teto do `.pfx` em `servicos/certificados.rs:69`.

**2. Conferência e gravação no `nfe-db` (`crates/nfe-db/src/importacao.rs`, novo; R2, R5, R6, R8, R9).**
- Tipos que vão pelo IPC (camelCase):
  - `LinhaImportacao { linha, importar, codigo, descricao, unidade, ncm, preco, origem, ativo, informacoes_adicionais }`, todos os campos de texto como a grade mostra;
  - `ModoExistente { Ignorar, Atualizar }`, com `Ignorar` como padrão;
  - `ErroLinha { linha, campo, motivo }`, que se exibe como `linha N: campo: motivo`. O `campo` é o de `ErroCadastro` (`código`, `preço unitário`, `NCM`, `origem`…), e a interface o usa para pôr o erro junto da célula;
  - `Previa { linhas: Vec<LinhaConferida { linha, ja_cadastrado, erros }>, resumo: Resumo { novos, atualizados, ignorados, desmarcados, com_erro } }`.
- `conferir(linhas, crt, existentes, modo) -> Previa`, puro:
  - CRT 3 é recusado antes, com a mensagem de R2;
  - cada linha vira um `FormularioProduto`, só com os campos que o CSV traz (a tributação fica ausente, então vale o padrão de R4), e passa por `NovoProduto::de_formulario(f, crt)`;
  - os códigos iguais entre as linhas marcadas dão erro em todas elas, com o número das outras;
  - `ja_cadastrado` quando o código (sem as pontas) está em `existentes`.

  Todas as linhas são conferidas, para a grade mostrar os erros, mas só as marcadas contam em `com_erro` e bloqueiam a gravação.
- `Banco::conferir_importacao(empresa_id, linhas, modo) -> Previa`: lê o CRT e os códigos do emitente, inclusive os desativados, e chama `conferir`.
- `Banco::importar_produtos(empresa_id, linhas, modo) -> Resultado<Desfecho>`, com `Desfecho::Gravado(Importados { criados, atualizados, ignorados })` ou `Desfecho::ComErros(Previa)`. Numa transação `BEGIN IMMEDIATE`:
  - lê de novo o CRT e os códigos existentes (CA7) e roda `conferir`. Se houver erro numa linha marcada, desfaz a transação e devolve `ComErros`;
  - **produto novo:** usa a mesma inserção do `cadastrar_produto`. Ela é extraída para `inserir_produto_em(tx, empresa_id, &NovoProduto) -> id`, e `cadastrar_produto` passa a chamá-la. Quando a situação manda, o produto fica com `ativo = 0`. Cada um grava `produto_cadastrado`, com o mesmo detalhe de hoje;
  - **já cadastrado, com "atualizar":** um `UPDATE` só de `descricao`, `ncm`, `unidade`, `preco_e4`, `orig`, `informacoes_adicionais` e `atualizado_em`. CFOP, CSOSN, CST, IBS/CBS, `cAtivSN` e `ativo` não entram (R6, invariante). Grava `produto_editado`, o registro da edição pelo diálogo (`produtos.rs:527`);
  - **já cadastrado, com "ignorar":** só conta;
  - no fim, grava `produtos_importados` com `criados N, atualizados N, ignorados N`, sem caminho nem nome de arquivo, sem descrição e sem informações adicionais (R9).

**3. Serviço e comandos do app (`crates/app/src/servicos/importacao.rs`, novo; `comandos.rs`, `main.rs`; R1, R2, R8, R9).**
- `ler_arquivo(estado, empresa_id, caminho: &Path) -> R<Option<Previa>>`, chamado só pelo lado Rust:
  - recusa logo o emitente CRT 3, sem abrir o arquivo;
  - confere o tamanho pelo `metadata` (10 MB) e lê o arquivo uma vez para a memória;
  - chama `csv_produtos::ler` e depois `Banco::conferir_importacao` com o modo padrão;
  - devolve as linhas lidas e a prévia, sem o caminho.
- `escolher_csv_produtos(empresa_id)` abre o seletor com o filtro `csv`, do mesmo jeito que `escolher_certificado` (`comandos.rs:190`), e chama `ler_arquivo` com o caminho. Seletor cancelado devolve `None`. O caminho não vai para o `Estado`, porque o arquivo é lido uma vez só.
- `conferir_importacao(empresa_id, linhas, modo)` e `importar_produtos(empresa_id, linhas, modo)` repassam ao banco. Depois de gravar, o serviço registra um `tracing::info!` só com o `empresa_id` e as quantidades.

**4. Interface (`index.html`, `js/importacao.js` novo, `js/cadastros.js`; R1, R2, R7, R8, R10).**
- Na tela Produtos, o botão "Importar produtos (CSV)". Fica desabilitado com `crtAtual() === 3`, com a explicação de R2 no `title` e num texto de ajuda.
- A prévia é um painel da tela Produtos:
  - o resumo, a opção "códigos já cadastrados: ignorar / atualizar" e o filtro "só com erro";
  - a grade editável, paginada de 100 em 100 (o mesmo `desenharPaginacao`), porque 10.000 linhas de inputs travariam a janela;
  - os botões "Conferir", "Importar" e "Cancelar".
- A grade guarda as linhas em memória. Editar uma célula não chama o Rust: "Conferir" chama, e trocar a opção também, porque o resumo depende dela.
- O erro aparece junto da célula pelo `campo`, com o mesmo estilo dos erros do formulário (spec 0010, R15).
- "Importar" fica desabilitado sem nenhuma linha marcada. Com `ComErros`, a grade recebe os erros novos. Com `Gravado`, mostra o resultado, fecha a prévia e recarrega a lista. A busca da emissão já lê do banco a cada termo, então mostra os novos sem reabrir o app (R10).

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Crate `csv` | Dependência nova para um formato pequeno e conhecido; a spec pede leitor próprio, e o leitor cabe em ~100 linhas com testes |
| Leitor do CSV no `nfe-core` ou no `nfe-db` | Só o app importa (a CLI está fora de escopo), e o `nfe-db` é a camada do banco; o leitor puro no app se testa sem janela do mesmo jeito |
| Guardar o caminho no `Estado` e ler no "Importar" (como o `.pfx`) | O arquivo poderia mudar entre a prévia e a gravação, e a grade editada deixaria de valer; a spec pede uma leitura só, e a gravação usa as linhas da grade |
| Validar na interface | A regra ficaria duplicada em JS e divergiria de `de_formulario`; o "Conferir" chama o Rust |
| `atualizar_produto` para o modo "atualizar" | Ele grava a tributação inteira (`gravar_tributacao`), e a importação não pode mudá-la (R6) |
| Uma transação por produto | Quebraria o "tudo ou nada" de R8 |
| Devolver os erros da gravação como `Err(String)` | A grade precisa dos erros por linha e campo; `Desfecho::ComErros(Previa)` os leva estruturados |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `crates/app/src/csv_produtos.rs`, `lib.rs` | leitor do CSV e de-para | R3, R4 |
| `crates/app/tests/fixtures/produtos.csv` (+ variantes de CA2 e CA3 geradas nos testes) | CSV sintético de 59 colunas | CA1 a CA4, CA8 |
| `crates/nfe-db/src/importacao.rs`, `lib.rs` | tipos, `conferir`, `conferir_importacao`, `importar_produtos` | R2, R5, R6, R8, R9 |
| `crates/nfe-db/src/produtos.rs` | `inserir_produto_em` extraída de `cadastrar_produto` | R8 |
| `crates/nfe-db/tests/importacao.rs` | testes do banco | CA4 a CA10 |
| `crates/app/src/servicos/importacao.rs`, `servicos/mod.rs`, `comandos.rs`, `main.rs` | leitura do arquivo, comandos | R1, R2, R8, R9 |
| `crates/app/tests/importacao.rs` | testes do serviço | CA1, CA3, CA4, CA8, CA9, CA10 |
| `crates/app/ui/index.html`, `js/importacao.js`, `js/cadastros.js`, `estilo.css` | botão, prévia e grade | R1, R2, R7, R8, R10 |
| `CHANGELOG.md`, `docs/architecture.md`, `docs/roteiro-app-homologacao-sp.md` | documentação | R11 |

## Contratos alterados
- **IPC (novos):**
  - `escolher_csv_produtos(empresaId) -> { linhas, previa } | null`;
  - `conferir_importacao(empresaId, linhas, modo) -> Previa`;
  - `importar_produtos(empresaId, linhas, modo) -> { gravado } | { comErros }`.

  Nenhum comando existente muda.
- **`nfe-db`:** o módulo público `importacao` e a função interna `inserir_produto_em`. `cadastrar_produto` continua igual por fora.
- **Banco:** sem migração. A importação usa as colunas que já existem, e a restrição `UNIQUE (empresa_id, codigo)` segura a duplicação mesmo se a conferência falhar.
- **Auditoria:** ação nova `produtos_importados`.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R3, R4 / CA1 | unitário | `csv_produtos::tests::ca1_csv_sintetico` |
| R3 / CA2 | unitário | `csv_produtos::tests::ca2_ordem_lf_sem_bom_e_aspas` (o campo com `""` e quebra fica numa coluna ignorada, "Descrição Complementar", e o teste do leitor confere o texto cru) |
| R3 / CA3 | unitário | `csv_produtos::tests::ca3_*` (sem NCM, Windows-1252, campos a menos, só cabeçalho, 10.001 linhas, coluna obrigatória repetida, linha em branco no meio e no fim) |
| R5, R7 / CA4 | unitário + integração | `importacao::tests` no `nfe-db` (duplicados, resumo); `app/tests/importacao.rs` com o CSV sintético e o "Conferir" depois da correção |
| R6, R8 / CA5 | integração | `nfe-db/tests/importacao.rs::ca5_*` (ignorar e atualizar mantendo CSOSN 101 e desativado) |
| R8 / CA6 | integração | `nfe-db/tests/importacao.rs::ca6_*` (erro não grava nada; desmarcada não entra) |
| R8 / CA7 | integração | `nfe-db/tests/importacao.rs::ca7_*` (produto cadastrado entre a prévia e a gravação, nos dois modos) |
| R4, R8 / CA8 | integração | `nfe-db/tests/importacao.rs::ca8_*` (tributação padrão, inativo); `app/tests/importacao.rs::ca8_*` (linha da emissão com o texto do produto importado sai no `infAdProd`) |
| R2 / CA9 | integração | `nfe-db/tests/importacao.rs::ca9_*` (gravação); `app/tests/importacao.rs::ca9_*` (leitura recusada sem abrir o arquivo) |
| R9 / CA10 | integração | `nfe-db/tests/importacao.rs::ca10_*` (registros e conteúdo); `app/tests/importacao.rs::ca10_*` (nome do arquivo temporário ausente da auditoria) |
| R1, R7, R10 / CA11 | manual | roteiro do app |
| Invariante (XML igual) | existente | o produto importado passa pela mesma montagem; o CA8 do app confere o `infAdProd` |

## Riscos e mitigação
- **Cabeçalho real do Bling:** o CSV sintético tem as 59 colunas copiadas só da 1ª linha do arquivo de referência (`docs/referencias/`, que o git ignora), sem nenhuma linha de dados. O roteiro (CA11) confere com o arquivo real.
- **Grade grande:** paginada de 100 em 100, com o filtro de R7. O JSON de 10.000 linhas tem poucos MB no IPC.
- **Duplicação por corrida:** a gravação reconfere dentro do `BEGIN IMMEDIATE`, e o `UNIQUE (empresa_id, codigo)` é a última barreira (se ele disparar, a transação desfaz tudo).
- **Refatoração de `cadastrar_produto`:** os testes atuais do cadastro (`nfe-db/tests/produtos.rs`, `app/tests/cadastros.rs`) passam sem mudar.

## Rollback
Reverter a versão do app. Não há migração. Os produtos importados são produtos comuns e continuam válidos na versão anterior.

## Divergência da spec
- R9 cita o registro `produto_atualizado`, mas a edição pelo diálogo grava `produto_editado` (`produtos.rs:527`). Como R9 pede "o mesmo registro de auditoria do cadastro pelo diálogo", o plano usa `produto_editado`. A spec é corrigida neste commit, com uma linha no histórico.

## Decisões que viram ADR
- Nenhuma: não entra dependência nova e o formato dos dados não muda.
