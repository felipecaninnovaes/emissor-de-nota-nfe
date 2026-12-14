# 0013 — Tributação no produto em vez de perfis de tributação

- **Status:** proposto
- **Data:** 2026-12-13
- **Decisores:** Felipe CN

## Contexto
A [análise de requisitos](../analise-de-requisitos.md) (§4.5, RF-PRO-03, `perfil_tributacao`) previa um motor fiscal com **perfis de tributação**: cadastros reaproveitáveis entre produtos, combinados com a natureza da operação, que resolvem os impostos de cada item. A [spec 0013](../specs/0013-per-product-taxation/spec.md) traz a primeira tributação que varia por item: origem, CFOP dentro e fora de SP, CSOSN ou CST do ICMS com alíquota, redução e diferimento, `cBenef` e CST/`cClassTrib` do IBS/CBS. Antes dela, tudo era fixo no `nfe-xml`. A pessoa responsável pediu esses campos **no cadastro do produto**, como obrigatórios.

A escolha pesa porque define o formato de dados do produto, o formulário de cadastro e de onde a montagem da nota tira a tributação de cada item. Mudar depois exige migrar os dados e refazer a tela.

Forças em jogo:
- O público são pequenas empresas, com poucos produtos e quase sempre a mesma tributação para todos. Para elas, um perfil é um conceito a mais a cadastrar antes da primeira nota.
- A contabilidade entrega a tributação por produto (NCM, CST e CFOP), e é assim que ela aparece em planilhas e em outros emissores.
- O app confere a forma e a coerência dos códigos, não o acerto fiscal (spec 0013, Restrições). Isso vale para os dois modelos.
- Ficam fora de escopo a natureza da operação configurável, ST, DIFAL, devolução e exportação. São esses os casos em que perfis por operação mais rendem.

## Opções consideradas
1. **Tributação no produto.** Cada produto guarda a própria tributação, e a nota usa a dele em cada item.
   - Prós: é o que foi pedido; não cria uma entidade nova; a tela de cadastro mostra tudo junto; a migração preenche os padrões de hoje sem perguntar nada.
   - Contras: produtos com a mesma tributação repetem os campos; mudar a regra de muitos produtos exige editar um por um.
2. **Perfis de tributação reaproveitáveis**, como na análise de requisitos. O produto aponta para um perfil, que tem os campos.
   - Prós: uma mudança de regra vale para todos os produtos do perfil; o modelo cresce melhor com a natureza da operação, ST e DIFAL.
   - Contras: mais uma tela, mais uma entidade e mais uma etapa antes da primeira nota; não foi o pedido; a migração teria de criar um perfil padrão por emitente.
3. **Produto com um perfil opcional.** O produto tem os campos próprios ou herda de um perfil.
   - Prós: atende os dois públicos.
   - Contras: duas fontes para o mesmo dado; a regra de precedência complica a validação, a revisão e os testes; é complexidade sem demanda.

## Decisão
Escolhemos **a tributação no produto** (opção 1), porque é o pedido da pessoa responsável, serve ao público atual sem um conceito a mais e não depende das partes que fazem os perfis valerem a pena (natureza da operação, ST e DIFAL), que estão fora de escopo. As colunas novas ficam na tabela `produto`, numa migração aditiva com os valores padrão de hoje. A montagem da nota lê a tributação do produto em cada linha.

## Consequências
- ✅ Nenhuma entidade nova. O cadastro do produto basta para emitir, e os produtos de antes continuam emitindo igual (spec 0013, R9 e CA1).
- ✅ Validação simples e local: cada produto é conferido contra o CRT do emitente quando é salvo, e de novo na emissão (R8).
- ⚠️ Mudar a tributação de muitos produtos é trabalho manual. Uma edição em lote ou uma importação podem vir depois, sem mudar este formato.
- ⚠️ Se a natureza da operação configurável, ST ou DIFAL chegarem, os perfis podem voltar à mesa. Este ADR seria substituído, e os campos do produto virariam o perfil padrão de cada um, numa migração.
- ⚠️ A análise de requisitos (RF-PRO-03, §4.5) deixa de valer como está escrita para o MVP. Quem a ler deve seguir este ADR.
