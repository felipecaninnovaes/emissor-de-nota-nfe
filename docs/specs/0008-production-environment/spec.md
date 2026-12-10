# 0008 — Emissão em Produção na SEFAZ-SP

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-10
- **ADRs relacionados:** [0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md), [0009](../../adr/0009-notes-in-db-and-app-idempotency.md), [0010](../../adr/0010-cancellation-table-and-derived-status.md); ADR novo a escrever no `/plan` (ligar a Produção e a numeração por ambiente)

## Contexto e problema
O app emite, cancela e corrige NF-e, mas só na homologação da SEFAZ-SP: o banco trava o ambiente (`CHECK (ambiente = 'homologacao')` na migração 0002), o `nfe-xml` grava `tpAmb` 2 em tudo (`TP_AMB_HOMOLOGACAO`), o `nfe-sefaz` só conhece as URLs de homologação (`url_homologacao_sp`) e o destinatário sai sempre com o nome exigido em homologação. Todas as specs anteriores (0001 a 0007) tinham "nada de Produção" como invariante. Quem usa o app não consegue emitir uma nota com valor fiscal.

Esta fatia liga a Produção da SEFAZ-SP para o caso que o app já cobre (Simples Nacional, CSOSN 102, venda interna em SP), com proteções contra emitir por engano. O padrão vem do Emissor de NFS-e: ambiente por emitente, trocável, numeração separada por ambiente e série (ADR 0006 daquele projeto).

Uma nota em Produção é um documento fiscal real: gera imposto e entra na escrituração, e o cancelamento não devolve o número. Por isso a ativação é explícita, a interface deixa claro em que ambiente se está, e o app recusa emitir com as regras de IBS/CBS de 2026 quando elas não valem mais.

## Objetivos
- Escolher, por emitente, entre Homologação e Produção, com a ativação da Produção protegida e conferida.
- Emitir, consultar, cancelar e corrigir (CC-e) em Produção com o mesmo fluxo e as mesmas garantias de idempotência da homologação.
- Manter as notas de homologação guardadas, separadas das reais e sempre identificadas como de teste.

## Fora de escopo
- **Backup** do banco e dos XMLs: vem na spec seguinte. Até lá, a ativação da Produção avisa para exportar os XMLs.
- **Regras de IBS/CBS de 2027:** spec própria. Até lá, a emissão em Produção com data de 2027 em diante é recusada (R9).
- **Produção na CLI:** o `nfe-poc` continua só em homologação.
- **Contingência** (SVC, EPEC), **outras UFs**, **NFC-e** e **inutilização** (SP desativou: 998).
- **Envio do XML ao destinatário** por e-mail e ZIP mensal.
- **Tributação configurável** e tudo o que as specs 0003 a 0007 já deixam fora (transporte, cobrança, interestadual etc.).
- **Conferir o credenciamento** do emitente na SEFAZ (consulta de cadastro): o status 107 prova o certificado e a conexão, não o credenciamento.
- **Várias séries por ambiente:** cada emitente continua com uma série por ambiente.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Ambiente por emitente:** cada emitente está em Homologação ou em Produção. Emitentes já cadastrados e novos começam em Homologação. O ambiente aparece no cadastro do emitente e no cabeçalho do app. | obrigatório |
| R2 | **Numeração por ambiente:** série e próximo número são guardados por emitente e ambiente. A numeração atual vira a de Homologação. Uma nota é única por (emitente, ambiente, série, número), e o mesmo número pode existir nos dois ambientes. | obrigatório |
| R3 | **Ativar Produção:** "Ativar Produção" no cadastro do emitente abre um diálogo que explica que as notas passam a ter valor fiscal, que o backup ainda não existe (exportar os XMLs) e que o credenciamento na SEFAZ-SP é responsabilidade da empresa. Pede a série e o próximo número de Produção (padrão: série 1, número 1; editáveis para continuar a sequência de outro emissor) e só confirma com o CNPJ do emitente digitado igual ao cadastrado (sem pontuação, maiúsculas e minúsculas iguais no alfanumérico). | obrigatório |
| R4 | **Pré-condições da ativação:** a ativação é recusada, com o motivo, se o emitente tem envio sem resposta (nota "enviando" ou "incerta", cancelamento ou CC-e incertos, em qualquer ambiente), se não tem certificado ativo dentro da validade, se o responsável técnico não está cadastrado, ou se a consulta de status à SEFAZ-SP de Produção, feita na hora com o certificado ativo, não devolve 107. Recusada, nada muda. | obrigatório |
| R5 | **Voltar para Homologação:** "Voltar para Homologação" pede só uma confirmação simples e segue a mesma regra de envio sem resposta de R4. A numeração de cada ambiente é preservada nas trocas. | obrigatório |
| R6 | **Roteamento pela nota:** emissão e "Status da SEFAZ" usam o ambiente atual do emitente. Consulta, cancelamento e CC-e de uma nota usam o ambiente **da nota** (`tpAmb` e URL), mesmo que o emitente tenha trocado de ambiente depois. | obrigatório |
| R7 | **XML em Produção:** em Produção, a NF-e, os pedidos (status, consulta, recibo) e os eventos levam `tpAmb` 1 e vão às URLs de Produção da SEFAZ-SP; o `xNome` do destinatário é o nome cadastrado, não o texto de homologação. Em Homologação nada muda. | obrigatório |
| R8 | **DANFE:** o DANFE de nota com `tpAmb` 1 não leva "SEM VALOR FISCAL" nem o texto de homologação; com `tpAmb` 2 continua igual. A marca "CANCELADA" segue nos dois. | obrigatório |
| R9 | **Barreira de 2027:** em Produção, "Revisar" e "Confirmar" recusam a emissão com `dhEmi` em 01/01/2027 ou depois (horário de Brasília), com a mensagem de que as regras do IBS/CBS de 2027 ainda não estão no app. Também vale para "Corrigir e reenviar". Homologação, cancelamento e CC-e não são afetados. | obrigatório |
| R10 | **Interface sem ambiguidade:** em Produção, o cabeçalho troca o selo "Homologação" e a faixa "MODO TESTE" por um selo "Produção". A revisão da emissão e os diálogos de cancelamento e de CC-e de uma nota de Produção dizem que a operação vai para a Produção e tem valor fiscal; os textos que hoje dizem "homologação SP" passam a dizer o ambiente certo. | obrigatório |
| R11 | **Lista de notas:** abre filtrada no ambiente atual do emitente e tem um filtro para ver as do outro ambiente. Nota de homologação tem sempre o selo "Homologação" na lista e no detalhe. | obrigatório |
| R12 | **Auditoria e log:** registram a ativação de Produção (com série e próximo número de Produção e o `cStat` do status), a recusa da ativação (com o motivo) e a volta para Homologação. Emissões, consultas e eventos passam a registrar também o ambiente. Nunca o CNPJ digitado na confirmação além do que já é registrado, XML, senha ou `.pfx`. | obrigatório |
| R13 | **Documentação:** roteiro manual de Produção (`docs/roteiro-app-producao-sp.md`, executado pela pessoa responsável, nunca pelo agente), `docs/architecture.md` (ambiente por emitente, numeração por ambiente, URLs de Produção na tabela de integrações), `CLAUDE.md` (a regra "nada de Produção" passa a valer só para a CLI e para o agente, que não executa nada em Produção) e `CHANGELOG.md` `[Unreleased]`. | obrigatório |

## Critérios de aceite
Os testes de serviço usam uma `Sefaz` falsa; nenhum teste automatizado fala com a Produção. Só o CA17 fala com a SEFAZ de verdade.

- **CA1 (R1, R2)** — Dado um banco com emitentes e notas criados antes desta spec, quando o cofre abre com a migração nova, então os emitentes estão em Homologação, a numeração deles é a de Homologação com os mesmos série e próximo número, e as notas, tentativas, cancelamentos e CC-e estão intactos e marcados como de Homologação.
- **CA2 (R2)** — Dado um emitente com a nota 1 da série 1 em Homologação, quando ele emite em Produção na série 1 com próximo número 1, então a nota 1 de Produção é aceita, e o próximo número de Homologação não muda.
- **CA3 (R3)** — Dado o diálogo de ativação, quando o CNPJ digitado é diferente do cadastrado (ou vazio), então "Ativar" não confirma e nada muda; com o CNPJ igual (com ou sem pontuação), a ativação segue para as pré-condições.
- **CA4 (R3)** — Dado uma ativação com série 2 e próximo número 1.501, quando ela conclui, então a primeira nota de Produção é a 1.501 da série 2; série fora de 0–889 ou número fora de 1–999.999.999 são recusados antes de consultar a SEFAZ.
- **CA5 (R4)** — Dado um emitente com uma nota incerta (ou um cancelamento ou CC-e incertos) em Homologação, quando ele tenta ativar Produção ou voltar para Homologação, então é recusado com o motivo e o ambiente não muda.
- **CA6 (R4)** — Dado um emitente sem certificado ativo, com certificado vencido ou sem responsável técnico, quando tenta ativar Produção, então é recusado com o motivo, sem consultar a SEFAZ.
- **CA7 (R4, R7)** — Dado uma SEFAZ falsa, quando a ativação consulta o status, então o pedido tem `tpAmb` 1 e vai à URL de status da Produção; com 107 o emitente fica em Produção; com outro `cStat` ou falha de conexão, a ativação é recusada com o `cStat` e o `xMotivo` (ou a falha) e o emitente segue em Homologação.
- **CA8 (R5)** — Dado um emitente em Produção sem envio pendente, quando ele volta para Homologação e depois ativa Produção de novo, então o próximo número de cada ambiente é o mesmo de antes das trocas (a nova ativação mostra o de Produção guardado como padrão).
- **CA9 (R6)** — Dado uma nota autorizada em Homologação e o emitente agora em Produção, quando o usuário cancela ou envia uma CC-e dessa nota, ou consulta uma nota incerta de Homologação, então o evento ou pedido tem `tpAmb` 2 e vai à URL de homologação; e o inverso para uma nota de Produção com o emitente de volta em Homologação.
- **CA10 (R7)** — Dado um emitente em Produção, quando a SEFAZ falsa recebe a NF-e, então ela tem `tpAmb` 1, o `xNome` do destinatário é o cadastrado, a chave de acesso é a de `tpAmb` 1, o lote passa no XSD e a assinatura confere com `xmlsec1` (testes `just test-xml`); o mesmo para o evento de cancelamento e a CC-e de uma nota de Produção.
- **CA11 (R7)** — Dado o `nfe-sefaz`, quando se pede a URL de cada serviço em Produção, então é a da tabela oficial da SEFAZ-SP (host `nfe.fazenda.sp.gov.br`), e em Homologação continua a de hoje.
- **CA12 (R8)** — Dado um `procNFe` com `tpAmb` 1, quando o DANFE é gerado, então nenhuma folha tem "SEM VALOR FISCAL" nem o texto de homologação; cancelado, todas as folhas têm "CANCELADA".
- **CA13 (R9)** — Dado um emitente em Produção e o relógio em 01/01/2027 00:00 de Brasília, quando o usuário revisa, confirma ou corrige e reenvia uma nota, então é recusado com a mensagem das regras de 2027, nada é gravado e nada vai à SEFAZ; às 23:59 de 31/12/2026, é aceito; em Homologação, em 2027, é aceito.
- **CA14 (R10)** — Dado um emitente em Produção, quando o usuário abre o app, a revisão e os diálogos de cancelamento e CC-e de uma nota de Produção, então o cabeçalho tem o selo "Produção", não há a faixa "MODO TESTE", e os textos citam a Produção e o valor fiscal; em Homologação, tudo como hoje.
- **CA15 (R11)** — Dado um emitente em Produção com notas nos dois ambientes, quando abre a lista, então vê só as de Produção; com o filtro do outro ambiente, vê as de Homologação, cada uma com o selo "Homologação".
- **CA16 (R12)** — Dado o fluxo de ativação recusada, ativação, emissão, cancelamento e volta para Homologação, quando se lê a auditoria e o log, então cada passo está registrado com o ambiente, e não aparecem XML, senha nem `.pfx`.
- **CA17 (R3, R4, R7, R13)** — Dado o roteiro manual de Produção, quando a pessoa responsável ativa a Produção num emitente credenciado (status 107) e emite uma nota de uma venda real de baixo valor, combinada com o contador, então recebe `cStat` 100 e exporta o `procNFe` e um DANFE sem "SEM VALOR FISCAL". A pessoa executa e registra no roteiro.

## Casos de borda e erros
- **CNPJ alfanumérico** na confirmação: comparação sem pontuação; letras comparadas sem diferenciar maiúsculas e minúsculas.
- **Status de Produção fora do ar** (108/109) ou sem conexão na ativação: ativação recusada; tentar de novo depois.
- **Certificado aceito em homologação e recusado em Produção** (cadeia TLS, revogação): a falha de conexão aparece como motivo da recusa da ativação.
- **Número de Produção já usado por outro emissor:** a SEFAZ responde duplicidade (539/204); vale o fluxo atual de nota incerta e consulta pela chave (ADR 0005, 0006). O app não reenvia sozinho.
- **Troca de ambiente com o app emitindo:** a troca segue a regra do emitente ocupado (spec 0003, R13): é recusada enquanto há envio em andamento.
- **Nota revisada em Homologação e confirmada depois de ativar Produção** (duas janelas/ações): a confirmação confere de novo o ambiente e o número da revisão; se mudou, recusa e pede nova revisão.
- **Virada do ano durante a revisão:** a barreira de 2027 é conferida de novo na confirmação, com o `dhEmi` que vai na nota.
- **CSRT:** se a SEFAZ-SP exigir em Produção e não estiver cadastrado, a rejeição chega como `cStat` normal (nota rejeitada, reenviável depois de cadastrar).

## Invariantes (o que não pode mudar)
- **Homologação idêntica:** para um emitente em Homologação, os XMLs gerados (NF-e, pedidos, eventos) são os mesmos de hoje, byte a byte, para as mesmas entradas.
- **CLI:** o `nfe-poc` mantém comandos, configuração, arquivos e códigos de saída, e não conhece Produção.
- `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam de comportamento ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).
- As migrações 0001 a 0009 não são editadas; esta spec só acrescenta migrações.
- O `procNFe` e os `procEventoNFe` guardados nunca são alterados; a exportação segue com `create_new` e sem sobrescrever.
- Idempotência: nada é reenviado automaticamente, em nenhum ambiente ([ADR 0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md)).
- A auditoria e o log seguem sem segredo nem XML completo.

## Restrições
- **Segurança:** só o app fala com a Produção, e só para emitente com Produção ativada. Nenhum teste automatizado, script do `just` ou CI usa as URLs de Produção. O agente nunca executa nada em Produção: só prepara o roteiro.
- **Dados:** a mudança de unicidade da nota e da numeração é difícil de reverter: ADR no `/plan`. Migração testada sobre um banco com notas, cancelamentos e CC-e (CA1).
- **Durabilidade:** a troca de ambiente e a numeração de Produção vão numa transação com a auditoria (`synchronous = FULL`).
- **Testes:** serviço testado sem janela com `Sefaz` falsa; XSD e assinatura com `xmllint`/`xmlsec1` (`just test-xml`); o relógio da barreira de 2027 é injetável nos testes.

## Questões em aberto
- [x] **URLs de Produção:** conferir na tabela de web services do Portal da NF-e os endereços de Produção da SEFAZ-SP de cada serviço (esperado `https://nfe.fazenda.sp.gov.br/ws/<serviço>4.asmx`) antes de codificar.
- [x] **Esquema no banco:** a unicidade `UNIQUE (empresa_id, serie, numero)` da `nota` precisa do ambiente, e o `CHECK` de `empresa.ambiente` precisa aceitar `producao`. Os dois pedem recriar tabelas com chaves estrangeiras ligadas (o que a ADR 0010 evitou), ou uma alternativa. Decidir no `/plan`, com ADR.
- [x] **Ambiente das notas antigas:** derivar do `tpAmb` do XML guardado ou gravar coluna própria na migração. Decidir no `/plan`.
- [x] **CSRT em Produção na SP:** conferir se a SEFAZ-SP exige CSRT/`hashCSRT` em Produção (em homologação autorizou sem). Em 10/12/2026: a NT 2018.005 v1.52 (julho de 2025, a vigente) deixa a regra ZD07-10 (rejeição 975) a critério da UF e só dá data para o Paraná; SP não é citado, e o portal da NF-e da SEFAZ-SP não fala em CSRT. Logo, SP não exige hoje. O app já envia o `hashCSRT` quando há CSRT cadastrado, e o roteiro de Produção pede a conferência no portal e explica a rejeição 975.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-10 | Questões em aberto marcadas como resolvidas (URLs, esquema e ambiente das notas antigas no plano e na ADR 0011; CSRT sem exigência pública conhecida em SP, com conferência no roteiro); status "implementada" | Implementação concluída (`/implement 0008`) |
