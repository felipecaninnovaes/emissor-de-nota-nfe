# Instalador, publicação e atualização

Como gerar o instalador do app `emissor-nfe`, publicar uma versão e como ele se atualiza ([spec 0017](specs/0017-installer-and-auto-update/spec.md), [ADR 0014](adr/0014-installer-bundled-xmllint-and-updater-key.md)). Copiado do processo do Emissor de NFS-e, com o `xmllint` a mais.

## Instaladores

`just instalador` gera o pacote da plataforma em que roda, em `target/release/bundle/` (com `--target`, em `target/<alvo>/release/bundle/`). Os pacotes de cada sistema estão em `crates/app/tauri.conf.json` (Windows) e em `tauri.macos.conf.json` e `tauri.linux.conf.json`.

| Sistema | Pacotes | `xmllint` |
|---|---|---|
| Windows | MSI em pt-BR (`bundle/msi/`) | `xmllint.exe` compilado do libxml2, instalado ao lado de `emissor-nfe.exe`, com `libxml2-Copyright.txt` |
| macOS | `.app` e DMG | o do sistema (`/usr/bin/xmllint`) |
| Linux | AppImage e DEB | o do sistema; o DEB depende de `libxml2-utils` |

Precisa do `tauri-cli` (o CI usa a 2.12.4):

```bash
cargo install tauri-cli --version "^2" --locked
```

No Windows, `just instalador` roda antes `just xmllint-instalador`, que precisa do CMake e do Visual Studio com as ferramentas de C++ (o Tauri baixa o WiX na primeira vez). O script `crates/app/xmllint/compilar.ps1` baixa o libxml2 de `download.gnome.org`, confere o SHA-256 fixado, compila estático (sem iconv, zlib, lzma, ICU nem rede; só `KERNEL32` e `bcrypt` como dependências) e deixa o resultado em `crates/app/binaries/` (ignorada pelo git). A configuração `tauri.windows-xmllint.conf.json` põe o binário no MSI; ela só entra no `cargo tauri build`, para o `cargo build` e o `just check` não dependerem dele. O app usa o `xmllint.exe` ao lado do executável quando existe e, senão, o do PATH.

No Linux, o build precisa de `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf` e `libxdo-dev`.

O build local não assina. Para assinar, defina `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` e rode `just instalador --config tauri.release.conf.json`.

Para atualizar o libxml2: troque `$versao` e `$sha256` em `compilar.ps1` (o hash publicado em `libxml2-X.Y.Z.sha256sum`, ao lado do `.tar.xz`) e a versão no `devbox.json`, que o CI usa nos testes de XSD.

## Publicar uma versão

1. Suba `version` em `crates/app/Cargo.toml` e atualize o `Cargo.lock` (um `cargo check` basta).
2. No [CHANGELOG.md](../CHANGELOG.md), mova o `[Unreleased]` para a seção da versão nova, com a data.
3. Commit `chore(release): versão X.Y.Z` numa branch, com PR.
4. Depois do merge, na `main` atualizada, crie a tag anotada e envie:

```bash
git tag -a vX.Y.Z -m "Versão X.Y.Z"
```

```bash
git push origin vX.Y.Z
```

O workflow **Instalador** (`.github/workflows/instalador.yml`) roda na tag `v*`, manualmente (Actions → Instalador → Run workflow; os pacotes ficam só como artefatos) ou em push na `main` que altere o `Cargo.lock` (só para aquecer o cache; nada é publicado). Ele tem dois jobs:

1. **build**, em matriz (Windows, macOS Apple Silicon, macOS Intel, Linux Ubuntu 22.04): confere que a tag é igual à versão de `crates/app/Cargo.toml`; não roda os testes (o CI da `main` já cobre); gera os pacotes assinados com `just instalador --config tauri.release.conf.json`; renomeia sem espaços (o GitHub troca espaço por ponto nos anexos) e guarda um fragmento com a assinatura e o endereço de cada plataforma;
2. **publicar** (só na tag, depois de todos os builds): junta os fragmentos no `latest.json` e cria a Release com os pacotes, os `.sig` e o `latest.json`. Se uma plataforma falhar, nada é publicado.

| Plataforma (`latest.json`) | Baixado pelo atualizador | Instalação manual |
|---|---|---|
| `windows-x86_64` | `FCN-Emissor-NF-e_<v>_x64_pt-BR.msi` | o mesmo MSI |
| `darwin-aarch64` | `FCN-Emissor-NF-e_<v>_aarch64.app.tar.gz` | `..._aarch64.dmg` |
| `darwin-x86_64` | `FCN-Emissor-NF-e_<v>_x64.app.tar.gz` | `..._x64.dmg` |
| `linux-x86_64` | `FCN-Emissor-NF-e_<v>_amd64.AppImage` | o AppImage ou `..._amd64.deb` |

## Atualização automática

Ao abrir o cofre, o app consulta `releases/latest/download/latest.json` do repositório em segundo plano (o build de desenvolvimento não consulta), e em Configurações → "Versão e atualizações" há "Procurar atualizações". Se há versão nova, aparece o aviso com "Atualizar agora": o app baixa o pacote, confere a assinatura com a chave pública de `plugins.updater.pubkey` (em `tauri.conf.json`), instala e abre de novo (no Windows, o instalador `passive` reabre o app; no macOS e no Linux, o próprio app chama `restart()`, e a abertura espera até 3 s pela trava de instância que o processo antigo ainda segura). A pasta de dados, o banco e o cofre não mudam.

O backend recusa a atualização enquanto há operação na SEFAZ (status, emissão, cancelamento, carta de correção, consulta de nota) ou gravação na pasta das notas em andamento, e nenhuma operação na SEFAZ começa durante o download e a instalação (`Estado::reservar_atualizacao`). No Linux, só a instalação por AppImage se atualiza sozinha; quem instalou o DEB baixa a versão nova à mão.

## Chave de assinatura

- A chave privada fica em `~/.tauri/emissor-nfe.key` (gerada com `cargo tauri signer generate -w ~/.tauri/emissor-nfe.key`), separada da do Emissor de NFS-e. O conteúdo e a senha vão para os segredos do repositório `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
- Sem os segredos, o build da Release falha.
- **Perder a chave** obriga a reinstalar à mão a versão que trouxer a chave pública nova: as máquinas instaladas não aceitam atualização assinada por outra chave. Guarde uma cópia da chave e da senha fora da máquina.
- Pendente: assinatura de código do MSI (alerta do SmartScreen) e assinatura/notarização da Apple (sem elas, o Gatekeeper pede "Abrir mesmo assim" na primeira execução). A assinatura do Tauri, que protege a atualização, é outra coisa.
