# 0020 — Importação de produtos por CSV

- **Status:** aprovada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-18
- **ADRs relacionados:** [0013](../../adr/0013-taxation-on-the-product.md) (tributação no produto)

## Contexto e problema
A Auto Elétrica emite hoje pelo Bling e vai passar para o nosso app. O cadastro de produtos do app só aceita um produto por vez, pelo diálogo. A pessoa teria que redigitar todos os produtos que já estão no Bling (98 no arquivo de referência, `docs/referencias/BLING/produtos_*.csv`). A [análise de requisitos](../../analise-de-requisitos.md) prevê a importação de produtos por planilha no MVP (RF-PRO-04).

O Bling exporta os produtos em CSV com 59 colunas. A [spec 0018](../0018-product-additional-information/spec.md) criou o campo de informações adicionais do produto, que corresponde à coluna "Informações Adicionais" do Bling. Na análise do arquivo de referência apareceram estes casos:
- 12 linhas sem código (o Bling exporta o código com uma tabulação no fim, `"7\t"`, e o código vazio como `"\t"`);
- 2 produtos com preço 0,00;
- NCM com pontos (`8512.20.22`);
- unidade com acento (`PÇ`).

O resto das colunas (estoque, fornecedor, custos, dimensões, GTIN vazio, CEST) não tem lugar no nosso cadastro.

O layout desse CSV passa a ser o **layout padrão do programa** para importar produtos: o Bling é uma ferramenta consolidada, e quem vem dele importa a exportação sem mexer no arquivo. Por isso a interface, as mensagens e o código falam em "CSV de produtos", sem citar o Bling; ele aparece só como referência do layout.

## Objetivos
- A pessoa escolhe um CSV de produtos no layout padrão (o mesmo da exportação do Bling) e vê, antes de gravar, o que vai entrar, com o motivo de cada problema.
- A prévia deixa corrigir as linhas, inclusive digitar o código que falta, desmarcar linhas e decidir se os códigos já cadastrados são ignorados ou atualizados.
- A gravação é tudo ou nada.

## Fora de escopo
- **CEST, GTIN/EAN, estoque, custo, fornecedor, peso, dimensões e demais colunas do Bling:** são lidas e descartadas.
- **Outros formatos e origens:** XLSX, CSV de outros emissores, XML de NF-e de entrada (RF-PRO-05) e exportação de produtos.
- **Emitente do Regime Normal (CRT 3):** a importação é bloqueada (R2).
- **Conferência do NCM pela tabela do Siscomex:** é a [spec 0019](../0019-ncm-lookup/spec.md); aqui o NCM só tem o formato conferido, como no cadastro de hoje.
- **Importar clientes (destinatários)** do Bling.
- **Variações do Bling como grupo:** cada linha é um produto, com o seu código; "Código Pai" e "Produto Variação" são ignorados.
- **CLI `nfe-poc`.**
- **Desfazer a importação:** depois de gravada, cada produto se edita ou desativa pelo cadastro, como hoje.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Entrada:** a tela de Produtos tem "Importar produtos (CSV)". O arquivo vem do seletor do sistema, no lado Rust (como o `.pfx`): a interface nunca recebe nem manda o caminho. Cancelar o seletor não faz nada. | obrigatório |
| R2 | **Regime:** a importação só vale para emitente do Simples (CRT 1, 2 e 4). Com CRT 3, o botão fica desabilitado com a explicação "o CSV de produtos não traz o CST do ICMS; cadastre os produtos do Regime Normal pelo diálogo", e o Rust recusa a leitura e a gravação com a mesma mensagem. | obrigatório |
| R3 | **Formato aceito:** <br>- UTF-8, com ou sem BOM;<br>- `;` como separador, campos entre aspas com aspas internas dobradas (`""`) e quebra de linha permitida dentro das aspas;<br>- fim de linha CRLF ou LF;<br>- a 1ª linha é o cabeçalho, e as colunas são achadas pelo nome, em qualquer ordem.<br>As colunas obrigatórias são "Código", "Descrição", "Unidade", "NCM" e "Preço"; "Origem", "Situação" e "Informações Adicionais" são opcionais. O arquivo é recusado inteiro, com a mensagem do motivo, quando:<br>- passa de 10 MB ou de 10.000 linhas de dados;<br>- não é UTF-8 válido;<br>- falta uma coluna obrigatória (a mensagem a nomeia);<br>- uma linha tem um número de campos diferente do cabeçalho (a mensagem dá o número da linha);<br>- não tem nenhuma linha de dados. | obrigatório |
| R4 | **De-para:** cada linha de dados vira um produto, mantendo o número da linha no arquivo:<br>- **Código:** o texto sem os espaços e tabulações das pontas.<br>- **Descrição:** o texto sem os espaços das pontas.<br>- **Unidade:** o texto sem os espaços das pontas.<br>- **NCM:** como vier (o `Ncm::parse` já aceita pontos).<br>- **Preço:** quando o texto tem vírgula, os pontos são tirados antes (`1.234,56` → `1234,56`).<br>- **Origem:** de 0 a 8; vazia ou ausente vira 0.<br>- **Situação:** "Inativo" (sem diferenciar maiúsculas) torna o produto desativado; qualquer outro valor torna o produto ativo.<br>- **Informações Adicionais:** o texto padrão da spec 0018.<br>A tributação dos produtos novos é o padrão do cadastro (CFOP 5102/6102, CSOSN 102, `cAtivSN` 01, IBS/CBS 000/000001). | obrigatório |
| R5 | **Validação:** cada linha é conferida com as regras do cadastro de hoje (`NovoProduto::de_formulario`, com o CRT do emitente). Também são erros:<br>- dois ou mais códigos iguais entre as linhas marcadas: o erro vai em todas elas, com os números das outras.<br>Os erros vêm por linha e por campo (`linha N: campo: motivo`), para a tela mostrá-los junto da célula. | obrigatório |
| R6 | **Código já cadastrado:** uma linha cujo código já existe no emitente, ativo ou desativado, é marcada como "já cadastrado" na prévia. Uma opção única da prévia decide o que fazer com todas essas linhas:<br>- **ignorar** (o padrão): o produto existente não muda;<br>- **atualizar:** descrição, NCM, unidade, preço, origem e informações adicionais vêm do arquivo. A tributação e a situação (ativo ou desativado) do produto existente ficam como estão.<br>O código digitado ou corrigido na prévia é conferido do mesmo jeito. | obrigatório |
| R7 | **Prévia:** depois de ler o arquivo, a tela mostra uma grade com uma linha por produto: o número da linha no arquivo, uma caixa "importar" e os campos código, descrição, unidade, NCM, preço, origem, situação e informações adicionais, todos editáveis.<br>- Também mostra a marca "já cadastrado" e os erros junto da célula.<br>- Todas as linhas começam marcadas.<br>- O resumo diz quantos produtos são novos, quantos serão atualizados, quantos serão ignorados, quantos estão desmarcados e quantos têm erro.<br>- Um filtro mostra só as linhas com erro.<br>- "Conferir" valida de novo as linhas como estão na grade e atualiza erros e resumo. | obrigatório |
| R8 | **Gravação:** "Importar" manda as linhas da grade e a opção de R6 ao Rust, que valida tudo de novo, inclusive o código já cadastrado no momento da gravação.<br>- Com qualquer erro numa linha marcada, nada é gravado, e os erros voltam para a grade.<br>- Sem erro, numa transação só: cria os produtos novos (desativados quando a situação manda), atualiza ou ignora os já cadastrados conforme a opção, e grava a auditoria.<br>- As linhas desmarcadas não são gravadas.<br>- O resultado diz quantos produtos foram criados, atualizados e ignorados.<br>- Se nenhuma linha estiver marcada, "Importar" fica desabilitado. | obrigatório |
| R9 | **Auditoria e privacidade:** cada produto criado ou atualizado gera o mesmo registro de auditoria do cadastro pelo diálogo (`produto_cadastrado`, `produto_editado`), e a importação gera um registro `produtos_importados` com as quantidades. O caminho e o nome do arquivo nunca vão para a auditoria nem para o log. A auditoria também não leva descrição nem informações adicionais. | obrigatório |
| R10 | **Depois de importar:** a lista e a busca de produtos (spec 0010) mostram os produtos novos sem reabrir o app, e eles podem ser escolhidos na emissão, com o texto padrão preenchendo a linha (spec 0018). | obrigatório |
| R11 | **Documentação:** passo no [roteiro do app](../../roteiro-app-homologacao-sp.md) (importar um CSV exportado do Bling, digitar um código que falta, corrigir um preço 0,00, importar de novo com "ignorar" e com "atualizar", emitir com um produto importado), `docs/architecture.md` (leitor do CSV e fluxo de prévia e gravação) e `CHANGELOG.md` `[Unreleased]`. | obrigatório |

## Critérios de aceite
Os critérios de regra viram testes sem janela. Eles usam um CSV sintético no formato do Bling, versionado nos testes, com:
- as 59 colunas;
- BOM e CRLF;
- tabulação no código e um código vazio;
- NCM com pontos;
- preço com milhar;
- `PÇ`;
- um produto inativo;
- um preço 0,00;
- informações adicionais preenchidas.

O arquivo real do Bling não entra nos testes. Os critérios marcados *manual* entram no roteiro.

- **CA1 (R3, R4)** — Dado o CSV sintético, quando é lido, então:
  - cada linha vira um produto com o número da linha;
  - o código vem sem a tabulação;
  - o NCM vem com 8 dígitos;
  - `1.234,56` vira 1234,56;
  - `PÇ` é mantido;
  - a origem vazia vira 0;
  - o produto inativo vem desativado;
  - as informações adicionais vêm normalizadas.
- **CA2 (R3)** — Dado um CSV com as colunas em outra ordem, LF no lugar de CRLF, sem BOM e com um campo entre aspas com `""` e uma quebra de linha dentro, quando é lido, então os produtos são os mesmos de CA1 para as mesmas linhas, e o campo vem com a aspa e a quebra.
- **CA3 (R3)** — Dado um arquivo sem a coluna "NCM", um arquivo em Windows-1252, um arquivo com uma linha de campos a menos, um arquivo só com o cabeçalho e um arquivo de 10.001 linhas de dados, quando cada um é lido, então é recusado inteiro com a mensagem do motivo: a coluna que falta, a codificação, o número da linha, o arquivo vazio e o limite.
- **CA4 (R5, R7)** — Dado o CSV sintético, quando é lido, então:
  - a linha sem código tem o erro `linha N: código:`;
  - a de preço 0,00 tem o erro `linha N: preço unitário:`;
  - as outras não têm erro.

  Depois de digitar o código e o preço nessas linhas e "Conferir", elas ficam sem erro. Com duas linhas marcadas com o mesmo código, as duas recebem o erro, com o número da outra.
- **CA5 (R6, R8)** — Dado um emitente com o produto de código "7" (tributação com CSOSN 101 e desativado) e um CSV com "7" de outra descrição e preço:
  - com "ignorar", o produto "7" não muda;
  - com "atualizar", a descrição, o NCM, a unidade, o preço, a origem e as informações adicionais passam a ser as do arquivo, e o CSOSN 101 e a situação desativado ficam.
- **CA6 (R8)** — Dado uma grade com uma linha marcada com erro, quando se importa, então nenhum produto é gravado e os erros voltam. Desmarcada essa linha, a importação grava as outras numa transação só, e o resultado traz as quantidades de criados, atualizados e ignorados. A linha desmarcada não é gravada.
- **CA7 (R8)** — Dado que outro produto com o código de uma linha foi cadastrado entre a prévia e a gravação, quando se importa, então essa linha segue a opção de R6 (ignorada ou atualizada), e nada é duplicado.
- **CA8 (R4, R8)** — Dado o CSV sintético importado num emitente CRT 1, quando os produtos são lidos do banco, então:
  - os novos têm CFOP 5102/6102, CSOSN 102, `cAtivSN` 01 e IBS/CBS 000/000001;
  - o inativo está desativado;
  - um produto importado com informações adicionais preenche a linha da emissão (spec 0018) e sai no `infAdProd`.
- **CA9 (R2)** — Dado um emitente CRT 3, quando se pede a leitura ou a gravação, então a importação é recusada com a mensagem de R2, e nada é gravado.
- **CA10 (R9)** — Dada uma importação gravada, quando se lê a auditoria, então há um registro por produto criado ou atualizado e um `produtos_importados` com as quantidades. Nenhum registro contém o caminho ou o nome do arquivo, a descrição ou as informações adicionais.
- **CA11 (R1, R7, R10)** *manual* — Com o CSV exportado do Bling:
  - a prévia mostra os 98 produtos, com as 12 linhas sem código e os 2 preços 0,00 marcados com erro;
  - digitar os códigos ou desmarcar essas linhas e corrigir os preços libera "Importar";
  - os produtos aparecem na lista e na busca da emissão;
  - importar o mesmo arquivo de novo com "ignorar" não muda nada.

## Casos de borda e erros
- **Seletor cancelado:** nada acontece (R1).
- **Arquivo com BOM e cabeçalho entre aspas:** lido normalmente (R3).
- **Coluna desconhecida ou repetida:**
  - uma coluna desconhecida é ignorada;
  - uma coluna obrigatória repetida faz o arquivo ser recusado, com o nome da coluna.
- **Linha em branco no fim do arquivo:** é ignorada. Uma linha em branco no meio conta como linha com campos a menos (R3).
- **Origem fora de 0 a 8:** erro na linha (R5).
- **Situação vazia:** o produto fica ativo.
- **Código corrigido na prévia que bate com um produto já cadastrado:** passa a seguir a opção de R6.
- **Código que bate com o de um produto desativado:** é "já cadastrado". Com "atualizar", o produto continua desativado.
- **O mesmo arquivo importado duas vezes:** com "ignorar", a segunda importação não cria nada; com "atualizar", reescreve os mesmos dados.
- **Cofre bloqueado ou emitente trocado entre a prévia e a gravação:** a gravação é recusada, como os outros comandos de cadastro, e nada é gravado.
- **Falha no meio da gravação:** a transação desfaz tudo, sem importação pela metade.
- **Arquivo grande (até 10.000 linhas):** a grade usa o filtro de R7 para achar as linhas com erro.

## Invariantes (o que não pode mudar)
- As regras de validação do produto são as do cadastro pelo diálogo (`NovoProduto::de_formulario`); a importação não aceita nada que o diálogo recusaria.
- A tributação de um produto já cadastrado nunca muda pela importação.
- Nada muda nas notas emitidas nem nos formulários guardados.
- O caminho do arquivo fica no lado Rust; a interface só recebe as linhas lidas.
- O XML da NF-e não muda: um produto importado gera o mesmo XML de um produto cadastrado pelo diálogo com os mesmos dados.

## Restrições
- Sem dependência nova: o leitor do CSV fica no projeto (o formato é pequeno e conhecido). Se o `/plan` concluir que uma crate compensa, isso vira um ADR, com a justificativa de licença.
- Os dados dos produtos ficam só no banco cifrado. O arquivo é lido uma vez para a memória e não é copiado nem guardado.
- Limites de 10 MB e 10.000 linhas, para a leitura e a grade não travarem o app.

## Questões em aberto
- Nenhuma.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-18 | Criação | Pedido da pessoa responsável: importar os produtos do Bling para migrar para o app |
| 2026-12-18 | Status → aprovada | Aprovação da pessoa responsável |
| 2026-12-18 | R9: `produto_atualizado` → `produto_editado` | O `/plan` viu que a edição pelo diálogo grava `produto_editado`; R9 pede o mesmo registro do diálogo |
| 2026-12-18 | Layout padrão do programa: título, objetivo, R1 ("Importar produtos (CSV)") e R2 ("o CSV de produtos não traz…") sem o nome do Bling | A pessoa responsável: o layout do Bling vira o padrão do programa, por ser de uma ferramenta consolidada; o Bling fica só como referência |
