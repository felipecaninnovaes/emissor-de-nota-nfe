# 0009 — Notas no banco e idempotência da emissão no app

- **Status:** aceito
- **Data:** 2026-12-04
- **Decisores:** Felipe CN

## Contexto
As ADRs [0005](0005-idempotencia-pela-chave-de-acesso.md) e [0006](0006-duplicidade-539-e-denegacao.md) definem a idempotência da CLI `nfe-poc`. Nelas, o estado da emissão são os arquivos em `saida/`. A trava contra o reenvio é a existência de `<chave>-nfe.xml` ou de `<chave>-procNFe.xml`, e o `--forcar` libera o mesmo número com nova chave.

A [spec 0003](../specs/0003-in-app-minimal-issuance/spec.md) leva a emissão para o app desktop, com estas exigências:
- os XMLs ficam só no banco cifrado;
- o número é reservado na mesma transação que grava a NF-e assinada, antes do envio, e nunca volta (R2);
- a nota rejeitada é corrigida e reenviada com o mesmo número (R9);
- a nota em situação incerta é resolvida por consulta, nunca por reenvio automático (R10).

O app não tem `--forcar`, nem arquivos, nem um usuário técnico que leia a orientação da CLI. Ele precisa de estados explícitos que a interface mostre e que sobrevivam ao fechamento do app no meio do envio.

O ADR 0006 trata a 539 como rejeição definitiva, mas não distingue a chave de uma tentativa anterior da própria nota de uma chave alheia. No app, as tentativas anteriores estão no banco, então dá para fazer essa distinção.

## Opções consideradas
1. **Estado da nota no banco, com tentativas, reserva por compare-and-swap e trava por emitente.**
   - Prós: a reserva é atômica, o histórico de tentativas fica completo, a 539 pode ser resolvida contra as tentativas da própria nota, e a nota interrompida no envio é detectável.
   - Contras: é mais esquema e mais estados para testar.
2. **Reproduzir o modelo da CLI**, com uma "NF-e gravada" por chave e um sinalizador equivalente ao `--forcar`.
   - Prós: é o mesmo código das ADRs 0005 e 0006.
   - Contras: não dá ao usuário estados claros, deixa o "forçar" a cargo dele e não sabe distinguir a 539 própria da alheia.
3. **Reservar o número numa transação aberta durante a assinatura, o XSD e o envio.**
   - Prós: a reserva fica trivial.
   - Contras: prende a escrita do banco durante processos externos e a rede, e uma falha no meio não deixa rastro de que algo foi enviado.

## Decisão
Escolhemos a **opção 1**.

**Estados da nota** (`nota.situacao`):
- `enviando`: assinada e gravada, com envio em curso;
- `autorizada`: 100 ou 150, com `procNFe`;
- `denegada`: 110, 301, 302 ou 303, com `procNFe`, número consumido e sem DANFE;
- `rejeitada`: reenviável ou não, conforme `nota.reenviavel`;
- `incerta`.

Uma nota tem uma ou mais **tentativas**. Cada tentativa tem chave própria, porque o cNF é novo a cada vez, e guarda os seus XMLs (`nfe` e retornos).

**Reserva do número:**
1. A trava por emitente impede duas emissões ou consultas ao mesmo tempo no emitente.
2. Fora da transação, o app monta a NF-e com o "próximo número" lido, assina e valida no XSD.
3. Numa transação `BEGIN IMMEDIATE`, o app confere que `proximo_numero` ainda é o esperado. Então insere a nota em `enviando`, a tentativa e a NF-e assinada, incrementa `proximo_numero` e audita.
4. Se o número esperado divergir, nada é gravado e o usuário revisa de novo.
5. Só depois do commit (`synchronous = FULL`) a NF-e vai à SEFAZ.

**Classificação do resultado:**
- **`SemConexao`** (DNS, conexão ou TLS recusados antes do corpo): a nota fica rejeitada e reenviável com o mesmo número. Na dúvida sobre a classificação, a nota fica incerta, como na ADR 0005.
- **Rejeição comum:** a nota fica rejeitada e reenviável. O reenvio é uma nova tentativa na mesma nota e com o mesmo número. A nota volta a `enviando`, e a tentativa anterior fica no histórico.
- **Incerto, 204, 539 ou retorno ilegível:** a nota fica incerta. Enquanto houver nota incerta no emitente, a emissão nova é recusada. A ação "Consultar na SEFAZ" faz uma única consulta pela chave e nunca reenvia.

**539 resolvida pelas tentativas.** A consulta usa a chave do `xMotivo` (`[chNFe:...]`) ou, sem ela, a da última tentativa.
- Se a chave é de uma tentativa da própria nota, o `procNFe` é montado com os bytes guardados dessa tentativa. A nota fica autorizada ou denegada.
- Se a chave é alheia (número usado fora do app), a nota fica rejeitada **sem reenvio**, com o número consumido, como na ADR 0006. A próxima emissão usa o número seguinte.

**Nota órfã.** Uma nota em `enviando` encontrada na abertura do cofre passou por um app fechado durante o envio. Ela vira incerta.

A CLI continua regida pelas ADRs 0005 e 0006. Esta ADR as complementa para o app, sem substituí-las.

## Consequências
- ✅ Número reservado e NF-e gravada de forma atômica, antes de qualquer envio. Nada sai sem estar no banco.
- ✅ O usuário vê estados claros e um histórico de tentativas. O app nunca reenvia sozinho.
- ✅ A 539 causada por uma tentativa anterior da própria nota é resolvida sem perder a nota autorizada.
- ⚠️ As regras de desfecho ficam duplicadas entre `nfe-poc/src/emitir.rs` e `crates/app/src/emissao/`, com testes nos dois lados, até uma fatia futura unificar.
- ⚠️ Uma rejeitada abandonada deixa um número sem uso, e SP desativou a inutilização (998). A decisão fica para a fatia de cancelamento e inutilização.
- ⚠️ Uma nota incerta bloqueia a emissão nova no emitente até ser consultada. É intencional, mas pode irritar quando a SEFAZ está fora do ar.
