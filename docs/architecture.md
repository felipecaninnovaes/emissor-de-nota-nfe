# Arquitetura

> Só o que **não** é óbvio lendo o código: fronteiras, fluxos, integrações e o porquê.

## Contexto
Fase 0 ([spec 0001](specs/0001-nfe-proof-of-concept/spec.md)): uma pessoa da empresa emissora roda a CLI `nfe-poc` no Windows com o e-CNPJ A1 dela e conversa com os web services de **homologação** da SEFAZ-SP. Não há banco de dados nem interface gráfica; o estado são os arquivos XML em `saida/`.

Fase 1, primeira fatia ([spec 0002](specs/0002-desktop-app-foundation/spec.md)): o app desktop `emissor-nfe` (Tauri 2) abre atrás de uma senha mestra, guarda emitentes e certificados A1 num banco SQLCipher e consulta o status da SEFAZ-SP em homologação. Ainda não emite. O banco, o cofre e o app são cópias do Emissor de NFS-e ([ADR 0007](adr/0007-copy-db-vault-and-app-from-nfse.md)).

Fase 1, segunda fatia ([spec 0003](specs/0003-in-app-minimal-issuance/spec.md)): o app emite a NF-e mínima (um item, Simples Nacional) em homologação, com responsável técnico, série e numeração, destinatários e produtos por emitente. As notas, as tentativas e os XMLs ficam só no banco cifrado; o usuário exporta o `procNFe` e o DANFE quando quer. A orquestração da emissão foi copiada da CLI para o app (`crates/app/src/emissao/`), e a CLI não mudou ([ADR 0009](adr/0009-notes-in-db-and-app-idempotency.md)).

Fase 1, terceira fatia ([spec 0004](specs/0004-multiple-items-per-note/spec.md)): a nota do app tem de 1 a 990 itens. O `nfe-xml` gera um `det` por item e calcula o IBS/CBS em cada um (`calcular_valores`); os totais são a soma dos itens, e a revisão do app usa a mesma função. O formulário guardado na nota (`nota.formulario`) é uma lista de linhas; a migração 0007 converteu os de um item. O DANFE tem folhas de continuação. A CLI continua com um item.

Fase 1, quarta fatia ([spec 0005](specs/0005-in-app-cancellation/spec.md)): o app cancela a nota autorizada (evento 110111). Os pedidos ficam na tabela `cancelamento` (migração 0008, só aditiva), e a situação "cancelada" é derivada do pedido `registrado`: `nota.situacao` continua `autorizada` no banco ([ADR 0010](adr/0010-cancellation-table-and-derived-status.md)). A CLI não mudou.

## Componentes
| Componente | Responsabilidade | Depende de |
|---|---|---|
| `nfe-core` | tipos e regras sem E/S: CNPJ (inclusive alfanumérico), série, número, chave de acesso | — |
| `nfe-cert` | abre o PKCS#12, inspeciona (CNPJ, validade, EKU) e assina RSA-SHA1 | `nfe-core` |
| `nfe-xml` | monta NF-e, pedidos, evento e inutilização; C14N + XMLDSIG; valida no XSD; lê retornos e monta os `proc` | `nfe-core`, `nfe-cert` |
| `nfe-sefaz` | envelope SOAP 1.2 e cliente HTTPS com mTLS; trait `Sefaz` | `nfe-cert` |
| `nfe-pdf` | DANFE simples a partir do `nfeProc` | — |
| `nfe-poc` | CLI: lê a config, pede a senha, orquestra, grava `saida/` | `nfe-core`, `nfe-cert`, `nfe-xml`, `nfe-sefaz`, `nfe-pdf` |
| `nfe-db` | banco SQLCipher (WAL, `synchronous = FULL`, migrações), cofre (Argon2id + AES-256-GCM), emitentes, certificados, responsável técnico, numeração, destinatários, produtos, notas (tentativas e XMLs), cancelamentos e auditoria | `nfe-core`, `nfe-cert` |
| `app` (`emissor-nfe`) | biblioteca com o estado da sessão, a montagem da NF-e e o desfecho de cada retorno (`emissao/`) e os serviços (testados sem janela); binário Tauri com comandos finos e a interface em `ui/` (HTML/CSS/JS sem bundler) | `nfe-core`, `nfe-cert`, `nfe-db`, `nfe-sefaz`, `nfe-xml`, `nfe-pdf` |

## Fluxos principais
`emitir`: config + série/número → chave → NF-e → assinatura → validação XSD (`xmllint`) → `enviNFe` síncrono → `protNFe` 100 → `nfeProc` gravado com os bytes da NF-e enviada. Recibo (103) → `NFeRetAutorizacao4`. Duplicidade 204, retorno ilegível ou falha depois do envio → consulta pela chave antes de qualquer reenvio (nunca automático); 539 → consulta a chave que a SEFAZ informa no `xMotivo`. Denegação (110/301–303) → `nfeProc` gravado, número consumido.

Arquivos em `saida/` (R11): `<chave>-nfe.xml` (NF-e assinada, gravada **antes** do envio), `<chave>-autorizacao-ret.xml`, `<chave>-procNFe.xml`, `<chave>-110111-NN-{evento,ret,procEvento}.xml`, `inut-<série>-<início>-<fim>{-ped,-ret,}.xml`. Repetir o mesmo cancelamento ou inutilização grava `-2`, `-3`... antes de `-evento`/`-ped`/`-ret`, sem apagar a tentativa anterior. Os `proc` juntam os bytes assinados enviados com o grupo recortado do retorno, sem re-serializar, e nunca são sobrescritos.

`danfe` lê só o `procNFe` gravado (e recusa nota denegada): não usa certificado nem rede. Código de barras CODE-128: chave numérica inteira no subconjunto C; com CNPJ alfanumérico, dígitos em C e letras em B, para manter o módulo acima de 0,19 mm.

Código de saída da CLI: 0 quando a operação se conclui, 2 quando a SEFAZ recusa, denega ou a situação fica incerta, 1 em erro fora da SEFAZ. Caminhos relativos do `nfe-poc.toml` (`saida`, `xsd`, `.pfx`, raízes) valem a partir da pasta do arquivo.

### App desktop
Abertura: na primeira vez, a senha mestra cria `emissor-nfe.cofre` (sal e parâmetros do Argon2id, sem segredo) e `emissor-nfe.db` (SQLCipher com chave derivada da mesma senha). Nas seguintes, a senha abre o cofre e o banco; errada, o banco e o cofre não são tocados: a tentativa é contada em `emissor-nfe.senhas-erradas` (só o número, para sobreviver ao fechar o app) e vai para a auditoria quando o banco abrir. "Bloquear" descarta a chave e fecha o banco (recusado enquanto um "Status da SEFAZ", uma emissão, um cancelamento ou uma consulta de nota está em andamento, para a operação não perder a gravação nem a auditoria); com o cofre fechado, todo comando de dados responde "cofre bloqueado". Emitente desativado não importa nem ativa certificado.

Pasta de dados (`app_data_dir` do identificador `br.emissor-nfe.app`; no macOS, `br.emissor-nfe`): `emissor-nfe.db` (+ `-wal`/`-shm`), `emissor-nfe.cofre`, `emissor-nfe.trava` (lock exclusivo do sistema: só uma instância abre a pasta) e `logs/emissor-nfe.AAAA-MM-DD.log` (14 dias, nunca com senha, certificado ou XML).

Certificado: o caminho do `.pfx` vem do seletor de arquivos do sistema, no lado Rust, e fica no estado da sessão; a interface só conhece um índice. O `.pfx` e a senha vão cifrados com AES-256-GCM, com contexto `certificado:{empresa}:{thumbprint}:{pfx|senha}`; há histórico e um só ativo por empresa.

Status da SEFAZ: certificado ativo decifrado em memória → `ClienteSefaz` (mTLS; o servidor é validado pelo repositório do sistema mais as ACs raiz ICP-Brasil v5, v10 e v11 embutidas, [ADR 0008](adr/0008-embedded-icp-brasil-roots.md), origem em `crates/app/raizes/ORIGEM.md`) → `consStatServ` → `cStat`, `xMotivo`, `tMed`. Uma consulta por emitente por vez; a auditoria guarda só o `cStat`, o `tMed` ou o tipo da falha.

Emissão ([ADR 0009](adr/0009-notes-in-db-and-app-idempotency.md)): "Revisar" monta a NF-e com o próximo número atual e não grava nada. "Confirmar" marca o emitente como ocupado (status, emissão e consulta do mesmo emitente esperam; "Bloquear" também) → confere de novo a disponibilidade e que o número ainda é o da revisão → cNF aleatório, assinatura e validação do `enviNFe` no XSD (`xmllint` do PATH com os XSD embutidos no binário, extraídos para `xsd/` na pasta de dados, que é só do usuário; a pasta temporária do sistema é compartilhada e outro usuário poderia preparar symlinks ou XSD trocados nela) → cliente da SEFAZ → **reserva**: numa transação, confere que o próximo número não mudou (compare-and-swap), grava a nota em `enviando` com a NF-e assinada e incrementa a numeração → envio → desfecho, gravado com os retornos na mesma transação da auditoria. Erro antes da reserva não consome número.

Itens: cada linha do formulário aponta um produto ativo do emitente e leva quantidade e preço digitados; descrição, NCM e unidade vêm do cadastro no momento da montagem (também no reenvio). Linha sem produto válido, produto repetido, quantidade ou preço inválidos e linha de R$ 0,00 são recusados com o número da linha, antes de reservar número.

Desfecho: 100/150 autorizada e 110/301–303 denegada, com o `procNFe` montado sobre os bytes guardados; 103 → uma consulta do recibo; 204, 539, retorno ilegível ou falha depois de começar o envio → incerta; sem conexão (nada chegou à SEFAZ) → rejeitada, reenviável; outro `cStat` → rejeitada, reenviável. Com uma nota incerta, o emitente não emite até o "Consultar na SEFAZ", que consulta pela chave da última tentativa ou, se o envio voltou 539 (no lote, no `protNFe` ou na consulta do recibo), pela chave do `xMotivo` (lida dos retornos guardados; o resultado vai para a tentativa consultada). Protocolo de uma tentativa da própria nota → autorizada ou denegada com a NF-e daquela tentativa; protocolo de chave alheia → rejeitada sem reenvio (número consumido); 217 → rejeitada, reenviável (ou sem reenvio, se veio de uma 539). O reenvio da rejeitada usa a mesma série e o mesmo número com chave nova; cada tentativa guarda a sua NF-e e os seus retornos. Nota que ficou em `enviando` (o app fechou no meio) vira incerta na próxima abertura do cofre. O app nunca reenvia sozinho.

Exportação: a pasta vem do seletor do sistema, no lado Rust. O `procNFe` sai byte a byte como guardado e o DANFE só da autorizada (com todos os `det`: a 1ª folha tem todos os quadros, as seguintes repetem o cabeçalho com a chave e continuam os itens); tudo é montado em memória e gravado com `create_new`: se um dos dois arquivos já existe, nada é gravado. A auditoria da emissão, da consulta e da exportação guarda série, número, chave e `cStat` (ou o tipo da falha), nunca XML nem dados do destinatário.

Cancelamento ([ADR 0010](adr/0010-cancellation-table-and-derived-status.md)): "Cancelar nota" só aparece na autorizada sem pedido pendente; o diálogo mostra a nota e avisa quando o `dhRecbto` do protocolo tem mais de 24 h (a SEFAZ decide). "Cancelar nota" marca o emitente como ocupado, como a emissão → confere a nota, a justificativa (sem os espaços das pontas, 15 a 255) e o certificado válido → lê o `nProt` do `procNFe` guardado → gera e assina o evento (`nSeqEvento` 1, `dhEvento` em -03:00) e valida o `envEvento` no XSD (`xsd/evento-cancelamento-v1.00/`, também embutido) → cliente da SEFAZ → grava o pedido em `enviando` com o evento assinado → `NFeRecepcaoEvento4` → desfecho, gravado com o retorno e a auditoria numa transação. 135, 136 ou 155: `registrado`, com o `procEventoNFe` montado sobre os bytes enviados, e a nota passa a ser lida como cancelada. Outro `cStat` (no lote ou no `retEvento`) ou sem conexão: `rejeitado`, e um novo pedido é outro registro, de novo com `nSeqEvento` 1. Falha depois do envio, retorno ilegível ou 573: `incerto`. O incerto só se resolve com "Consultar na SEFAZ" (`NFeConsultaProtocolo4` pela chave; o `nfe-xml` recorta o `evento` e o `retEvento` de cada `procEventoNFe` do `retConsSitNFe`): 101/151 com o evento casado (chave, 110111, `nSeqEvento` 1) → `registrado`, com o proc sobre o `evento` devolvido pela consulta (o registrado na SEFAZ, que após um 573 pode não ser o pedido do app; sem ele, sobre o guardado); 100 sem o evento → `rejeitado`; o resto continua incerto. O cancelamento incerto não bloqueia a emissão de outras notas (a pendência da emissão olha só `nota.situacao`), mas a própria nota não aceita novo pedido nem exportação. Pedido que ficou em `enviando` vira `incerto` na abertura do cofre. A justificativa fica só no banco cifrado e no histórico do detalhe; a auditoria (`nfe_cancelamento_enviado`, `_consultado`, `_interrompido`, `nfe_cancelada_exportada`) e o log levam série, número, chave e `cStat` ou o tipo da falha.

A exportação da cancelada grava `<chave>-procNFe.xml` (o mesmo da autorizada), `<chave>-110111-01-procEventoNFe.xml` e `<chave>-danfe.pdf` com a marca "CANCELADA" em todas as folhas (`nfe_pdf::gerar_danfe_cancelada`), com as mesmas regras de `create_new` e de não sobrescrever.

## Integrações externas
| Sistema | Para quê | Como autenticamos | Variáveis de ambiente |
|---|---|---|---|
| SEFAZ-SP homologação (SOAP 1.2, `homologacao.nfe.fazenda.sp.gov.br/ws/*4.asmx`) | status, autorização, recibo, consulta, evento, inutilização (no app: status, autorização, recibo, consulta e evento de cancelamento) | mTLS com o e-CNPJ A1 (senha pelo terminal); cadeia ICP-Brasil extra em PEM se o Windows não confiar no servidor | nenhuma |
| BrasilAPI (`brasilapi.com.br/api/cnpj/v1/`) | sugerir os dados do emitente no cadastro do app | nenhuma; só o CNPJ sai, quando o usuário pede | nenhuma |
| ViaCEP (`viacep.com.br/ws/`) | sugerir o endereço do emitente no cadastro do app | nenhuma; só o CEP sai, quando o usuário pede | nenhuma |
| `xmllint` (processo local) | validar todo XML no XSD versionado (`xsd/`) antes de enviar; o app usa o do PATH com os XSD embutidos | — | nenhuma |
| Fontes do sistema (Arial, Microsoft Sans Serif) | DANFE (CLI e exportação do app) | — | `WINDIR` (localização das fontes) |

## Decisões
Ver [adr/](adr/).
