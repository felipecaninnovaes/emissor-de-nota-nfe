# 0019 — NCM pela tabela do Siscomex no cadastro de produto

- **Status:** aprovada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-17
- **ADRs relacionados:** [0004](../../adr/0004-repositorio-separado-com-crates-copiados.md), [0013](../../adr/0013-taxation-on-the-product.md)

## Contexto e problema
No cadastro de produto, o NCM é um campo de texto (`index.html`, `prod-ncm`) que o Rust só confere quanto ao formato: 8 dígitos, aceitando pontos (`Ncm::parse` em `nfe-core/src/cadastro.rs`). Quem cadastra precisa achar o código fora do app e não tem como conferir se o código digitado é o do produto. Um dígito trocado só aparece quando a SEFAZ rejeita a nota, ou nem isso, se o código errado existir.

A spec 0011 resolveu o mesmo problema para o município: a tabela do IBGE embutida (`nfe-core/src/municipios.rs`), um campo de busca por nome ou código (`ligarCampoMunicipio` em `componentes.js`) e o "Nome/UF" embaixo do campo. A Nomenclatura Comum do Mercosul é publicada pelo Siscomex como arquivo público, com a hierarquia completa (capítulo, posição, subposição, item e subitem).

## Objetivos
- Achar o NCM pela descrição da mercadoria sem sair do app.
- Conferir, ao cadastrar e ao emitir, que o NCM do produto é o que a pessoa pensa que é.

## Fora de escopo
- **Recusar NCM fora da tabela:** o app só avisa. A tabela embutida pode estar mais velha que um NCM novo, e quem tem a palavra final é a SEFAZ.
- **Atualizar a tabela pela internet:** a tabela vem no binário e muda com uma nova versão do app, entregue pelo atualizador (spec 0017).
- **Corrigir produtos já gravados:** nada muda no que está gravado nem nas notas emitidas.
- **Aviso de NCM fora da tabela na lista de produtos e na emissão:** lá a descrição só não aparece.
- **Outros dados da tabela:** unidade tributável (`uTrib`) por NCM, CEST, EX da TIPI, alíquotas e o capítulo na descrição composta.
- **Sugerir a descrição do produto ou a tributação** a partir do NCM.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Tabela embutida:** o `nfe-core` embute a tabela NCM vigente do Siscomex só com os códigos de 8 dígitos, cada um com a descrição composta (R2), e informa a data de atualização e o ato da tabela de onde ela veio. | obrigatório |
| R2 | **Descrição composta:** a descrição de cada código junta, separados por " › ", os textos da posição (4 dígitos), das subposições (5 e 6), do item (7) e do subitem (8) que existem para ele, sem marcação HTML, sem os hifens do começo nem os dois-pontos e o ponto do fim, e sem repetir um texto igual ao do nível anterior. O capítulo não entra. | obrigatório |
| R3 | **Gerador:** um exemplo do `nfe-core` (`gerar_ncm`) lê o JSON da tabela NCM baixado do Siscomex e escreve o TSV embutido, com a data e o ato no cabeçalho. Usa só dependências que o projeto já tem (o `serde_json` como dependência de desenvolvimento). O JSON baixado não é versionado. | obrigatório |
| R4 | **Busca de NCM:** com só dígitos (pontos, hifens e espaços ignorados), devolve os códigos que começam com eles. Com texto, devolve os códigos cuja descrição composta contém todas as palavras do termo, sem diferenciar acento, maiúscula nem pontuação. Nos dois casos, em ordem de código, até 30 resultados. Termo vazio ou só pontuação não devolve nada. | obrigatório |
| R5 | **Campo NCM no diálogo de produto:** o campo vira um campo de busca (combobox, como o de município da spec 0011) que aceita código ou texto. A lista mostra o código formatado (`6109.10.00`) e a descrição composta. Escolhido um código, o campo fica com ele e a descrição composta aparece embaixo do campo. Com 8 dígitos digitados que estão na tabela, a descrição também aparece. Com 8 dígitos fora da tabela, aparece "NCM não encontrado na tabela do Siscomex de <data>; confira o código" e o produto pode ser salvo. | obrigatório |
| R6 | **Produto gravado ou copiado:** ao abrir um produto para editar ou copiar (spec 0016), a descrição do NCM gravado aparece embaixo do campo, ou o aviso de R5. | obrigatório |
| R7 | **Lista de produtos:** na lista de produtos, o NCM de um código que está na tabela tem a descrição composta como dica (`title`). Código fora da tabela fica sem dica. | obrigatório |
| R8 | **Busca de produto na emissão:** cada opção da busca de produto na linha do item mostra, na linha pequena junto do preço, "NCM 6109.10.00 · <descrição composta>". Código fora da tabela mostra só "NCM 6109.10.00". | obrigatório |
| R9 | **Documentação:** `docs/architecture.md` (tabela NCM no `nfe-core`, origem e como regenerar pelo `gerar_ncm`) e `CHANGELOG.md` `[Unreleased]`. | obrigatório |

## Critérios de aceite
Os critérios de regra (tabela, descrição, busca, gerador) viram testes sem janela. Os de interface (*manual*) entram na conferência manual da pessoa responsável, em homologação.

- **CA1 (R1)** — Dado a tabela embutida, quando é carregada, então todos os códigos têm 8 dígitos, estão em ordem e não se repetem; a data e o ato são os do arquivo de origem; `61091000` está na tabela e `61091099` não.
- **CA2 (R2, R3)** — Dado um JSON pequeno de teste no formato do Siscomex com capítulo, posição, subposições de 5 e 6 dígitos, item e subitem (com hifens, dois-pontos, ponto final e marcação HTML nos textos, um subitem "-- Outros" e um nível com texto igual ao anterior), quando o gerador roda, então o TSV tem só os códigos de 8 dígitos, com a descrição composta de R2 (sem o capítulo, sem marcação, sem hifens, dois-pontos nem ponto final, sem o texto repetido), e a data e o ato no cabeçalho.
- **CA3 (R2)** — Dado a tabela embutida, quando se pega a descrição de `61091000`, então ela começa com o texto da posição 6109 e tem um " › " antes do texto da subposição.
- **CA4 (R4)** — Dado a tabela embutida, quando se busca "6109", "6109.10" e "61091000", então todos os resultados começam com esses dígitos e vêm em ordem de código; "61091000" devolve só ele.
- **CA5 (R4)** — Dado a tabela embutida, quando se busca "camisetas algodao" e "CAMISETAS ALGODÃO", então as duas devolvem os mesmos resultados, entre eles `61091000`, todos com as duas palavras na descrição; nenhuma busca devolve mais de 30; termo vazio, "-" ou "." não devolvem nada.
- **CA6 (R7, R8)** — Dado produtos com NCM `61091000` e `61091099`, quando a lista e a busca de produtos os devolvem, então o primeiro vem com a descrição composta e o segundo sem descrição; o NCM gravado não muda.
- **CA7 (R5, R6)** *manual* — Dado o diálogo de novo produto, quando a pessoa digita "camiseta algodao" no NCM e escolhe na lista, então o campo fica com o código e a descrição aparece embaixo; digitando `6109.10.00`, o mesmo; digitando `61091099`, aparece o aviso e "Salvar" grava o produto; editando ou copiando um produto gravado, a descrição aparece ao abrir.
- **CA8 (R7, R8)** *manual* — Dado um emitente com produtos, quando a pessoa passa o mouse no NCM da lista de produtos, então vê a descrição; na emissão, buscando o produto na linha do item, cada opção mostra o NCM e a descrição.

## Casos de borda e erros
- **NCM com pontuação** ("6109.10.00", "6109 10 00"): tratado como código na busca e na descrição embaixo do campo; o que é gravado continua sendo só os dígitos, como hoje.
- **Menos de 8 dígitos digitados:** a lista mostra os códigos que começam com eles; embaixo do campo não aparece nada até ter 8 dígitos. A validação de formato ao salvar continua a de hoje.
- **NCM criado depois da tabela embutida:** o aviso de R5 aparece e o produto é salvo; a nota sai normalmente.
- **NCM extinto que ainda está num produto gravado:** fica sem descrição e com o aviso ao abrir o produto; a emissão não muda (a SEFAZ é quem rejeita).
- **Texto que só bate com o capítulo** (que não entra na descrição composta): não acha. É uma limitação aceita.
- **Respostas fora de ordem** enquanto a pessoa digita: só vale a última, como no campo de município.

## Invariantes (o que não pode mudar)
- `Ncm::parse` continua conferindo só o formato; a tabela não recusa nada.
- O que é gravado no produto e o que vai no XML da NF-e não mudam: para as mesmas entradas, os XMLs são os mesmos de hoje, byte a byte.
- Nenhuma migração nova; as existentes não são editadas.
- A emissão não depende da tabela: um produto com NCM fora dela emite como hoje.
- A CLI `nfe-poc` não muda. `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).
- Os comandos de produto continuam aceitando o mesmo formulário; as respostas só ganham a descrição do NCM.

## Restrições
- **Tamanho e carga:** a tabela fica no binário (estimativa de 1 a 2 MB) e é lida uma vez, na primeira consulta; a busca responde em menos de 50 ms.
- **Privacidade e rede:** a busca e a descrição são locais; nada sai da máquina.
- **Dependências:** nenhuma nova; o `serde_json` do gerador é dependência de desenvolvimento do `nfe-core`, como já é hoje.
- **Origem dos dados:** a tabela é a NCM vigente publicada pelo Siscomex; o cabeçalho do TSV e o `docs/architecture.md` registram a data, o ato e como regenerar.
- **Interface:** HTML/CSS/JS sem bundler; o combobox das specs 0010 e 0011 é reaproveitado.

## Questões em aberto
- [x] **Formato e endereço do JSON do Siscomex:** respondida no [plano](plan.md#respostas-às-questões-em-aberto-da-spec). Era: conferir no `/plan`, com o arquivo baixado pela pessoa responsável, os nomes dos campos (código, descrição, datas de vigência, ato) e se o arquivo traz só códigos vigentes ou também os extintos (nesse caso, o gerador filtra pela data de fim).
- [x] **Tamanho real do TSV:** respondida no [plano](plan.md#respostas-às-questões-em-aberto-da-spec). Era: o tamanho com as descrições compostas; se passar muito de 2 MB, decidir no `/plan` se vale compactar.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-18 | R2 e CA2: entram a subposição de 1º nível (5 dígitos) e a retirada da marcação HTML e do ponto final de cada nível. | No JSON real, a subposição de 5 dígitos ("- Cavalos:") é o que diz de que é o código de 8 abaixo dela, e as descrições têm `<i>`, `<sup>` e `<sub>`; decidido com a pessoa responsável no `/plan`. |
| 2026-12-18 | Restrição de tamanho: a tabela tem 2,97 MB, não 1 a 2 MB; fica sem compactação, e o hook de arquivos grandes do pre-commit tem exceção para ela. | Medido no TSV gerado do JSON real; decidido com a pessoa responsável na implementação. |
