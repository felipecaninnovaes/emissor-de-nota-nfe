# 0009 — Gravação automática das notas numa pasta por emitente

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-10
- **ADRs relacionados:** [0009](../../adr/0009-notes-in-db-and-app-idempotency.md), [0010](../../adr/0010-cancellation-table-and-derived-status.md), [0011](../../adr/0011-production-environment-and-numbering.md), [0012](../../adr/0012-notes-folder-layout.md) (formato da pasta das notas)

## Contexto e problema
Com a Produção ligada (spec 0008), as empresas emitem notas reais, mas o XML e o DANFE só saem do app pelo botão "Exportar XML e DANFE…" do detalhe de cada nota, escolhendo a pasta toda vez. Na prática:
- quem emite precisa lembrar de exportar nota por nota;
- o contador e o cliente pedem os arquivos e eles não estão em lugar nenhum fora do banco cifrado;
- o diálogo "Ativar Produção" avisa que "o app ainda não faz backup" e pede para exportar cada nota à mão.

O Emissor de NFS-e grava o XML e o PDF de cada nota, sozinho, em `Documentos\NFS-e\<NOME - CNPJ>\<AAAA-MM>\` (`nfse-emissor/src/arquivo.rs`), com a pasta configurável e botões para abri-la. Esta spec traz o mesmo comportamento para a NF-e. A exportação de hoje (`servicos/exportar.rs`) já monta todos os arquivos (`procNFe`, DANFE normal e cancelado, `procEventoNFe` do cancelamento e das cartas de correção); falta gravá-los sem clique, num lugar previsível.

## Objetivos
- Cada nota autorizada, denegada ou cancelada tem os seus arquivos numa pasta por emitente e mês, sem ação de quem emite.
- As notas de teste nunca se misturam com as reais.
- As notas emitidas antes desta versão (ou que falharam ao gravar) podem ser gravadas com um clique.

## Fora de escopo
- **Mover os arquivos** ao trocar a pasta raiz: a troca vale só para as próximas gravações.
- **Backup do banco** cifrado.
- **Envio por e-mail** e ZIP mensal para o contador.
- **Gravar o que não é documento fiscal final:** NF-e assinada não autorizada, notas rejeitadas ou incertas, retornos da SEFAZ, eventos rejeitados ou pendentes.
- **Outras configurações** (aparência, atalhos): a tela Configurações nasce só com a pasta das notas.
- **CLI `nfe-poc`:** continua gravando em `saida/`, sem mudança.
- Busca de destinatário e produto, consulta automática de CNPJ e CEP e tabela de municípios: specs seguintes.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | **Pasta raiz:** o app tem uma pasta raiz das notas. Padrão: a pasta Documentos do usuário + `NF-e` (no Windows, `%USERPROFILE%\Documents\NF-e`). | obrigatório |
| R2 | **Pasta da nota:** a nota de Produção vai para `<raiz>\<RAZÃO SOCIAL - CNPJ>\<AAAA-MM>\`; a de Homologação, para `<raiz>\Homologação\<RAZÃO SOCIAL - CNPJ>\<AAAA-MM>\`. `AAAA-MM` é o ano e o mês de emissão (o `AAMM` da chave de acesso). A razão social é a do cadastro na hora da gravação, limpa para ser nome de pasta válido no Windows (cada `<>:"/\|?*` ou caractere de controle vira espaço, espaços repetidos são reduzidos a um, sem ponto ou espaço no fim), e o CNPJ vai sem pontuação. O nome inteiro tem até 80 caracteres: quem é cortado é a razão social, nunca o CNPJ. Pastas que faltam são criadas. | obrigatório |
| R3 | **Arquivos por situação**, com os nomes da exportação de hoje: autorizada → `<chave>-procNFe.xml`, `<chave>-danfe.pdf` e `<chave>-110110-NN-procEventoNFe.xml` de cada carta de correção registrada; denegada → só `<chave>-procNFe.xml`; cancelada → os da autorizada, `<chave>-110111-NN-procEventoNFe.xml` e o DANFE com a marca "CANCELADA". Os XMLs saem byte a byte como guardados no banco. | obrigatório |
| R4 | **Gravação automática:** a gravação acontece, sem clique, logo depois que o desfecho está gravado no banco: (a) nota autorizada ou denegada em "Confirmar e emitir", em "Corrigir e reenviar" e no "Consultar na SEFAZ" da nota incerta; (b) cancelamento registrado no envio ou no "Consultar na SEFAZ" do cancelamento, que grava o `procEventoNFe` e **substitui** o `<chave>-danfe.pdf` pelo DANFE cancelado; (c) carta de correção registrada no envio ou no "Consultar na SEFAZ" da carta, que grava o `procEventoNFe` dela (o DANFE não muda). | obrigatório |
| R5 | **Gravação segura:** cada arquivo é escrito num temporário na mesma pasta e renomeado no fim, para nunca deixar arquivo pela metade; se falhar, o temporário é apagado. | obrigatório |
| R6 | **Conflito:** um XML que já existe na pasta com o mesmo conteúdo conta como gravado. Com conteúdo diferente, não é sobrescrito e gera aviso com o caminho. O DANFE é gravado se não existe e substituído só quando a nota passa a cancelada (R4b). | obrigatório |
| R7 | **Falha não muda o desfecho:** se a gravação falhar (pasta sem permissão, disco cheio, unidade de rede fora, DANFE que não gera), a nota, o cancelamento ou a carta continuam como a SEFAZ respondeu. A interface mostra um aviso com o motivo e o caminho, e o aviso vai para a auditoria. Não há estado novo no banco. | obrigatório |
| R8 | **Gravar as que faltam:** na tela Notas, "Gravar as que faltam na pasta" grava, para o emitente escolhido e nos dois ambientes, tudo o que falta de cada nota autorizada, denegada ou cancelada, com as regras de R2, R3, R5 e R6 (o DANFE só se não existir). A nota com cancelamento pendente de confirmação é pulada. No fim mostra um resumo: notas gravadas, já completas, puladas (com o motivo) e com falha (com o motivo). | obrigatório |
| R9 | **Configurações:** nova tela "Configurações" no menu, com a pasta raiz das notas: o caminho atual, "Escolher pasta…" (seletor do sistema, no lado Rust), "Voltar ao padrão" e "Abrir". A escolha é gravada no banco e vale para as próximas gravações; os arquivos já gravados ficam onde estão, e a tela diz isso. | obrigatório |
| R10 | **Abrir pasta:** "Abrir pasta" na tela Notas abre a pasta do emitente escolhido no ambiente filtrado; no detalhe de uma nota autorizada, denegada ou cancelada, abre a pasta do mês da nota. Se a pasta ainda não existe, avisa (sem criar). | obrigatório |
| R11 | **Exportação manual mantida:** "Exportar XML e DANFE…" continua como hoje (pasta escolhida, `create_new`, nunca sobrescreve). | obrigatório |
| R12 | **Textos:** o aviso de backup do diálogo "Ativar Produção" passa a dizer que o XML e o DANFE de cada nota são gravados na pasta das notas, que o banco ainda não tem backup e que a pasta deve ser copiada para fora do computador. | obrigatório |
| R13 | **Auditoria e log:** falha ou conflito de gravação (automática ou em lote) e cada "Gravar as que faltam" (com o resumo) vão para a auditoria; a troca da pasta raiz também. A gravação bem-sucedida vai só para o log. Registram série, número, chave, ambiente e o motivo, nunca XML nem dados do destinatário. | obrigatório |
| R14 | **Documentação:** `docs/architecture.md` (pasta das notas, quando grava, conflito e falha), `CHANGELOG.md` `[Unreleased]` e o roteiro de Produção (onde achar os arquivos). | obrigatório |

## Critérios de aceite
Os testes de serviço usam uma `Sefaz` falsa e uma pasta raiz temporária; nada fala com a SEFAZ.

- **CA1 (R1, R9)** — Dado um banco sem pasta configurada, quando se pede a pasta raiz, então é `Documentos\NF-e` do usuário; depois de escolher outra pasta, é a escolhida, e "Voltar ao padrão" volta ao padrão.
- **CA2 (R2)** — Dado um emitente "ACME Ind. / Com.: Ltda." com CNPJ 12.345.678/0001-95 e uma nota de Produção com chave de `AAMM` 2612, quando a nota é gravada, então os arquivos ficam em `<raiz>\ACME Ind. Com. Ltda. - 12345678000195\2026-12\`; a mesma nota em Homologação fica em `<raiz>\Homologação\ACME Ind. Com. Ltda. - 12345678000195\2026-12\`.
- **CA3 (R2)** — Dado uma razão social com 100 caracteres terminando em ponto, quando o nome da pasta é montado, então tem no máximo 80 caracteres, a razão social cortada não termina em ponto nem espaço antes do " - ", e o CNPJ inteiro fica no fim do nome.
- **CA4 (R3, R4a)** — Dado uma emissão autorizada pela `Sefaz` falsa, quando "Confirmar" conclui, então a pasta do mês tem `<chave>-procNFe.xml` igual byte a byte ao guardado no banco e `<chave>-danfe.pdf` sem a marca "CANCELADA"; o mesmo vale para "Corrigir e reenviar" e para o "Consultar na SEFAZ" que resolve uma incerta como autorizada.
- **CA5 (R3, R4a)** — Dado uma emissão denegada, quando conclui, então a pasta tem só `<chave>-procNFe.xml`.
- **CA6 (R3, R4)** — Dado uma nota rejeitada ou incerta, quando o envio conclui, então nada é gravado na pasta.
- **CA7 (R4b)** — Dado uma nota autorizada já gravada, quando o cancelamento é registrado (no envio ou na consulta), então a pasta passa a ter `<chave>-110111-01-procEventoNFe.xml`, o `<chave>-danfe.pdf` passa a ter a marca "CANCELADA" e o `procNFe` não muda.
- **CA8 (R4c)** — Dado uma nota autorizada já gravada, quando a carta de correção 2 é registrada, então a pasta passa a ter `<chave>-110110-02-procEventoNFe.xml` e o DANFE não muda; um cancelamento ou carta rejeitados ou incertos não gravam nada.
- **CA9 (R5)** — Dado uma gravação que falha no meio, quando ela termina, então não fica arquivo temporário nem arquivo pela metade na pasta.
- **CA10 (R6)** — Dado um `<chave>-procNFe.xml` já na pasta com o mesmo conteúdo, quando a nota é gravada, então nada é reescrito e não há aviso; com conteúdo diferente, o arquivo existente fica intacto, os demais arquivos da nota são gravados e há um aviso com o caminho.
- **CA11 (R7)** — Dado uma pasta raiz em que não se pode escrever, quando uma emissão é autorizada, então a nota fica autorizada no banco, o comando devolve a nota com o aviso de que não foi gravada (motivo e caminho) e a auditoria tem o aviso; o mesmo para cancelamento e carta registrados.
- **CA12 (R8)** — Dado um emitente com notas autorizada, denegada, cancelada, rejeitada, incerta e uma autorizada com cancelamento incerto, em Produção e em Homologação, e uma pasta vazia, quando "Gravar as que faltam" roda, então grava as autorizadas, a denegada e a cancelada nas pastas do ambiente de cada uma, pula a do cancelamento incerto com o motivo, ignora rejeitada e incerta, e o resumo confere; rodando de novo, todas aparecem como já completas e nada é reescrito.
- **CA13 (R8)** — Dado uma cancelada cuja pasta tem só o `procNFe`, quando "Gravar as que faltam" roda, então grava o `procEventoNFe` e o DANFE cancelado; dado uma com o DANFE já na pasta, o DANFE não é refeito.
- **CA14 (R9)** — Dado a troca da pasta raiz, quando a próxima nota é autorizada, então ela é gravada na pasta nova, e os arquivos da pasta antiga continuam lá.
- **CA15 (R10)** — Dado uma nota de Homologação gravada, quando o usuário pede para abrir a pasta dela, então o caminho aberto é o da pasta do mês em `Homologação\`; para uma pasta que não existe, o comando devolve erro sem criá-la.
- **CA16 (R11)** — Dado uma nota já gravada automaticamente, quando o usuário exporta para outra pasta, então a exportação funciona como antes, e exportar para a própria pasta das notas é recusado por já existirem os arquivos, sem sobrescrever.
- **CA17 (R13)** — Dado os fluxos de CA11, CA12 e CA14, quando se lê a auditoria e o log, então há os registros com série, número, chave, ambiente e o motivo, e não há XML nem nome ou documento do destinatário.

## Casos de borda e erros
- **Razão social alterada** depois de notas gravadas: as próximas gravações usam a pasta com o nome novo; "Gravar as que faltam" grava de novo, na pasta nova, as notas que estão só na antiga. As antigas não são movidas.
- **Pasta raiz numa unidade de rede ou removível fora do ar:** falha de gravação com aviso (R7); "Gravar as que faltam" resolve depois.
- **Pasta raiz escolhida apagada depois:** é recriada na próxima gravação, se o caminho ainda for válido.
- **Fontes do DANFE indisponíveis:** o XML é gravado, e o DANFE falha com aviso (R7).
- **Arquivo aberto em outro programa** (PDF aberto no leitor) na hora de substituir o DANFE cancelado: falha com aviso; o DANFE antigo fica; "Gravar as que faltam" não o refaz (já existe), então o aviso diz para fechar o arquivo e usar a exportação ou apagar o PDF e gravar de novo.
- **Muitas notas** em "Gravar as que faltam": o comando mostra que está em andamento e não trava a interface; o emitente não fica ocupado (só lê o banco), mas o cofre não pode ser bloqueado no meio.
- **Duas gravações da mesma nota** ao mesmo tempo (consulta e lote): o temporário + renomear e a regra de conflito garantem que o resultado é o mesmo arquivo; nenhum fica pela metade.

## Invariantes (o que não pode mudar)
- O desfecho de emissão, consulta, cancelamento e carta de correção é o mesmo de hoje, com ou sem pasta: gravar arquivos nunca muda o banco além da auditoria, nunca reenvia nem consulta a SEFAZ.
- O `procNFe` e os `procEventoNFe` guardados no banco nunca são alterados.
- A exportação manual segue com `create_new` e sem sobrescrever (R11).
- Nenhum XML é sobrescrito na pasta das notas; só o DANFE, e só na passagem para cancelada.
- Os XMLs da NF-e (emissão, eventos, pedidos) são os mesmos de hoje, byte a byte.
- A CLI `nfe-poc` não muda.
- As migrações existentes não são editadas.
- `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs` não mudam ([ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md)).

## Restrições
- **Segurança:** os caminhos são montados só no lado Rust; a interface não manda caminho para gravar (só escolhe a raiz pelo seletor do sistema e pede para abrir pastas calculadas pelo Rust). Nada de shell montado com entrada externa ao abrir a pasta.
- **Privacidade:** a pasta guarda documentos fiscais em claro, fora do banco cifrado; a tela Configurações e o diálogo de Produção dizem isso.
- **Durabilidade:** o arquivo é gravado com `sync` antes do renomear.
- **Desempenho:** gerar o DANFE é CPU; roda fora do executor assíncrono e não segura a trava do emitente além do necessário.
- **Testes:** pasta raiz e fontes injetáveis nos serviços; testes sem janela.

## Questões em aberto
- [x] **Formato da pasta como contrato:** o caminho `<raiz>\[Homologação\]<RAZÃO - CNPJ>\<AAAA-MM>\` e os nomes dos arquivos viram contrato com contadores e ERPs que leem a pasta. Registrar em ADR no `/plan`. → Resolvida: [ADR 0012](../../adr/0012-notes-folder-layout.md).
- [x] **Código de `arquivo.rs` do NFS-e:** copiar (`nome_seguro`, `gravar`) para o app ou para um crate do NF-e, e se isso entra na regra de cópias da [ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md). Decidir no `/plan`. → Resolvida no [plano](plan.md): adaptado (não copiado) em `crates/app/src/pasta_notas.rs`, porque aqui o XML nunca é sobrescrito; fica fora da regra de cópias da ADR 0004.
- [ ] **Pasta Documentos fora do Windows** (Linux com `~/Documentos`, como o NFS-e trata): decidir no `/plan` se a regra do NFS-e vem junto. → Resolvida no [plano](plan.md): `$HOME/Documents/NF-e`, sem a regra do NFS-e nem XDG.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-10 | Status → implementada; ADR 0012 no cabeçalho; questões em aberto marcadas como resolvidas, com a decisão. Na implementação, a gravação depois da carta de correção também completa os arquivos que faltavam da nota (uma rotina só para todos os gatilhos), além do que o R4c pede. | Fim do `/implement`; desvio combinado no plano |
