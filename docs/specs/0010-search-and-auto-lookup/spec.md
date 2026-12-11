# 0010 — Busca de destinatário e de produto e consulta automática de CNPJ e CEP

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-10
- **ADRs relacionados:** [0007](../../adr/0007-copy-db-vault-and-app-from-nfse.md)

## Contexto e problema
Com o app em Produção, quem emite reclama da interface, comparando com o Emissor de NFS-e:
- **Emissão:** o destinatário é um `<select>` com todos os destinatários do emitente, e cada linha de item é outro `<select>` com todos os produtos (`emitir.js`, `preencherEscolhas` e `opcoesProduto`). Com dezenas ou centenas de cadastros, achar o cliente ou o produto é rolar uma lista. No NFS-e, o tomador é um campo de busca por nome ou documento (`componentes.js`, `ligarCombobox` e `ligarBuscaTomador`), com "Cadastrar novo tomador" ali mesmo.
- **Telas Destinatários e Produtos:** listam tudo, sem busca nem páginas.
- **Consulta de CNPJ e de CEP:** só funciona clicando em "Consultar" ou "Buscar" (`empresas.js`, `cadastros.js`). No NFS-e (`consultas.js`), o CNPJ é consultado sozinho ao sair do campo, quando o nome ainda está vazio, e com Enter; o CEP, ao sair do campo com 8 dígitos. O NFS-e também avisa dentro do diálogo quando a situação na Receita não é "Ativa" e sugere o regime pelo retorno do Simples e do MEI.
- **Diálogos de cadastro:** o primeiro botão do formulário é "Cancelar", então Enter num campo aciona o Cancelar e fecha o diálogo, perdendo o que foi digitado. Esc e "Cancelar" fecham sem perguntar, mesmo com alterações. O erro que o Rust devolve aparece só no aviso geral do diálogo.

## Objetivos
- Achar destinatário e produto digitando parte do nome, do documento ou do código, na emissão e nas telas de cadastro.
- Preencher o cadastro pelo CNPJ e pelo CEP sem clique extra.
- Não perder o que foi digitado num diálogo por um Enter ou um Esc.

## Fora de escopo
- **Município pela tabela do IBGE** e **"Não sei o CEP"** (busca de CEP pelo nome da rua): spec 0011.
- **Destinatários de outros emitentes:** a busca é só no emitente escolhido; não há cópia nem vínculo entre emitentes.
- **Validação no navegador** (dígito verificador, formatos): continua só no Rust; a interface só formata ao sair do campo.
- **Busca na lista de Notas** (por número ou destinatário) e importação de cadastros por planilha.
- **Consulta de CPF** (a BrasilAPI só consulta CNPJ) e consulta da inscrição estadual (o retorno não traz a IE).
- **Esquema do banco:** sem migração; a busca usa as tabelas de hoje.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Regra de busca de destinatário:** um termo casa com o destinatário quando o nome, sem acento e sem diferenciar maiúsculas, contém o termo assim normalizado, ou quando o CPF/CNPJ começa com o termo só com letras e números (maiúsculas). Termo vazio casa com todos. Resultado em ordem de nome. | obrigatório |
| R2 | **Regra de busca de produto:** um termo casa com o produto quando o código começa com o termo (sem diferenciar maiúsculas) ou quando a descrição, sem acento e sem diferenciar maiúsculas, contém o termo assim normalizado. Termo vazio casa com todos. Resultado em ordem de código. | obrigatório |
| R3 | **Destinatário na emissão:** o `<select>` vira um campo de busca (padrão combobox, como no NFS-e) com os destinatários **ativos** do emitente escolhido que casam com o termo (R1), até 20, cada um com nome e documento formatado. Escolha por clique ou teclado (setas, Home/End, Enter; Esc fecha a lista). Com o campo vazio, seta para baixo ou clique mostra os 20 primeiros. O escolhido aparece como "Nome — documento" com o botão "Trocar". Sem nada escolhido, "Revisar" é recusado com a mensagem junto do campo. | obrigatório |
| R4 | **Cadastrar destinatário na emissão:** o link "Cadastrar novo destinatário", abaixo do campo, abre o diálogo de destinatário; salvo, ele fica escolhido na emissão. Cancelar não muda a emissão. | obrigatório |
| R5 | **Produto na linha de item:** o `<select>` de cada linha vira um campo de busca com os produtos **ativos** do emitente que casam com o termo (R2), até 20, cada um com código e descrição; com o campo vazio, seta para baixo ou clique mostra os 20 primeiros. Ao escolher, o campo mostra "código — descrição" e o preço unitário recebe o preço do produto. Continuam valendo o aviso de produto repetido, o de produto indisponível (reenvio de rejeitada com produto desativado), o total e o limite de 990 linhas. | obrigatório |
| R6 | **Cadastrar produto na linha:** a lista de resultados de cada linha termina com "Cadastrar novo produto…", que abre o diálogo de produto com a descrição já preenchida pelo termo digitado; salvo, o produto fica escolhido naquela linha, com o preço dele. | obrigatório |
| R7 | **Reenvio da rejeitada:** "Corrigir e reenviar" abre a emissão com o destinatário e os produtos da nota escolhidos nos campos de busca. Destinatário que não está mais ativo aparece escolhido com o aviso "Destinatário desativado ou de outro emitente: troque"; o produto, com o aviso de hoje. | obrigatório |
| R8 | **Telas Destinatários e Produtos:** campo de busca no topo, com as regras de R1 e R2, e páginas de 25 ("1 a 25 de 140 · página 1 de 6", com "Anterior" e "Próxima"; a paginação some com uma página só). "Mostrar desativados" continua valendo junto com a busca. Mudar o termo, o emitente ou "Mostrar desativados" volta à primeira página; se a página atual deixar de existir (cadastro desativado, busca mais curta), vai para a última que existe. | obrigatório |
| R9 | **Consulta automática de CNPJ:** no cadastro do emitente e do destinatário, ao sair do campo de CNPJ com 14 caracteres (letras e números) e o nome ou a razão social ainda vazios, o app consulta o CNPJ sozinho. Enter no campo de CNPJ consulta sempre. Durante a consulta, o botão mostra "Consultando…" e fica travado. A consulta preenche só os campos que vieram, sem apagar o que já foi digitado. Documento com 11 dígitos (CPF) não é consultado. O botão "Consultar" continua. A consulta automática que falha só avisa, sem bloquear o cadastro. | obrigatório |
| R10 | **Situação na Receita:** se a consulta trouxer situação diferente de "Ativa", o diálogo mostra uma faixa de atenção com a situação ("Situação cadastral na Receita: BAIXADA") até ser fechado ou até nova consulta com situação ativa. Não impede salvar. | obrigatório |
| R11 | **CRT sugerido:** no cadastro de um emitente **novo**, a consulta de CNPJ sugere o CRT: MEI → 4; optante do Simples (não MEI) → 1; não optante → 3; sem a informação → não muda. A regra fica no Rust (a consulta devolve o CRT sugerido). Na edição de um emitente cadastrado, o CRT não muda. | obrigatório |
| R12 | **Consulta automática de CEP:** no cadastro do emitente e do destinatário, ao sair do campo de CEP com 8 dígitos, o app consulta o CEP sozinho, preenche logradouro, bairro, município e código IBGE que vierem (sem apagar o que já foi digitado) e põe o foco no Número; se o CEP for geral da cidade (sem logradouro), avisa e põe o foco no Logradouro. Enter no CEP também consulta. O botão "Buscar" continua. | obrigatório |
| R13 | **Enter nos diálogos de cadastro** (emitente, destinatário, produto, certificado): Enter num campo salva o diálogo, nunca aciona "Cancelar"; no campo de CNPJ e no de CEP, consulta (R9, R12). Dentro de um texto longo, só Ctrl+Enter salva. | obrigatório |
| R14 | **Descartar alterações:** "Cancelar" e Esc num diálogo de cadastro com alterações perguntam "Descartar as alterações feitas?" ("Descartar" / "Continuar editando"); sem alterações, fecham direto. A pergunta é um diálogo do próprio app, não o `confirm()` do navegador. | obrigatório |
| R15 | **Erro junto do campo:** nos diálogos de cadastro, o erro do Rust que identifica o campo aparece embaixo daquele campo (com `aria-invalid` e o foco nele); os outros erros continuam no aviso geral. Corrigir o campo tira a marca. | obrigatório |
| R16 | **Máscaras ao sair do campo:** CPF/CNPJ (inclusive o CNPJ alfanumérico), CEP e telefone são formatados ao sair do campo, aceitando colar com ou sem pontuação; o que vai ao Rust e o que é gravado continuam iguais a hoje. Texto que não tem o tamanho esperado fica como foi digitado (a validação é do Rust). | obrigatório |
| R17 | **Emitir outra para este destinatário:** no detalhe de uma nota autorizada cujo destinatário está ativo no emitente atual, o botão "Emitir outra para este destinatário" leva à tela Emitir com o formulário limpo e esse destinatário escolhido. | obrigatório |
| R18 | **Documentação:** `docs/architecture.md` (BrasilAPI e ViaCEP: a consulta passa a sair também ao sair do campo, e para o destinatário; regra de busca), `CHANGELOG.md` `[Unreleased]`. | obrigatório |

## Critérios de aceite
Os critérios de regra (busca, paginação, CRT) viram testes de serviço sem janela. Os de interface (marcados *manual*) entram na conferência manual da pessoa responsável, em homologação, como nas specs 0008 e 0009: o app não tem testes de interface, e o agente não abre o app com o cofre real.

- **CA1 (R1)** — Dado os destinatários "José Ávila ME" (CNPJ 12.345.678/0001-95) e "Maria Souza" (CPF 123.456.789-09), quando se busca "avila", "ÁVILA", "12.345.678/0001", "1234567800", "souza" ou "123.456.789", então cada termo devolve só o destinatário que casa; "12345" devolve os dois (os dois documentos começam assim); "45678" não devolve nenhum (documento casa só pelo começo); termo vazio devolve os dois, em ordem de nome.
- **CA2 (R1)** — Dado um destinatário com CNPJ alfanumérico "12.ABC.345/01DE-35", quando se busca "12abc", então ele é devolvido.
- **CA3 (R2)** — Dado os produtos "P-001 Parafuso sextavado" e "A10 Arruela de pressão", quando se busca "p-0", "pressao", "PARAF" ou "a1", então cada termo devolve só o produto que casa; termo vazio devolve os dois em ordem de código.
- **CA4 (R3, R5)** — Dado um emitente com 30 destinatários e 30 produtos ativos e 5 de cada desativados, quando a busca da emissão roda com termo vazio, então devolve só ativos, no máximo 20, na ordem de R1 e R2; desativados nunca aparecem, nem quando casam com o termo.
- **CA5 (R3, R5)** — Dado dois emitentes com destinatários e produtos de nomes iguais, quando a busca roda para um deles, então só os dele aparecem.
- **CA6 (R8)** — Dado 60 destinatários (10 desativados), quando a lista pede a página 2 de 25 sem desativados, então vêm os itens 26 a 50 dos ativos e o total 50; com desativados, total 60; com um termo que casa com 3, página 0 com 3 itens e total 3; pedindo uma página além da última, vem vazia com o total certo. O mesmo para produtos.
- **CA7 (R11)** — Dado retornos da consulta de CNPJ com MEI verdadeiro, Simples verdadeiro e MEI falso, Simples falso, e sem informação, quando a consulta é feita, então o CRT sugerido é 4, 1, 3 e nenhum, respectivamente.
- **CA8 (R9, R10, R11, R12)** *manual* — Dado o cadastro de um emitente novo, quando a pessoa digita um CNPJ válido e sai do campo, então o diálogo se preenche sozinho (razão social, endereço, contato e CRT sugerido); digitando um CEP e saindo do campo, o endereço se preenche e o foco vai ao Número; com um CNPJ baixado, aparece a faixa de situação; editando um emitente existente, sair do CNPJ não consulta e o CRT não muda.
- **CA9 (R9, R16)** *manual* — Dado o cadastro de destinatário, quando a pessoa cola um CNPJ sem pontuação e sai do campo, então ele é formatado e consultado; com um CPF, é formatado e não consultado; com o nome já preenchido, sair do campo não consulta, e Enter no campo consulta.
- **CA10 (R3, R4, R7)** *manual* — Dado a emissão, quando a pessoa digita parte do nome ou do CNPJ de um destinatário, então a lista aparece e a escolha por teclado ou clique mostra "Nome — documento" com "Trocar"; "Cadastrar novo destinatário" salva e já deixa o novo escolhido; "Revisar" sem destinatário mostra o erro junto do campo; "Corrigir e reenviar" de uma rejeitada traz o destinatário escolhido.
- **CA11 (R5, R6)** *manual* — Dado uma linha de item, quando a pessoa digita parte da descrição e escolhe o produto, então o preço é preenchido e o total recalculado; "Cadastrar novo produto…" abre o diálogo com a descrição digitada e, salvo, deixa o produto na linha; escolher o mesmo produto em duas linhas mostra o aviso de repetido.
- **CA12 (R8)** *manual* — Dado as telas Destinatários e Produtos com mais de 25 cadastros, quando a pessoa busca e pagina, então a faixa "1 a 25 de N" e os botões seguem R8.
- **CA13 (R13, R14)** *manual* — Dado o diálogo de destinatário com campos preenchidos, quando a pessoa aperta Enter no Nome, então o diálogo salva (ou mostra o erro), e não fecha descartando; Esc ou "Cancelar" perguntam antes de descartar; sem alterações, fecham direto.
- **CA14 (R15)** *manual* — Dado um produto com NCM de 7 dígitos, quando a pessoa salva, então o erro do NCM aparece embaixo do campo NCM, com o foco nele; corrigido, a marca some.
- **CA15 (R17)** *manual* — Dado o detalhe de uma nota autorizada, quando a pessoa clica em "Emitir outra para este destinatário", então a tela Emitir abre limpa com o destinatário escolhido; com o destinatário desativado, o botão não aparece.

## Casos de borda e erros
- **Sem internet ou BrasilAPI fora do ar** na consulta automática: aviso curto ("não foi possível consultar o CNPJ; preencha à mão"), sem bloquear o diálogo nem marcar campo com erro.
- **Limite de consultas da BrasilAPI** (HTTP 429): o mesmo aviso; a consulta automática não tenta de novo sozinha.
- **Consulta que volta depois de o CNPJ ter sido trocado:** o resultado antigo é descartado (só vale a resposta da última consulta); o mesmo para o CEP.
- **Diálogo fechado durante a consulta:** o resultado não preenche o próximo diálogo aberto.
- **Busca que volta fora de ordem** (digitação rápida): só a resposta do último termo é mostrada.
- **Emitente trocado no topo** com a emissão aberta: destinatário e produtos escolhidos são descartados, como hoje.
- **Destinatário ou produto desativado** em outra tela depois de escolhido na emissão: a revisão no Rust recusa, como hoje, com o número da linha no caso do produto.
- **Termo com só pontuação** ("./-"): não casa por documento; casa por nome só se o nome contém esses caracteres.
- **Leitor de tela:** a quantidade de resultados é anunciada e o item ativo é indicado (`aria-activedescendant`), como no NFS-e.

## Invariantes (o que não pode mudar)
- O `FormularioEmissao` enviado ao Rust (`destinatarioId`, `itens` com `produtoId`, quantidade e preço) e as regras de revisão e confirmação são os mesmos de hoje.
- Os XMLs da NF-e, os eventos e os arquivos da pasta das notas são os mesmos, byte a byte, para as mesmas entradas.
- O que é gravado nos cadastros (documento só com letras e números, CEP e telefone só com dígitos) não muda; a validação continua no Rust (`nfe-core::cadastro`).
- Nenhuma migração nova; as existentes não são editadas.
- A consulta de CNPJ e de CEP continua mandando só o CNPJ ou o CEP; CPF nunca sai do computador.
- A CLI `nfe-poc` não muda. `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).

## Restrições
- **Desempenho:** a busca responde em menos de 200 ms com 5.000 destinatários ou produtos no emitente (pode filtrar em memória, como o NFS-e). A interface espera 200 ms de digitação antes de buscar.
- **Privacidade:** a consulta automática manda o CNPJ à BrasilAPI sem clique; a interface deixa claro (dica no campo) que só o CNPJ sai do computador.
- **Interface:** HTML/CSS/JS sem bundler; argumentos do `invoke` em camelCase; componentes do NFS-e (combobox, máscaras, diálogo de confirmação) adaptados, não reescritos do zero.
- **Acessibilidade:** combobox no padrão ARIA 1.2, como o do NFS-e.

## Questões em aberto
- [x] **Normalização sem acento:** `nfe-core::texto::sem_acento_minusculo`, adaptada do NFS-e, que também descarta os acentos combinantes (NFD).
- [x] **Campos dos erros do Rust:** cada diálogo tem um mapa do nome do campo no Rust para o do formulário; prefixo fora do mapa vai para o aviso geral. Documento e código repetidos e a senha do certificado passaram a vir com o campo.
- [x] **Paginação no banco ou em memória:** em memória, como no NFS-e; o teste com 5.000 destinatários fica abaixo de 200 ms.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-10 | Status → implementada; questões em aberto marcadas como resolvidas, com a decisão. Na implementação, a linha de item nova começa sem produto (a busca não traz mais a lista inteira) e "Revisar" com linha sem produto avisa na linha. | Fim do `/implement`; desvios em `tasks.md` |
