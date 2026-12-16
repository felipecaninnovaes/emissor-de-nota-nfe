# 0017 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Abordagem
Copiar a distribuição do Emissor de NFS-e (`.github/workflows/instalador.yml`, `tauri.release.conf.json`, `comandos/atualizacao.rs`, `ui/js/atualizacao.js`, `docs/deploy.md`) e acrescentar o que é só do NF-e: o `xmllint` embutido no Windows e a trava da atualização no backend.

1. **xmllint.** `crates/app/xmllint/compilar.ps1` baixa o libxml2 (versão e SHA-256 fixados) de `download.gnome.org`, confere o hash, compila com CMake/MSVC (estático, sem iconv/zlib/lzma/ICU/HTTP, CRT estático) e copia `xmllint.exe` para `crates/app/binaries/xmllint-x86_64-pc-windows-msvc.exe` e o `Copyright` para `crates/app/binaries/libxml2-Copyright.txt` (pasta ignorada pelo git). `tauri.windows-xmllint.conf.json` declara o `externalBin` e o recurso de licença; entra só no `cargo tauri build`. `xsd::programa_xmllint` escolhe o executável ao lado do app ou o do PATH. `nfe-xml::Xmllint` passa `CREATE_NO_WINDOW` no Windows.
2. **Atualização.** `tauri-plugin-updater` (mesma versão do NFS-e), `plugins.updater` em `tauri.conf.json` com a chave pública e o endpoint `releases/latest/download/latest.json` do repositório do NF-e. A trava: `Estado` ganha `atualizando` e `servicos::atualizacao::reservar`, que, sob o mutex de `em_andamento`, confere que nada está em andamento e marca; `EmAndamento::marcar` recusa com a marca. Os comandos `procurar_atualizacao` e `instalar_atualizacao` ficam em `comandos.rs`. A interface copia `atualizacao.js` do NFS-e, sem as guardas em JS (o backend recusa).
3. **Bundle e publicação.** `bundle.active` com `targets` `msi`, WiX em pt-BR, WebView2 por bootstrapper, `macOS.minimumSystemVersion` 11.0, `linux.deb.depends` `libxml2-utils`. `just instalador` monta o comando por plataforma. O workflow chama as receitas do `just`.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| `externalBin` direto no `tauri.conf.json` ou no `tauri.windows.conf.json` | o `tauri-build` exige o arquivo em todo `cargo build`, e `just check` passaria a depender do libxml2 compilado |
| Guardas da atualização só em JS, como no NFS-e | a regra fica no backend; o JS não sabe das operações iniciadas por outra tela |
| Recurso (`bundle.resources`) em vez de `externalBin` | o `externalBin` já vai para a pasta do executável, que é onde o app procura |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `crates/nfe-xml/src/xsd.rs` | `CREATE_NO_WINDOW` no Windows | R4 |
| `crates/app/src/xsd.rs` | `programa_xmllint` | R3 |
| `crates/app/src/estado.rs`, `servicos/atualizacao.rs` | reserva da atualização e recusa em `EmAndamento::marcar` | R9 |
| `crates/app/src/{comandos,main}.rs`, `Cargo.toml`, `deny.toml` | plugin e comandos do updater | R7, R8 |
| `crates/app/ui/` | cartão "Versão e atualizações", aviso e `atualizacao.js` | R7, R8, R10 |
| `crates/app/tauri*.json`, `crates/app/xmllint/` | bundle, release e xmllint | R1, R2, R5 |
| `justfile`, `.github/workflows/instalador.yml` | `just xmllint-instalador`, `just instalador`, workflow | R1, R6 |
| `docs/distribuicao.md`, `architecture.md`, `CHANGELOG.md`, `README.md` | documentação | — |

## Contratos alterados
Comandos Tauri novos: `procurar_atualizacao`, `instalar_atualizacao`; evento `progresso-atualizacao`. Nada muda no banco nem nos XMLs.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R3 / CA1, CA2 | unitário | `app::xsd::tests` |
| R9 / CA3, CA4 | unitário | `app::servicos::atualizacao::testes` |
| R1, R2 / CA5 | manual | `just instalador` no Windows; instalar e validar um XML |
| R6 / CA6 | pre-commit (check-yaml) e execução manual do workflow | CI |

## Riscos e mitigação
- CMake do libxml2 muda opções entre versões: as opções desconhecidas só geram aviso; a versão é fixada.
- Chave pública errada no `tauri.conf.json`: a primeira atualização falharia com assinatura inválida. Mitigação: conferir o `.pub` lido de `~/.tauri/emissor-nfe.key.pub`.

## Rollback
Reverter os commits; nenhuma migração. Máquinas já instaladas continuam na versão que têm.

## Decisões que viram ADR
- → ADR 0014: xmllint embutido e chave própria do atualizador.
