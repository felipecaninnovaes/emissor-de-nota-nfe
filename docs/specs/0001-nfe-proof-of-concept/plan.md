# 0001 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

Decisões tomadas com o usuário no `/plan`:
- Validação XSD em tempo de execução por **`xmllint` externo** chamado pela CLI (sem shell, argumentos como vetor), atrás de um trait; sem `xmllint`, os comandos que enviam recusam.
- O pacote XSD é baixado do Portal da NF-e pelo agente, **com confirmação** do usuário (arquivo, origem, tamanho), na T8.
- Commits e títulos de PR: Conventional Commits com **assunto em pt-BR**, como no Emissor de NFS-e.

## Abordagem
Repositório separado, com crates **copiados** do Emissor de NFS-e (`D:\PROJECTS\emissor-de-nota`, que não é alterado), seguindo os padrões dele:

- **Workspace:** `resolver = "3"`, `members = ["crates/*"]`, `edition = "2024"`, `rust-version = "1.88"`, `license = "AGPL-3.0-only"`; `rust-toolchain.toml` 1.97.1; perfis dev/release iguais aos do `Cargo.toml` do projeto atual; `rustfmt.toml` com `max_width = 120`; `deny.toml` com a mesma allow-list de licenças.
- **`nfe-cert`** ← `nfse-cert/src/{lib.rs,ber.rs}` e `tests/fixtures/teste-ecnpj-*.{pfx,pem}`. Única mudança: `nfse_core::Cnpj` → `nfe_core::Cnpj`.
- **`nfe-xml`** ← `nfse-xml/src/{c14n.rs,assinatura.rs,escrita.rs}` com os testes. `assinar(xml, id, assinante)` (`nfse-xml/src/assinatura.rs:90`) já insere `<Signature>` sem prefixo como último filho do pai do elemento referenciado — o lugar exigido em `NFe`, `evento` e `inutNFe`. O `format!` interno da assinatura (exceção já documentada no projeto atual) é mantido para não mudar comportamento (R3).
- **`nfe-sefaz`** segue `ClienteSefin::com_url_base` (`nfse-nacional/src/lib.rs:144-164`): `Identity::from_pkcs12_der`, `tls_backend_native`, `redirect(Policy::none())`, `min_tls_version(TLS_1_2)`, timeouts de 15 s/90 s, teto de resposta de 10 MiB; trait assíncrono `Sefaz` substituível por `SefazSimulada` (padrão `Sefin`/`SefinSimulada`); erro dividido em `SemConexao` (pode reenviar) × `Incerto` (precisa reconciliar), como `classificar_envio` (`:411`).
- **`nfe-pdf`** reaproveita `fontes.rs` (`Fontes::do_sistema`) e o desenho por retângulos de `desenhar_qr` (`nfse-pdf/src/lib.rs:312`) para o CODE-128C, escrito à mão (tabela de 107 padrões, start C = 105, pares 00–99, checksum módulo 103, stop) — **sem dependência nova**.
- **`nfe-poc`**: `clap` derive + `rpassword` + `Zeroizing`, como `nfse-poc/src/main.rs:161-167`, **mas sem** variável de ambiente para a senha (R10 proíbe). Runtime `tokio` current-thread.
- **Endpoints:** só homologação SP, constantes em `nfe-sefaz` (`https://homologacao.nfe.fazenda.sp.gov.br/ws/<servico>4.asmx`, conferidas no Portal na T12). Não existe tipo nem constante de Produção; `tpAmb` é sempre `2`.
- **Retornos:** lidos com `roxmltree`; `nfeProc`/`procEventoNFe`/`procInutNFe` montados juntando os **bytes** do XML assinado enviado com o `protNFe`/`retEvento`/`retInutNFe` recortado do retorno, sem re-serializar.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Crates compartilhados por git dependency | Análise §2.3: acopla dois produtos antes do MVP; revisitar depois (ADR 0004). |
| Crate `libxml` (FFI) para XSD | Build da libxml2 no Windows e no CI; decisão do usuário: `xmllint` externo. |
| Crate de código de barras | CODE-128C é uma tabela fixa e poucas dezenas de linhas; evita dependência. |
| `reqwest` blocking | Diverge do código copiado (async) e do futuro app Tauri. |
| Senha também por variável de ambiente (como no NFS-e) | R10 proíbe explicitamente. |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `deny.toml`, `justfile`, `devbox.json`, `.gitignore`, `.env.example` | fundação Rust; receita `just test-xml` (testes `#[ignore]` com xmllint/xmlsec1); `.gitignore` com `*.pfx`/`*.p12`/`*.xml` (reabrindo `xsd/**`, `**/tests/fixtures/**`, `exemplos/**`), `/saida/` e a config local | R1, R14 |
| `LICENSE`, `CLAUDE.md`, `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, `docs/workflow.md`, `docs/architecture.md`, `.github/*` | AGPL, pt-BR, merge por rebase, sem `TODO(bootstrap)` | R1, R2 |
| `docs/adr/0003-*` (e marca “substituído por 0003” em 0002 para Idioma/Público/Git), `0004-*`, `0005-*` | decisões | R2, R3, R12 |
| `.github/workflows/ci.yml`, `.claude/rules/ci.md` | job `check` em `windows-latest` (toolchain + `just` + `just check`); job `xml` em ubuntu via devbox (`just test-xml`, pre-commit, gitleaks); job `licencas` (`cargo deny`) | R1 |
| `.claude/settings.json` | negar leitura de `saida/**` e da config local | R14 |
| `crates/nfe-core` | `Cnpj` (numérico e alfanumérico, NT 2026.004), `Uf`, `Serie`, `NumeroNf`, `Justificativa`, `ChaveAcesso` (DV módulo 11), `gerar_cnf` | R4 |
| `crates/nfe-cert` | cópia | R3 |
| `crates/nfe-xml` | cópia (c14n, assinatura, escrita) + `nfe.rs`, `evento.rs`, `inutilizacao.rs`, `pedidos.rs` (consStatServ, consSitNFe, consReciNFe, enviNFe), `retornos.rs`, `proc.rs`, `xsd.rs` (trait `ValidadorXsd` + `Xmllint`) | R3, R5, R6, R7, R9 |
| `xsd/<pacote>/` + `README.md` | schemas oficiais vigentes com RTC | R7 |
| `crates/nfe-sefaz` | envelope SOAP 1.2, cliente mTLS, trait `Sefaz`, endpoints de homologação SP, raízes extras opcionais (PEM) | R8 |
| `crates/nfe-pdf` | `fontes.rs` (cópia), `code128.rs`, `danfe.rs` | R13 |
| `crates/nfe-poc` + `exemplos/nfe-poc.toml` | CLI, config (`toml` + `serde`), gravação em `saida/`, reconciliação R12, `--forcar`, mensagens | R10, R11, R12, R16 |
| `docs/roteiro-homologacao-sp.md` | roteiro manual + registro dos `cStat` | R15 |

## Contratos alterados
Novos: CLI `nfe-poc {status|emitir|consultar|cancelar|inutilizar|danfe}`, formato do `nfe-poc.toml` (exemplo versionado em `exemplos/`), nomes dos arquivos em `saida/` (R11). Nada pré-existente a migrar.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R1 / CA1 | CI + `just check` | `.github/workflows/ci.yml` |
| R3 / CA2 | unitários copiados + `#[ignore]` com xmlsec1 | `nfe-cert/src/lib.rs`, `nfe-xml/src/assinatura.rs` |
| R4 / CA3, CA4 | unitário | `nfe-core/src/chave.rs` |
| R5, R7 / CA5 | `#[ignore]` xmllint no XSD versionado | `nfe-xml/src/nfe.rs::valida_no_xsd_oficial` |
| R5 / CA6 | unitário | `nfe-xml/src/nfe.rs` |
| R6 / CA7 | `#[ignore]` `xmlsec1 --verify` (NF-e, evento, inutilização) | `nfe-xml/tests/assinaturas.rs` |
| R7 / CA8 | integração com validador simulado + `#[ignore]` real | `nfe-poc/tests/xsd.rs` |
| R8, R9 / CA9–CA11, CA13 | integração com `SefazSimulada` | `nfe-poc/tests/fluxos.rs` |
| R12 / CA12 | integração (timeout, 204, 539) | `nfe-poc/tests/reconciliacao.rs` |
| R13 / CA14 | unitário (decodificação do padrão de barras) + geração do PDF | `nfe-pdf/src/code128.rs`, `nfe-pdf/src/danfe.rs` |
| R14 / CA16 | integração: senha por leitor injetável; varredura de `saida/` e dos logs | `nfe-poc/tests/senha.rs` |
| R15 / CA15 | manual, pelo usuário | `docs/roteiro-homologacao-sp.md` |
| Casos de borda (série, número, justificativa, faixa) | unitário | `nfe-core` |

## Riscos e mitigação
- **Endpoints ou SOAPAction de SP divergentes** → conferir no Portal na T12; teste garante que só há URLs de homologação.
- **Cadeia TLS da SEFAZ-SP fora do repositório do Windows** → `raizes_extras` (PEM) opcional na config, via `add_root_certificate`.
- **CSRT exigido em SP** → campos `id_csrt`/`csrt` opcionais; `hashCSRT = base64(SHA-1(CSRT + chave))` implementado e testado; o usuário só obtém o CSRT se a SEFAZ exigir.
- **IBS/CBS para o Simples (CST, `cClassTrib`, alíquotas de 2026)** → valores na config com padrão tirado da NT na T9; confirmar com a contabilidade antes do roteiro.
- **`xmllint` ausente no Windows** → mensagem orientando a instalação (MSYS2 ou Chocolatey `xsltproc`); caminho configurável.
- **Fixture `legacy` falha no Linux (OpenSSL 3)** → mesmo `_test-workspace` do projeto atual, que pula `identidade_mtls_a_partir_do_pfx` fora do Windows.

## Rollback
PoC sem Produção: reverter o PR. Notas emitidas em homologação não têm valor fiscal; numeração abandonada é inutilizada no próprio roteiro.

## Decisões que viram ADR
- → ADR 0003: AGPL-3.0-only; código, mensagens e commits em pt-BR; merge por rebase (substitui itens do ADR 0002).
- → ADR 0004: repositório separado com crates copiados do Emissor de NFS-e.
- → ADR 0005: chave de acesso como chave de idempotência; consultar antes de qualquer reenvio.
