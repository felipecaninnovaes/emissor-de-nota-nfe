# 0014 — xmllint embutido no instalador do Windows e chave própria do atualizador

- **Status:** aceito
- **Data:** 2026-12-16
- **Decisores:** Felipe CN

## Contexto
A [spec 0017](../specs/0017-installer-and-auto-update/spec.md) distribui o app como o Emissor de NFS-e: instaladores nas Releases e atualização automática assinada. Duas escolhas são difíceis de reverter.

1. **O `xmllint`.** O app valida todo XML no XSD oficial chamando o `xmllint` (libxml2) do PATH ([`nfe-xml::xsd`](../../crates/nfe-xml/src/xsd.rs)): não há validador XSD maduro em Rust. O macOS já traz `/usr/bin/xmllint`, e no Linux ele vem de um pacote da distribuição. No Windows ele não existe, e o app instalado não emitiria.
2. **A chave do atualizador.** O app só instala um pacote assinado pela chave cuja parte pública vem embutida nele. Uma máquina instalada não aceita outra chave sem reinstalação manual.

## Opções consideradas
Para o `xmllint` no Windows:
1. **Compilar o libxml2 do código-fonte no build do instalador e levar o `xmllint.exe` no MSI.** Fonte oficial do GNOME com SHA-256 fixado, build estático (sem iconv, zlib, lzma nem ICU; UTF-8 e ISO-8859-1 bastam para a NF-e), CRT estático. Prós: nenhum binário de terceiros sem procedência; mesma versão do devbox. Contras: o build do MSI precisa de CMake e MSVC e leva um minuto a mais.
2. **Baixar um `xmllint.exe` pronto** (MSYS2, Chocolatey). Prós: rápido. Contras: binário de origem e dependências (DLLs do MinGW) que não controlamos.
3. **Exigir que a pessoa instale.** Prós: nada a fazer. Contras: o app instalado não emite, e o público não tem ferramentas de desenvolvimento.
4. **Ligar o libxml2 ao app** (crate de bindings) ou trocar por validador em Rust. Prós: sem processo externo. Contras: muda o `nfe-xml` e a CLI; bindings e validadores em Rust não estão maduros.

Para a chave:
1. **Chave própria** (`~/.tauri/emissor-nfe.key`), com os segredos no repositório do NF-e.
2. **A mesma do NFS-e.** Prós: menos segredos para guardar. Contras: um vazamento afeta os dois apps.

## Decisão
Escolhemos **compilar o libxml2 no build do instalador do Windows** (opção 1) e **uma chave própria**. O `xmllint.exe` vai como `externalBin` do Tauri, numa configuração passada só no `cargo tauri build` (`tauri.windows-xmllint.conf.json`), para o `cargo build`, o `clippy` e os testes continuarem sem ele. O app procura primeiro o `xmllint.exe` ao lado do próprio executável (pasta de instalação, que o usuário comum não altera) e depois o do PATH. O `nfe-xml` passa a abrir o `xmllint` sem janela de console no Windows.

## Consequências
- ✅ O MSI emite logo depois de instalar; a versão do libxml2 é a mesma do devbox e do CI.
- ✅ Nenhum binário pronto de terceiros entra no instalador.
- ⚠️ `just instalador` no Windows precisa de CMake e do MSVC (os runners do GitHub têm os dois).
- ⚠️ Atualizar o libxml2 é trocar versão e SHA-256 em `crates/app/xmllint/compilar.ps1` (e no `devbox.json`).
- ⚠️ Perder a chave privada obriga a reinstalar à mão a versão que trouxer a pública nova; ela fica fora do repositório, com cópia em local seguro.
- ⚠️ O AppImage depende do `xmllint` do sistema; o DEB declara `libxml2-utils`.
