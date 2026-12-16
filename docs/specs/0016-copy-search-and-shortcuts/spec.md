# 0016 — Copiar nota e produto, busca nas Notas, copiar chave e atalhos da emissão

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-15
- **ADRs relacionados:** —

## Contexto e problema
Com o app em uso diário, faltam atalhos para o trabalho repetido:
- **Nota parecida com uma anterior:** quem vende os mesmos itens ao mesmo cliente monta a nota do zero toda vez. Hoje só existem "Corrigir e reenviar" (rejeitada, mesmo número) e "Emitir outra para este destinatário" (spec 0010, R17), que traz só o destinatário. A análise de requisitos já previa "Copiar" de autorizada (RF-EMI-12).
- **Produto parecido com outro:** variações do mesmo produto (tamanho, cor) repetem NCM, unidade e toda a tributação (spec 0013). O cadastro começa vazio, e o código é único por emitente (`UNIQUE (empresa_id, codigo)`).
- **Achar uma nota:** a tela Notas carrega todas as notas do emitente no ambiente e só filtra por situação. Não há busca por destinatário, número ou chave, nem por mês.
- **Chave e protocolo:** para colar a chave de acesso ou o protocolo em outro sistema, é preciso selecionar o texto à mão no detalhe da nota.
- **Teclado na emissão:** adicionar item e revisar exigem o mouse; a análise de requisitos previa Ctrl+I.

## Objetivos
- Emitir uma nota parecida com uma anterior sem redigitar itens, quantidades e preços.
- Cadastrar um produto parecido com outro sem redigitar a tributação.
- Achar uma nota pelo cliente, pelo número, pela chave ou pelo mês.
- Copiar chave e protocolo com um clique; adicionar item e revisar pelo teclado.

## Fora de escopo
- **Copiar destinatário** e copiar produto desativado.
- **Nota de devolução** a partir de uma nota (`finNFe=4`, `NFref`, CFOP invertido): é mudança fiscal, fica para outra spec.
- **Copiar nota incerta, enviando ou rejeitada que aceita reenvio** (esta continua com "Corrigir e reenviar").
- **Copiar entre emitentes:** a cópia é sempre no emitente da nota.
- **Paginação da lista de Notas**, busca pelo CPF/CNPJ do destinatário (a nota guarda só o nome) e período livre de/até.
- **Atalhos fora da tela Emitir** e atalhos configuráveis.
- **Esquema do banco:** sem migração nova.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Quando copiar uma nota:** o detalhe da nota mostra o botão "Copiar" quando a nota está autorizada, cancelada, denegada ou rejeitada sem reenvio, e tem o formulário guardado legível. Nas demais (enviando, incerta, rejeitada que aceita reenvio, formulário ilegível), o botão não aparece. A regra fica no Rust (`DetalheNota`). | obrigatório |
| R2 | **O que a cópia da nota traz:** "Copiar" fecha o detalhe e abre a tela Emitir, no modo de emissão normal (número novo, não é reenvio), com o destinatário, as linhas (produto, quantidade, preço unitário e CFOP da nota original), a natureza da operação, a forma de pagamento, "Venda a consumidor final" e as informações complementares da nota. Descrição, NCM, unidade e tributação vêm do cadastro atual do produto, como no reenvio. Nota guardada sem CFOP na linha (antes da spec 0013) ou sem informações complementares (antes da spec 0014) entra com o CFOP do produto para o destino e o texto vazio. | obrigatório |
| R3 | **Cadastro que mudou desde a nota:** destinatário desativado ou inexistente fica escolhido com o aviso "Destinatário desativado ou de outro emitente: troque"; produto desativado ou inexistente fica na linha com o aviso de produto indisponível de hoje. A revisão no Rust recusa como hoje até a pessoa trocar. | obrigatório |
| R4 | **Substituir a tela Emitir:** se a tela Emitir já tem destinatário escolhido ou alguma linha com produto, "Copiar" pergunta antes, no diálogo do app (`confirmar`): "Substituir o que está na tela Emitir pela cópia desta nota?" ("Substituir" / "Cancelar"). Cancelar não muda nada e mantém o detalhe aberto. Com a tela vazia, copia direto. Uma correção de rejeitada em andamento (reenvio) conta como tela preenchida e deixa de ser reenvio ao substituir. | obrigatório |
| R5 | **Ambiente diferente:** se a nota copiada é de um ambiente diferente do ambiente atual do emitente (ex.: nota de Homologação com o emitente em Produção), a tela Emitir mostra o aviso "Cópia de uma nota de Homologação: esta nota será emitida em Produção." (com os nomes dos ambientes certos) até a tela ser limpa ou emitida. A revisão continua mostrando o ambiente como hoje. | obrigatório |
| R6 | **Copiar produto:** na tela Produtos, cada produto ativo ganha o botão "Copiar", que abre o diálogo de produto como "Novo produto (cópia de \<código\>)" com todos os campos do original (descrição, NCM, unidade, preço, atividade no Simples, origem, CFOPs e tributação) e o **código vazio**, com o foco nele. Salvar cria um produto novo e ativo; o original não muda. Código repetido é recusado como hoje, com o erro junto do campo. "Cancelar" e Esc seguem a regra de descartar alterações (spec 0010, R14), contando como alteração só o que a pessoa mudou depois de abrir. | obrigatório |
| R7 | **Regra de busca das notas:** um termo casa com a nota quando (a) o nome do destinatário guardado na nota, sem acento e sem diferenciar maiúsculas, contém o termo assim normalizado; ou (b) o termo, só com dígitos, não vazio e com até 9 dígitos, é igual ao número da nota (zeros à esquerda ignorados); ou (c) o termo, tirando espaços, pontos e traços, tem 44 dígitos e é igual à chave de acesso da nota ou à chave de alguma tentativa dela. Termo vazio casa com todas. A regra fica no Rust. | obrigatório |
| R8 | **Filtro de mês:** a tela Notas ganha o filtro "Mês" com "Todos" e os meses que têm nota do emitente no ambiente escolhido, do mais recente para o mais antigo ("dezembro de 2026"), pelo mês da data de emissão gravada (horário de Brasília). Abre em "Todos". A lista de meses vem do Rust. | obrigatório |
| R9 | **Tela Notas:** campo de busca no topo ("Buscar por destinatário, número ou chave…"), que filtra 200 ms depois da digitação. Busca, mês e situação valem juntos. Trocar o ambiente ou o emitente volta o mês para "Todos" e mantém o termo. Sem resultado, a lista diz "Nenhuma nota com esses filtros." A ordem continua a de hoje (mais recente primeiro). | obrigatório |
| R10 | **Copiar chave e protocolo:** no detalhe da nota, a chave de acesso e o protocolo (quando houver) ganham um botão "Copiar" ao lado, que põe o valor só com dígitos na área de transferência e mostra o aviso curto "Chave copiada" ou "Protocolo copiado". Se a área de transferência falhar, o aviso de erro diz "Não foi possível copiar; selecione o texto e copie à mão." | obrigatório |
| R11 | **Atalhos na tela Emitir:** com a tela Emitir visível, a emissão disponível e nenhum diálogo aberto, Ctrl+I (⌘+I no macOS) adiciona uma linha de item e põe o foco no produto dela (respeitando o limite de 990 linhas e o aviso de hoje), e Ctrl+Enter (⌘+Enter) faz o mesmo que "Revisar", inclusive dentro do texto das informações complementares. Fora dessas condições, os atalhos não fazem nada. | obrigatório |
| R12 | **Ajuda dos atalhos:** a tela Emitir mostra, abaixo dos botões, a linha de ajuda "Atalhos: Ctrl+I adiciona item · Ctrl+Enter revisa" (com ⌘ no macOS). Os botões "Adicionar item" e "Revisar" mostram o atalho na dica (`title`) e em `aria-keyshortcuts`. | obrigatório |
| R13 | **Documentação:** `CHANGELOG.md` `[Unreleased]` e o roteiro de homologação do app com os passos de conferência manual desta spec. `docs/architecture.md` só se o plano criar comando ou serviço novo. | obrigatório |

## Critérios de aceite
Os critérios de regra viram testes de serviço sem janela (`crates/app/tests/`). Os de interface (marcados *manual*) entram na conferência manual da pessoa responsável, em homologação, como nas specs anteriores: o app não tem testes de interface, e o agente não abre o app com o cofre real.

- **CA1 (R1)** — Dado notas autorizada, cancelada, denegada, rejeitada sem reenvio, rejeitada com reenvio, incerta e enviando, todas com formulário guardado, quando se pede o detalhe, então `podeCopiar` é verdadeiro nas quatro primeiras e falso nas três últimas; numa autorizada com formulário ilegível, é falso.
- **CA2 (R2)** — Dado uma nota autorizada com duas linhas (quantidade, preço e CFOP próprios), natureza, pagamento, consumidor final e informações complementares, quando se pede o detalhe, então o formulário devolvido traz exatamente esses valores; e, ao emitir com esse formulário, a nota nova recebe o próximo número do emitente (não o da original) e a original não muda.
- **CA3 (R2)** — Dado um formulário guardado antes das specs 0013 e 0014 (linhas sem CFOP e sem informações complementares), quando se pede o detalhe, então o formulário vem com CFOP ausente e o texto vazio, sem erro.
- **CA4 (R6)** — Dado um produto com tributação completa, quando se salva um produto novo com os mesmos campos e outro código, então os dois existem, com os mesmos campos menos o código; com o mesmo código, é recusado com o erro no campo `codigo`.
- **CA5 (R7)** — Dado notas para "José Ávila ME" (número 12, chave K1) e "Maria Souza" (número 120, chave K2), quando se busca "avila", "ÁVILA", "souza", "12", "012", "120", K1, K1 com espaços a cada 4 dígitos, ou "", então cada termo devolve só as notas que casam: "12" e "012" devolvem só a de número 12 (número exato, não começo); K1 devolve só a primeira; "" devolve as duas.
- **CA6 (R7)** — Dado uma nota rejeitada reenviada (chave da primeira tentativa diferente da atual), quando se busca a chave da primeira tentativa, então a nota é devolvida.
- **CA7 (R7)** — Dado um termo com 10 ou mais dígitos que não são 44, quando se busca, então não casa por número nem por chave (só por nome, se o nome contiver esses dígitos).
- **CA8 (R8)** — Dado notas de um emitente em Produção emitidas em 2026-10-31T23:30-03:00, 2026-11-05 e 2026-12-01, e uma em Homologação em 2026-09-10, quando se pedem os meses de Produção, então vêm dezembro, novembro e outubro de 2026, nessa ordem (a de 31/10 23h30 em Brasília é outubro); os de Homologação, só setembro. Filtrando novembro, só a de 05/11 aparece.
- **CA9 (R7, R8)** — Dado dois emitentes com notas para destinatários de mesmo nome, quando se busca num deles, então só as notas dele aparecem.
- **CA10 (R1, R2, R3, R4, R5)** *manual* — Dado uma nota autorizada, quando a pessoa clica em "Copiar" com a tela Emitir vazia, então a tela Emitir abre com destinatário, itens, natureza, pagamento e informações complementares iguais, total igual, botão "Revisar" (não "Revisar o reenvio"), e a revisão mostra o próximo número. Com a tela Emitir preenchida, aparece a pergunta; "Cancelar" mantém tudo. Copiando uma nota cujo produto foi desativado, a linha mostra o aviso. Copiando uma nota de Homologação com o emitente em Produção, aparece o aviso de ambiente.
- **CA11 (R6)** *manual* — Dado a tela Produtos, quando a pessoa clica em "Copiar" num produto, então o diálogo abre como "Novo produto (cópia de P-001)", com tudo preenchido e o código vazio com foco; Esc sem mudar nada fecha direto; salvar com outro código cria o produto, e a lista mostra os dois. Produtos desativados não mostram "Copiar".
- **CA12 (R8, R9)** *manual* — Dado a tela Notas com notas em meses diferentes, quando a pessoa digita parte do nome, um número ou cola uma chave, e escolhe um mês e uma situação, então a lista mostra só as que casam com os três; trocar o ambiente volta o mês para "Todos".
- **CA13 (R10)** *manual* — Dado o detalhe de uma nota autorizada, quando a pessoa clica em "Copiar" ao lado da chave e cola num editor de texto, então aparecem os 44 dígitos; o mesmo para o protocolo; numa nota rejeitada sem protocolo, só a chave tem o botão.
- **CA14 (R11, R12)** *manual* — Dado a tela Emitir, quando a pessoa aperta Ctrl+I, então uma linha nova aparece com o foco no produto; Ctrl+Enter dentro das informações complementares abre a revisão; com o diálogo de produto aberto, ou em outra tela, os atalhos não fazem nada; a linha de ajuda e as dicas mostram os atalhos.

## Casos de borda e erros
- **Nota copiada de um emitente diferente do atual:** não acontece pela interface (a tela Notas é do emitente escolhido); se acontecer, a revisão no Rust recusa o destinatário e os produtos de outro emitente, como hoje.
- **Emissão indisponível** (sem certificado, sem responsável técnico, nota incerta bloqueando): "Copiar" ainda preenche a tela Emitir, que mostra o motivo da indisponibilidade como hoje; o atalho Ctrl+Enter não faz nada.
- **Emitente trocado no topo** depois de copiar: a tela Emitir é limpa como hoje, e o aviso de ambiente (R5) some.
- **Nota com 990 linhas:** copia todas; Ctrl+I respeita o limite.
- **Produto repetido na nota copiada:** não acontece (a revisão já impedia); se o formulário guardado tiver, o aviso de repetido de hoje aparece.
- **Busca com termo só de pontuação ou espaços:** não casa por número nem chave; casa por nome só se o nome contém esses caracteres.
- **Busca digitada rápido:** só o resultado do último termo é mostrado.
- **Área de transferência indisponível** (permissão negada pela webview): aviso de erro de R10, sem travar o detalhe.
- **Ctrl+I com o foco num campo de busca aberto** (lista de resultados visível): fecha a lista e adiciona a linha.

## Invariantes (o que não pode mudar)
- O `FormularioEmissao` enviado ao Rust e as regras de revisão, confirmação, numeração e reenvio são os mesmos de hoje; a cópia só preenche a tela.
- Os XMLs da NF-e, os eventos e os arquivos da pasta das notas são os mesmos, byte a byte, para as mesmas entradas.
- "Corrigir e reenviar" e "Emitir outra para este destinatário" continuam como estão.
- A nota original nunca é alterada pela cópia; o produto original nunca é alterado pela cópia.
- Nenhuma migração nova; as existentes não são editadas.
- A CLI `nfe-poc` não muda. `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).
- Produção: nenhum teste nem script usa as URLs de Produção.

## Restrições
- **Desempenho:** busca e meses respondem em menos de 200 ms com 10.000 notas no emitente e ambiente.
- **Dependências:** sem dependência nova; a área de transferência usa a API da webview (`navigator.clipboard`), salvo se o plano mostrar que ela não funciona no Tauri e justificar o plugin.
- **Interface:** HTML/CSS/JS sem bundler, sem `style=` (CSP); argumentos do `invoke` em camelCase; reaproveita `confirmar`, `toast`, `abrirProduto` e a carga do formulário de `corrigirEReenviar`.
- **Acessibilidade:** botões de copiar com rótulo acessível ("Copiar chave de acesso", "Copiar protocolo"); o resultado da busca anuncia a quantidade de notas.

## Questões em aberto
- [x] Busca e meses: `listar_notas` ganha `termo` e `mes` opcionais, e o comando novo `meses_notas` lista os meses (ver [plan.md](plan.md)).
- [x] Área de transferência: `navigator.clipboard.writeText` com o gesto do clique, sem plugin; no WebView2 (`http://tauri.localhost`, contexto seguro) funciona; onde a webview recusar, vale o aviso de erro de R10.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-15 | R6 sem CEST; questões em aberto fechadas no plano | O cadastro de produto não tem CEST; decisões do `/plan` |
| 2026-12-16 | Status → implementada. CA10–CA14 seguem para a conferência manual no roteiro (passos 75–79) | Entregue na branch desta spec, revisada pelo `/review` |
