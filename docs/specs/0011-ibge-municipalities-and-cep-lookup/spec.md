# 0011 — Município pela tabela do IBGE e "Não sei o CEP"

- **Status:** aprovada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-11
- **ADRs relacionados:** [0004](../../adr/0004-repositorio-separado-com-crates-copiados.md), [0007](../../adr/0007-copy-db-vault-and-app-from-nfse.md)

## Contexto e problema
No cadastro do emitente e do destinatário, o endereço tem dois campos para o município: o nome, digitado à mão, e o código IBGE, também digitado (`index.html`, `empresa-municipio`/`empresa-ibge` e `dest-municipio`/`dest-ibge`). Quem cadastra precisa saber ou pesquisar o código de 7 dígitos fora do app. O Rust confere só o formato, a UF e o dígito verificador (`CodigoMunicipio::parse`). O nome é texto livre e vai assim para o `xMun` da NF-e, com erro de digitação ou sem acento.

Quem não sabe o CEP também não tem saída no app: a consulta de CEP (spec 0010) precisa do CEP. A função que busca o CEP pelo nome da rua no ViaCEP (`cep::buscar_por_endereco`) já está no app, copiada do NFS-e, mas nenhum comando nem tela a usa.

O Emissor de NFS-e resolve os dois casos:
- o campo de município é um só, com busca por nome ou código numa tabela do IBGE embutida (`nfse-core/src/municipios.rs`, DTB 2025, e `ligarCampoMunicipio` em `componentes.js`), e mostra "Nome/UF" abaixo do campo;
- "Não sei o CEP" abre a busca pelo nome da rua.

## Objetivos
- Escolher o município pelo nome, sem saber o código, e gravar sempre o código e o nome oficiais.
- Achar o CEP pelo nome da rua sem sair do app.

## Fora de escopo
- **Outras UFs:** emitente e destinatário continuam só de SP. A tabela vem inteira, mas a busca mostra só a UF do formulário.
- **Corrigir cadastros antigos:** emitentes e destinatários já gravados ficam com o nome que têm até serem editados e salvos. Nada muda nas notas já emitidas.
- **Município em outros lugares** (local de entrega, retirada, transporte): a NF-e do app não tem esses grupos.
- **Atualizar a tabela** automaticamente ou por download: ela vem no binário e muda com uma nova versão do app.
- **Consulta de CEP por outros serviços** além do ViaCEP.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Tabela embutida:** o `nfe-core` embute a tabela de municípios do IBGE (código de 7 dígitos, nome oficial e UF) da DTB 2025, com a mesma fonte e o mesmo conteúdo da tabela do Emissor de NFS-e, e informa de que arquivo da DTB ela veio. | obrigatório |
| R2 | **Busca de município:** a busca recebe o termo e a UF. Com só dígitos (pontos, hífens e espaços ignorados), devolve os municípios da UF cujo código começa com eles. Com texto, devolve os da UF cujo nome contém todas as palavras do termo, sem diferenciar acento, maiúscula nem pontuação ("embu guacu" acha "Embu-Guaçu"), na ordem: nome igual ao termo, nome que começa com ele, palavra que começa com ele, o resto; empate pelo nome. Até 30 resultados. Termo vazio não devolve nada. | obrigatório |
| R3 | **Campo de município:** no cadastro do emitente e do destinatário, os campos "Município" e "Código IBGE do município" viram um campo só, de busca (combobox, como os da spec 0010), que aceita nome ou código. Escolhido um município, o campo guarda o código e mostra abaixo dele "Nome/UF". Digitar um código de 7 dígitos que está na tabela também mostra "Nome/UF". Código que não está na tabela da UF mostra "Município não encontrado na tabela do IBGE de SP". | obrigatório |
| R4 | **Nome oficial ao salvar:** ao salvar o emitente ou o destinatário, o Rust confere o código na tabela da UF e grava o nome oficial da tabela no lugar do nome digitado. Código com dígito verificador válido, mas fora da tabela da UF, é recusado com "município não está na tabela do IBGE (DTB 2025)", junto do campo. | obrigatório |
| R5 | **Cadastro antigo na edição:** ao abrir um emitente ou destinatário gravado, o campo mostra o código gravado e, abaixo, o "Nome/UF" da tabela. Se o nome gravado é diferente do oficial, uma dica diz que ele será trocado pelo oficial ao salvar. | obrigatório |
| R6 | **CEP e CNPJ preenchem o município:** a consulta de CEP e a de CNPJ (spec 0010) põem no campo de município o código que vier, e o "Nome/UF" aparece abaixo, com as mesmas regras de não apagar o que já foi digitado. | obrigatório |
| R7 | **"Não sei o CEP":** abaixo do campo de CEP do emitente e do destinatário, o botão "Não sei o CEP" abre um diálogo com: a UF do formulário (só leitura, hoje SP); a cidade, num campo de busca na tabela (R2), que já vem com o município do formulário, se houver; e o nome da rua, digitado. "Buscar" consulta o ViaCEP com UF, nome oficial da cidade e rua, e lista as ruas encontradas (logradouro, bairro, cidade/UF e CEP), até 50. Escolher uma fecha o diálogo, põe o CEP no campo e dispara a consulta de CEP (spec 0010), que preenche o endereço. | obrigatório |
| R8 | **Validação da busca de CEP:** "Buscar" exige a cidade escolhida na tabela e pelo menos 3 letras do nome da rua (limite do ViaCEP), com o erro junto do campo. Sem resultado: "Nenhum CEP encontrado. Confira a cidade e tente menos palavras do nome da rua." Com 50: aviso para escrever mais do nome. Item sem logradouro aparece como "CEP geral da cidade". Falha de conexão: aviso no diálogo, sem fechá-lo. | obrigatório |
| R9 | **Documentação:** `docs/architecture.md` (tabela de municípios no `nfe-core`; ViaCEP também recebe UF, cidade e rua na busca de CEP, quando a pessoa clica em "Buscar"), `CHANGELOG.md` `[Unreleased]` e a origem da tabela (arquivo da DTB e como foi gerada). | obrigatório |

## Critérios de aceite
Os critérios de regra (tabela, busca, gravação) viram testes sem janela. Os de interface (*manual*) entram na conferência manual da pessoa responsável, em homologação.

- **CA1 (R1)** — Dado a tabela embutida, quando é carregada, então tem 5.571 municípios, 645 de SP, todos com código de 7 dígitos cujos 2 primeiros são o `cUF` da UF, e a fonte é `RELATORIO_DTB_BRASIL_2025_MUNICIPIOS.xls`; `3550308` é "São Paulo"/SP.
- **CA2 (R2)** — Dado a UF SP, quando se busca "ribeirao preto", "35.434", "3543402" e "embu guacu", então a primeira resposta é Ribeirão Preto nos três primeiros e Embu-Guaçu no último; "RIBEIRÃO" devolve os 8 "Ribeirão …" de SP em ordem de nome (Ribeirão Bonito primeiro), sem "Ribeira"; "3543" devolve os de código começando com 3543, em ordem de código (Ribeirão Branco primeiro); nenhuma resposta é de outra UF.
- **CA3 (R2)** — Dado a UF SP, quando se busca "bom jesus" (que existe em outras UFs) ou "5300108" (Brasília), então não vem nenhum município de fora de SP; termo vazio ou só pontuação não devolve nada; nenhuma busca devolve mais de 30.
- **CA4 (R4)** — Dado um destinatário salvo com município "sao paulo" e código `3550308`, quando é gravado, então o nome gravado é "São Paulo"; o mesmo para o emitente.
- **CA5 (R4)** — Dado o código `3550307` (dígito errado), quando se salva, então a recusa é a de hoje (dígito verificador); dado um código de 7 dígitos de SP com dígito verificador válido e fora da tabela, quando se salva, então é recusado com a mensagem de R4 e nada é gravado.
- **CA6 (R4)** — Dado um destinatário gravado antes desta spec com o nome "S. Paulo", quando uma nota é emitida para ele sem editá-lo, então o `xMun` é "S. Paulo", como hoje; depois de editar e salvar, a nota seguinte sai com "São Paulo".
- **CA7 (R7)** — Dado a busca de CEP com UF SP, cidade "São Paulo" e rua "Paulista", quando o serviço do app monta a consulta, então a URL é a do ViaCEP com UF, cidade e rua codificadas no caminho; com a resposta `{"erro": true}` ou que não é lista, a lista volta vazia; a resposta com 50 itens vira 50 resultados.
- **CA8 (R8)** — Dado o comando da busca de CEP, quando recebe rua com menos de 3 letras, cidade fora da tabela da UF ou UF diferente de SP, então recusa sem consultar o ViaCEP.
- **CA9 (R3, R5, R6)** *manual* — Dado o cadastro de destinatário, quando a pessoa digita "campinas" no município e escolhe na lista, então aparece "Campinas/SP" abaixo do campo; digitando `3509502`, o mesmo; consultando um CEP de Campinas, o campo e a descrição se preenchem; editando um destinatário antigo com nome diferente do oficial, aparece a dica de troca.
- **CA10 (R7, R8)** *manual* — Dado o cadastro de emitente sem CEP, quando a pessoa clica em "Não sei o CEP", escolhe a cidade, digita parte da rua e busca, então vê a lista de ruas; escolher uma preenche o CEP e o endereço; rua com 2 letras mostra o erro junto do campo sem consultar.

## Casos de borda e erros
- **Município com nome repetido em SP e em outra UF** (ex.: "Bom Jesus dos Perdões" e homônimos): a busca filtra pela UF, então não há ambiguidade.
- **Nome com apóstrofo ou hífen** ("Santa Bárbara d'Oeste", "Embu-Guaçu"): a busca ignora a pontuação; o nome gravado é o oficial, com a pontuação.
- **Código digitado com pontuação** ("35.503-08"): tratado como código.
- **CEP de outra UF** num destinatário (só SP hoje): a consulta preenche o código; salvar recusa pela UF, como hoje.
- **ViaCEP fora do ar ou lento** na busca por rua: aviso no diálogo depois do tempo limite de 10 s; o diálogo continua aberto para tentar de novo.
- **Duas buscas seguidas no diálogo:** só a resposta da última aparece.
- **Cidade grande com muitas ruas parecidas** (50 resultados): aviso para escrever mais do nome.

## Invariantes (o que não pode mudar)
- O que vai no XML da NF-e é o código e o nome gravados no cadastro; para as mesmas entradas, os XMLs são os mesmos de hoje, byte a byte.
- Cadastros já gravados e notas já emitidas não mudam sem a pessoa editar e salvar.
- `CodigoMunicipio::parse` continua conferindo formato, UF e dígito verificador; a tabela é uma conferência a mais.
- Nenhuma migração nova; as existentes não são editadas.
- A consulta de CEP por CEP e a de CNPJ continuam como a spec 0010 definiu.
- A CLI `nfe-poc` não muda. `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).

## Restrições
- **Tamanho e carga:** a tabela fica no binário (cerca de 135 KB) e é lida uma vez, na primeira busca; a busca responde em menos de 50 ms.
- **Privacidade:** a busca de CEP manda ao ViaCEP só a UF, o nome da cidade e o texto da rua, e só quando a pessoa clica em "Buscar"; o diálogo diz isso.
- **Origem dos dados:** a tabela é a da DTB do IBGE, copiada do Emissor de NFS-e com a fonte registrada; o gerador acompanha a cópia ou fica documentado como regenerar.
- **Interface:** HTML/CSS/JS sem bundler; o combobox da spec 0010 é reaproveitado.

## Questões em aberto
- [ ] **Cópia da tabela e do gerador:** copiar `municipios.rs`, `dados/municipios.tsv` e o exemplo `gerar_municipios` do `nfse-core` para o `nfe-core`, e se isso entra na regra de cópias da [ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md) (o gerador lê o `.xls` da DTB e pode trazer dependência nova). Decidir no `/plan`.
- [ ] **Nome gravado vs. formulário:** o formulário continua mandando o nome (vindo da tabela) ou só o código, com o Rust preenchendo o nome; decidir no `/plan` sem mudar o que é gravado.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
