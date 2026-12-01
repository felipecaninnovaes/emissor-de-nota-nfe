# Arquitetura

> Só o que **não** é óbvio lendo o código: fronteiras, fluxos, integrações e o porquê.

## Contexto
Fase 0 ([spec 0001](specs/0001-nfe-proof-of-concept/spec.md)): uma pessoa da empresa emissora roda a CLI `nfe-poc` no Windows com o e-CNPJ A1 dela e conversa com os web services de **homologação** da SEFAZ-SP. Não há banco de dados nem interface gráfica; o estado são os arquivos XML em `saida/`.

## Componentes
| Componente | Responsabilidade | Depende de |
|---|---|---|
| `nfe-core` | tipos e regras sem E/S: CNPJ (inclusive alfanumérico), série, número, chave de acesso | — |
| `nfe-cert` | abre o PKCS#12, inspeciona (CNPJ, validade, EKU) e assina RSA-SHA1 | `nfe-core` |
| `nfe-xml` | monta NF-e, pedidos, evento e inutilização; C14N + XMLDSIG; valida no XSD; lê retornos e monta os `proc` | `nfe-core`, `nfe-cert` |
| `nfe-sefaz` | envelope SOAP 1.2 e cliente HTTPS com mTLS; trait `Sefaz` | `nfe-cert` |
| `nfe-pdf` | DANFE simples a partir do `nfeProc` | — |
| `nfe-poc` | CLI: lê a config, pede a senha, orquestra, grava `saida/` | todos |

## Fluxos principais
`emitir`: config + série/número → chave → NF-e → assinatura → validação XSD (`xmllint`) → `enviNFe` síncrono → `protNFe` 100 → `nfeProc` gravado com os bytes da NF-e enviada. Recibo (103) → `NFeRetAutorizacao4`. Duplicidade 204, retorno ilegível ou falha depois do envio → consulta pela chave antes de qualquer reenvio (nunca automático); 539 → consulta a chave que a SEFAZ informa no `xMotivo`. Denegação (110/301–303) → `nfeProc` gravado, número consumido.

Arquivos em `saida/` (R11): `<chave>-nfe.xml` (NF-e assinada, gravada **antes** do envio), `<chave>-autorizacao-ret.xml`, `<chave>-procNFe.xml`, `<chave>-110111-NN-{evento,ret,procEvento}.xml`, `inut-<série>-<início>-<fim>{-ped,-ret,}.xml`. Repetir o mesmo cancelamento ou inutilização grava `-2`, `-3`... antes de `-evento`/`-ped`/`-ret`, sem apagar a tentativa anterior. Os `proc` juntam os bytes assinados enviados com o grupo recortado do retorno, sem re-serializar, e nunca são sobrescritos.

`danfe` lê só o `procNFe` gravado (e recusa nota denegada): não usa certificado nem rede. Código de barras CODE-128: chave numérica inteira no subconjunto C; com CNPJ alfanumérico, dígitos em C e letras em B, para manter o módulo acima de 0,19 mm.

Código de saída da CLI: 0 quando a operação se conclui, 2 quando a SEFAZ recusa, denega ou a situação fica incerta, 1 em erro fora da SEFAZ. Caminhos relativos do `nfe-poc.toml` (`saida`, `xsd`, `.pfx`, raízes) valem a partir da pasta do arquivo.

## Integrações externas
| Sistema | Para quê | Como autenticamos | Variáveis de ambiente |
|---|---|---|---|
| SEFAZ-SP homologação (SOAP 1.2, `homologacao.nfe.fazenda.sp.gov.br/ws/*4.asmx`) | status, autorização, recibo, consulta, evento, inutilização | mTLS com o e-CNPJ A1 (senha pelo terminal); cadeia ICP-Brasil extra em PEM se o Windows não confiar no servidor | nenhuma |
| `xmllint` (processo local) | validar todo XML no XSD versionado (`xsd/`) antes de enviar | — | nenhuma |
| Fontes do sistema (Arial, Microsoft Sans Serif) | DANFE | — | `WINDIR` (localização das fontes) |

## Decisões
Ver [adr/](adr/).
