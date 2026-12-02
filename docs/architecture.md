# Arquitetura

> Só o que **não** é óbvio lendo o código: fronteiras, fluxos, integrações e o porquê.

## Contexto
Fase 0 ([spec 0001](specs/0001-nfe-proof-of-concept/spec.md)): uma pessoa da empresa emissora roda a CLI `nfe-poc` no Windows com o e-CNPJ A1 dela e conversa com os web services de **homologação** da SEFAZ-SP. Não há banco de dados nem interface gráfica; o estado são os arquivos XML em `saida/`.

Fase 1, primeira fatia ([spec 0002](specs/0002-desktop-app-foundation/spec.md)): o app desktop `emissor-nfe` (Tauri 2) abre atrás de uma senha mestra, guarda emitentes e certificados A1 num banco SQLCipher e consulta o status da SEFAZ-SP em homologação. Ainda não emite. O banco, o cofre e o app são cópias do Emissor de NFS-e ([ADR 0007](adr/0007-copy-db-vault-and-app-from-nfse.md)).

## Componentes
| Componente | Responsabilidade | Depende de |
|---|---|---|
| `nfe-core` | tipos e regras sem E/S: CNPJ (inclusive alfanumérico), série, número, chave de acesso | — |
| `nfe-cert` | abre o PKCS#12, inspeciona (CNPJ, validade, EKU) e assina RSA-SHA1 | `nfe-core` |
| `nfe-xml` | monta NF-e, pedidos, evento e inutilização; C14N + XMLDSIG; valida no XSD; lê retornos e monta os `proc` | `nfe-core`, `nfe-cert` |
| `nfe-sefaz` | envelope SOAP 1.2 e cliente HTTPS com mTLS; trait `Sefaz` | `nfe-cert` |
| `nfe-pdf` | DANFE simples a partir do `nfeProc` | — |
| `nfe-poc` | CLI: lê a config, pede a senha, orquestra, grava `saida/` | `nfe-core`, `nfe-cert`, `nfe-xml`, `nfe-sefaz`, `nfe-pdf` |
| `nfe-db` | banco SQLCipher (WAL, `synchronous = FULL`, migrações), cofre (Argon2id + AES-256-GCM), emitentes, certificados e auditoria | `nfe-core`, `nfe-cert` |
| `app` (`emissor-nfe`) | biblioteca com o estado da sessão e os serviços (testados sem janela); binário Tauri com comandos finos e a interface em `ui/` (HTML/CSS/JS sem bundler) | `nfe-db`, `nfe-sefaz`, `nfe-xml` |

## Fluxos principais
`emitir`: config + série/número → chave → NF-e → assinatura → validação XSD (`xmllint`) → `enviNFe` síncrono → `protNFe` 100 → `nfeProc` gravado com os bytes da NF-e enviada. Recibo (103) → `NFeRetAutorizacao4`. Duplicidade 204, retorno ilegível ou falha depois do envio → consulta pela chave antes de qualquer reenvio (nunca automático); 539 → consulta a chave que a SEFAZ informa no `xMotivo`. Denegação (110/301–303) → `nfeProc` gravado, número consumido.

Arquivos em `saida/` (R11): `<chave>-nfe.xml` (NF-e assinada, gravada **antes** do envio), `<chave>-autorizacao-ret.xml`, `<chave>-procNFe.xml`, `<chave>-110111-NN-{evento,ret,procEvento}.xml`, `inut-<série>-<início>-<fim>{-ped,-ret,}.xml`. Repetir o mesmo cancelamento ou inutilização grava `-2`, `-3`... antes de `-evento`/`-ped`/`-ret`, sem apagar a tentativa anterior. Os `proc` juntam os bytes assinados enviados com o grupo recortado do retorno, sem re-serializar, e nunca são sobrescritos.

`danfe` lê só o `procNFe` gravado (e recusa nota denegada): não usa certificado nem rede. Código de barras CODE-128: chave numérica inteira no subconjunto C; com CNPJ alfanumérico, dígitos em C e letras em B, para manter o módulo acima de 0,19 mm.

Código de saída da CLI: 0 quando a operação se conclui, 2 quando a SEFAZ recusa, denega ou a situação fica incerta, 1 em erro fora da SEFAZ. Caminhos relativos do `nfe-poc.toml` (`saida`, `xsd`, `.pfx`, raízes) valem a partir da pasta do arquivo.

### App desktop
Abertura: na primeira vez, a senha mestra cria `emissor-nfe.cofre` (sal e parâmetros do Argon2id, sem segredo) e `emissor-nfe.db` (SQLCipher com chave derivada da mesma senha). Nas seguintes, a senha abre o cofre e o banco; errada, o banco e o cofre não são tocados: a tentativa é contada em `emissor-nfe.senhas-erradas` (só o número, para sobreviver ao fechar o app) e vai para a auditoria quando o banco abrir. "Bloquear" descarta a chave e fecha o banco (recusado enquanto um "Status da SEFAZ" está em andamento, para a consulta não perder a auditoria); com o cofre fechado, todo comando de dados responde "cofre bloqueado". Emitente desativado não importa nem ativa certificado.

Pasta de dados (`app_data_dir` do identificador `br.emissor-nfe.app`; no macOS, `br.emissor-nfe`): `emissor-nfe.db` (+ `-wal`/`-shm`), `emissor-nfe.cofre`, `emissor-nfe.trava` (lock exclusivo do sistema: só uma instância abre a pasta) e `logs/emissor-nfe.AAAA-MM-DD.log` (14 dias, nunca com senha, certificado ou XML).

Certificado: o caminho do `.pfx` vem do seletor de arquivos do sistema, no lado Rust, e fica no estado da sessão; a interface só conhece um índice. O `.pfx` e a senha vão cifrados com AES-256-GCM, com contexto `certificado:{empresa}:{thumbprint}:{pfx|senha}`; há histórico e um só ativo por empresa.

Status da SEFAZ: certificado ativo decifrado em memória → `ClienteSefaz` (mTLS; o servidor é validado pelo repositório do sistema mais as ACs raiz ICP-Brasil v5, v10 e v11 embutidas, [ADR 0008](adr/0008-embedded-icp-brasil-roots.md), origem em `crates/app/raizes/ORIGEM.md`) → `consStatServ` → `cStat`, `xMotivo`, `tMed`. Uma consulta por emitente por vez; a auditoria guarda só o `cStat`, o `tMed` ou o tipo da falha.

## Integrações externas
| Sistema | Para quê | Como autenticamos | Variáveis de ambiente |
|---|---|---|---|
| SEFAZ-SP homologação (SOAP 1.2, `homologacao.nfe.fazenda.sp.gov.br/ws/*4.asmx`) | status, autorização, recibo, consulta, evento, inutilização | mTLS com o e-CNPJ A1 (senha pelo terminal); cadeia ICP-Brasil extra em PEM se o Windows não confiar no servidor | nenhuma |
| BrasilAPI (`brasilapi.com.br/api/cnpj/v1/`) | sugerir os dados do emitente no cadastro do app | nenhuma; só o CNPJ sai, quando o usuário pede | nenhuma |
| ViaCEP (`viacep.com.br/ws/`) | sugerir o endereço do emitente no cadastro do app | nenhuma; só o CEP sai, quando o usuário pede | nenhuma |
| `xmllint` (processo local) | validar todo XML no XSD versionado (`xsd/`) antes de enviar | — | nenhuma |
| Fontes do sistema (Arial, Microsoft Sans Serif) | DANFE | — | `WINDIR` (localização das fontes) |

## Decisões
Ver [adr/](adr/).
