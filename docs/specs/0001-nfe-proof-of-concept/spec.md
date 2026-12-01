# 0001 — Prova de conceito da NF-e em homologação (Fase 0)

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-01
- **ADRs relacionados:** [0003](../../adr/0003-licenca-idioma-e-merge.md), [0004](../../adr/0004-repositorio-separado-com-crates-copiados.md), [0005](../../adr/0005-idempotencia-pela-chave-de-acesso.md), [0006](../../adr/0006-duplicidade-539-e-denegacao.md). Base: [analise-de-requisitos.md](../../analise-de-requisitos.md) §2.3, §2.4, §4.6, §4.7, §9.

## Contexto e problema
O emissor de NF-e modelo 55 vai reaproveitar a stack do Emissor de NFS-e (`D:\PROJECTS\emissor-de-nota`), mas a integração é outra: SOAP 1.2 com o autorizador da UF, leiaute 4.00 com IBS/CBS, chave de acesso de 44 dígitos, eventos e inutilização. Antes de investir no app desktop é preciso provar, de ponta a ponta e em homologação, que certificado A1, mTLS, assinatura XMLDSIG, leiaute e transporte SOAP são aceitos pela SEFAZ-SP. O repositório (`git@github.com:felipecaninnovaes/emissor-de-nota-nfe.git`) ainda é o modelo sem bootstrap, então esta spec inclui a fundação do workspace Rust.

## Objetivos
- Fundar o repositório: workspace Cargo, `justfile`, Devbox, CI e `CLAUDE.md` coerentes com o projeto atual (AGPL, código em pt-BR).
- CLI `nfe-poc` que, contra a **homologação da SEFAZ-SP**: consulta o status do serviço, autoriza uma NF-e mínima, consulta o protocolo, cancela, inutiliza uma faixa e gera um DANFE simples em PDF.
- Testes automáticos sem rede que cobrem montagem, chave, assinatura, XSD e leitura dos retornos.
- Um roteiro manual executado pelo usuário em homologação, com os `cStat` obtidos registrados em `docs/`.

## Fora de escopo
- App Tauri, interface, banco de dados (SQLite/SQLCipher), cofre e senha mestra.
- Produção: o código não conhece endpoints de Produção nem aceita `tpAmb=1`.
- UFs além de SP; SVC-AN/SVC-RS, EPEC e qualquer contingência.
- Carta de correção, manifestação, distribuição DF-e, consulta de cadastro.
- Motor de tributação: só o caso fixo Simples Nacional, CSOSN 102, PIS/COFINS sem incidência própria, IBS/CBS informativo.
- Mais de um item, transporte com transportadora, cobrança/duplicatas, documentos referenciados, NFC-e.
- DANFE completo conforme MOC (o PDF desta fase é só uma prova do código de barras e dos dados principais).
- Numeração automática: série e número vêm por argumento.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | O repositório (remoto `origin` = `git@github.com:felipecaninnovaes/emissor-de-nota-nfe.git`, branch padrão `main`) deve ter um workspace Cargo (Rust 2024, `rust-version` igual ao do projeto atual) com os crates `nfe-core`, `nfe-cert`, `nfe-xml`, `nfe-sefaz`, `nfe-pdf` e `nfe-poc`; `just check` executa fmt-check, clippy `-D warnings` e os testes do workspace; Devbox e CI (Windows) rodam o mesmo `just check`. | obrigatório |
| R2 | Licença AGPL-3.0-only; código, identificadores, comentários e mensagens em pt-BR; `CLAUDE.md`, ADR 0002 e `LICENSE` ajustados (merge por rebase, como o projeto atual), com ADR registrando a decisão. | obrigatório |
| R3 | `nfe-cert` e as partes de C14N inclusiva e assinatura XMLDSIG de `nfe-xml` são copiados do projeto atual, com os testes deles, sem mudança de comportamento. | obrigatório |
| R4 | `nfe-core` calcula a chave de acesso de 44 dígitos (cUF, AAMM, CNPJ, modelo 55, série, nNF, tpEmis, cNF, DV módulo 11), gera `cNF` aleatório de 8 dígitos diferente de `nNF`, e aceita CNPJ alfanumérico. | obrigatório |
| R5 | `nfe-xml` gera a NF-e mínima no leiaute 4.00 com o grupo IBS/CBS (NT 2025.002, versão vigente do pacote de schemas): emitente CRT 1, 1 item com CSOSN 102, venda interna (`idDest=1`, CFOP 5102), `modFrete=9`, um pagamento, `infRespTec`, `tpAmb=2`, e destinatário com o nome exigido em homologação (`NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL`). Ordem dos elementos conforme o XSD. | obrigatório |
| R6 | A NF-e, o pedido de cancelamento (evento 110111) e o pedido de inutilização são assinados com RSA-SHA1, C14N inclusiva, transformações enveloped + C14N, referência ao `Id` do elemento assinado e só o certificado final no `KeyInfo`. | obrigatório |
| R7 | Os XSD do pacote vigente da NF-e (com RTC) ficam versionados em `xsd/<pacote>/` com um README de origem; todo XML que a CLI envia é validado contra o XSD **antes** de ser enviado. | obrigatório |
| R8 | `nfe-sefaz` envia SOAP 1.2 (`application/soap+xml`, `nfeDadosMsg`) com mTLS pelo e-CNPJ A1, TLS 1.2+, sem seguir redirecionamentos, aos serviços de homologação da SEFAZ-SP: `NFeStatusServico4`, `NFeAutorizacao4` (síncrono, `indSinc=1`, um lote com uma nota), `NFeRetAutorizacao4` (quando a SEFAZ devolver recibo), `NFeConsultaProtocolo4`, `NFeRecepcaoEvento4` e `NFeInutilizacao4`. A comunicação fica atrás de um trait substituível por um simulado nos testes. | obrigatório |
| R9 | A leitura dos retornos extrai `cStat`, `xMotivo`, `nProt`, `dhRecbto`, `nRec` e o `protNFe`/`retEvento`/`retInutNFe`; autorizada (100) gera o `nfeProc` (NF-e assinada + `protNFe`) gravado exatamente como montado a partir do retorno. | obrigatório |
| R10 | A CLI `nfe-poc` tem os subcomandos `status`, `emitir`, `consultar`, `cancelar`, `inutilizar` e `danfe`. Certificado por caminho do `.pfx` e senha pedida no terminal (sem eco, nunca por argumento nem variável de ambiente); dados do emitente e do destinatário por um arquivo de configuração local fora do repositório (com `exemplos/` versionado sem dados reais); série e número por argumento. | obrigatório |
| R11 | Cada operação grava em uma pasta de saída o XML enviado e o retornado (`<chave>-nfe.xml`, `<chave>-procNFe.xml`, `<chave>-110111-01-procEvento.xml`, `inut-<serie>-<ini>-<fim>.xml`), e a CLI imprime `cStat`, `xMotivo` e protocolo. | obrigatório |
| R12 | Resposta duplicidade (204/539) ou falha de rede/timeout após o envio no `emitir` leva a CLI a consultar o protocolo pela chave antes de qualquer novo envio e a informar o resultado; nunca reenvia automaticamente. | obrigatório |
| R13 | `nfe-pdf` gera, a partir do `procNFe`, um DANFE simples em PDF com a chave em grupos de 4, o código de barras CODE-128 da chave (subconjunto C; com CNPJ alfanumérico, C nos dígitos e B nas letras), emitente, destinatário, item, totais, protocolo e a marca "SEM VALOR FISCAL", usando `krilla` (código de barras desenhado sem dependência nova, ou dependência justificada). | obrigatório |
| R14 | Nenhum segredo, `.pfx`, XML de cliente ou dado real entra no repositório ou em log; os testes usam o certificado autoassinado de teste copiado do projeto atual. | obrigatório |
| R15 | Roteiro manual em `docs/` (status → emitir → consultar → danfe → cancelar → inutilizar) executado pelo usuário em homologação SP, com data, `cStat` e observações de cada passo. | obrigatório |
| R16 | Mensagens de rejeição com orientação em pt-BR para os `cStat` encontrados no roteiro manual. | desejável |

## Critérios de aceite
Cada critério vira pelo menos um teste (CA15 é verificação manual).

- **CA1 (R1, R2)** — Dado o repositório recém-clonado no Windows, quando roda `just check`, então fmt-check, clippy e testes passam e o CI executa o mesmo comando.
- **CA2 (R3)** — Dado o certificado de teste copiado, quando os testes de `nfe-cert` e de assinatura rodam, então passam como no projeto atual (inclusive a conferência contra `xmlsec1`).
- **CA3 (R4)** — Dado UF 35, AAMM 2612, um CNPJ, série 1, número 123, tpEmis 1 e cNF conhecido, quando a chave é calculada, então tem 44 dígitos e o DV confere com um exemplo calculado à mão no teste.
- **CA4 (R4)** — Dado um `nNF`, quando `cNF` é gerado repetidas vezes, então tem sempre 8 dígitos e nunca é igual ao `nNF` com zeros à esquerda.
- **CA5 (R5, R7)** — Dado um emitente e destinatário de exemplo, quando a NF-e é montada e assinada, então valida no XSD do pacote versionado (`xmllint`) e contém o grupo IBS/CBS.
- **CA6 (R5)** — Dado `tpAmb=2`, quando a NF-e é montada, então o `xNome` do destinatário é o texto exigido em homologação, independentemente do nome configurado.
- **CA7 (R6)** — Dada a NF-e, o evento de cancelamento e a inutilização assinados, quando conferidos com `xmlsec1 --verify`, então as três assinaturas conferem.
- **CA8 (R7)** — Dado um XML que fere o XSD (ex.: campo obrigatório ausente), quando a CLI tenta enviá-lo, então o envio é recusado antes de qualquer requisição, com a mensagem do validador.
- **CA9 (R8, R9)** — Dada a SEFAZ simulada que devolve `retEnviNFe` com `protNFe` cStat 100, quando `emitir` roda, então o `procNFe` é gravado, contém a NF-e enviada e o protocolo, e a CLI imprime o `nProt`.
- **CA10 (R8, R9)** — Dada a SEFAZ simulada que devolve recibo (cStat 103), quando `emitir` roda, então a CLI consulta `NFeRetAutorizacao4` e trata o resultado como no CA9.
- **CA11 (R9)** — Dada a SEFAZ simulada que rejeita (ex.: cStat 2xx), quando `emitir` roda, então nada de `procNFe` é gravado e a CLI imprime `cStat` e `xMotivo`.
- **CA12 (R12)** — Dado timeout no envio, ou retorno 204/539, quando `emitir` roda, então a CLI chama `NFeConsultaProtocolo4` pela chave, grava o `procNFe` se a nota existir e não reenvia em nenhum caso.
- **CA13 (R8)** — Dada a SEFAZ simulada para `status`, `cancelar` (135) e `inutilizar` (102), quando cada subcomando roda, então os XMLs de retorno são lidos e gravados conforme R11.
- **CA14 (R13)** — Dado um `procNFe` de exemplo, quando `danfe` roda, então gera um PDF com a chave formatada e um código de barras CODE-128C cuja decodificação (teste com o padrão de barras esperado) devolve a chave.
- **CA15 (R15)** — Dado o certificado e a empresa de teste em SP, quando o usuário executa o roteiro em homologação, então obtém 107 no status, 100 na autorização, 100 na consulta, 135 no cancelamento e, na inutilização, 998 (serviço desativado em SP pelo Ajuste SINIEF 40/2026) com a orientação em pt-BR; 102 só em UF que ainda inutiliza. Tudo registrado no documento.
- **CA16 (R10, R14)** — Dado `nfe-poc` sem senha no terminal, quando qualquer subcomando que assina é executado, então a senha é pedida sem eco e não aparece em log nem em arquivo gravado.

## Casos de borda e erros
- Entrada vazia / nula / no limite / inválida: número fora de 1–999.999.999, série fora de 0–999, justificativa de cancelamento ou inutilização fora de 15–255 caracteres, faixa de inutilização com início > fim, caracteres fora do permitido pelo XSD → recusados antes do envio.
- Certificado: senha errada, vencido, sem EKU Client Authentication ou de CNPJ diferente do emitente → erro claro antes de montar a nota.
- Falha de dependência externa: timeout, TLS recusado (cadeia ICP-Brasil do servidor), HTTP 5xx, SOAP Fault, XML de retorno ilegível → mensagem explícita; após envio de nota, segue R12.
- Concorrência / repetição (idempotência): rodar `emitir` duas vezes com a mesma série/número gera a mesma chave somente se `cNF` e data forem iguais — a CLI deve detectar `procNFe` já existente na pasta para aquela série/número e recusar emitir de novo sem `--forcar`; `cancelar` repetido devolve o resultado da SEFAZ (ex.: 573/duplicidade de evento) sem tratar como falha da CLI.
- Consumo indevido (656): a CLI não repete chamadas em laço; o status é consultado uma vez por execução.

## Invariantes (o que não pode mudar)
- Comportamento do código copiado de `nfse-cert` e da assinatura/C14N de `nfse-xml` (mesmos testes passando).
- O projeto atual `D:\PROJECTS\emissor-de-nota` não é alterado.
- Nenhuma requisição a endpoint de Produção; `tpAmb` sempre 2.
- XML gerado só pelo gerador e escape de `nfe-xml`, nunca por `format!`.

## Restrições
- Segurança: senha só pelo terminal; `.gitignore` bloqueia `*.pfx`, `*.p12`, XMLs e a pasta de saída; gitleaks no pre-commit; `.claude/settings.json` bloqueia leitura de `.pfx`.
- O agente nunca executa o roteiro manual (R15): apenas o prepara e mostra os comandos.
- Dependências novas só com justificativa (licença compatível com AGPL, manutenção ativa); preferir as já usadas no projeto atual (`reqwest` native-tls, `roxmltree`, `rsa`, `krilla`, `clap`, `rpassword`).
- Plataforma principal Windows; testes que exigem `xmllint`/`xmlsec1` marcados `#[ignore]` e rodados no CI, como no projeto atual.

## Questões em aberto
- [x] Pacote de schemas exato (PL com RTC) e versão da NT 2025.002 em vigor na homologação SP em dez/2026. Resposta: `xsd/` junta PL_010h, PL_010d e PL_009 (origem e SHA-256 em `xsd/README.md`), e a NF-e foi autorizada com ele.
- [x] SP exige CSRT/`hashCSRT` no `infRespTec` em homologação? Resposta: não; a NF-e foi autorizada (cStat 100) sem CSRT em 01/12/2026.
- [ ] O servidor de homologação da SEFAZ-SP valida com a cadeia do repositório do Windows ou é preciso embarcar raízes ICP-Brasil já nesta fase? O navegador do Windows recusou a cadeia; falta registrar se a CLI precisou de `raizes_extras` no roteiro.
- [ ] Quais campos e valores do grupo IBS/CBS (CST, `cClassTrib`) usar para a venda do Simples Nacional na NF-e — confirmar com a contabilidade ou com a NT.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-01 | Criação | Fase 0 da [análise de requisitos](../../analise-de-requisitos.md) |
| 2026-12-01 | Endereço do repositório no GitHub em Contexto e R1; spec aprovada | Pedido do usuário |
| 2026-12-01 | CA15: a inutilização em SP espera 998 em vez de 102 | A homologação SP devolveu 998 "Serviço Desativado": o Ajuste SINIEF 40/2026 dispensou a inutilização em AC, BA e SP. Aprovado pelo usuário |
| 2026-12-01 | R13: CODE-128 subconjunto B para chave com CNPJ alfanumérico | O subconjunto C só codifica dígitos (achado da revisão) |
| 2026-12-01 | ADRs relacionados apontam para 0003–0006 | Os ADRs previstos foram criados |
| 2026-12-01 | R13: chave alfanumérica mistura os subconjuntos C e B | Só em B, as barras ficavam estreitas demais (cerca de 0,145 mm) para a caixa do DANFE (achado do /ship) |
| 2026-12-01 | Questões em aberto: respondidas as do pacote de schemas e do CSRT | Resultado do roteiro de homologação |
| 2026-12-01 | Status: implementada | Tarefas T1–T17 concluídas e roteiro de homologação executado (CA15) |
