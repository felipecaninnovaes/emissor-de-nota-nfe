# Contrato de comandos do projeto.
# Claude Code, hooks, pre-commit e CI chamam SOMENTE estas receitas:
# troque a implementação, nunca o nome.

set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

# O SQLCipher do `nfe-db` compila o OpenSSL junto, e o perl do MSYS (o do Git Bash, que vem antes
# no PATH quando o just é chamado de lá) não consegue. No Windows, prefere o Strawberry Perl, que
# também é o dos runners do GitHub. Quem já define OPENSSL_SRC_PERL continua mandando.
export OPENSSL_SRC_PERL := env("OPENSSL_SRC_PERL", if os() == "windows" { if path_exists("C:/Strawberry/perl/bin/perl.exe") == "true" { "C:/Strawberry/perl/bin/perl.exe" } else { "perl" } } else { "perl" })

# Lista as receitas
default:
    @just --list --unsorted

# Instala os git hooks e baixa as dependências
setup:
    pre-commit install --install-hooks --hook-type pre-commit --hook-type commit-msg
    cargo fetch --locked

# Verificação completa do workspace (exigida pelo hook Stop; igual ao job `check` do CI)
check: fmt-check lint _test-workspace

# Abre o app desktop em modo de desenvolvimento
app:
    cargo run --locked -p emissor-nfe

# Formata todo o código
fmt:
    cargo fmt --all

# Falha se algum arquivo não estiver formatado
fmt-check:
    cargo fmt --all --check

# Formata um único arquivo .rs; outras extensões são ignoradas (chamado pelo hook PostToolUse).
# O caminho chega como variável de ambiente (`$file`), nunca interpolado no comando: um nome de
# arquivo com aspas ou `;` não vira código.
[windows]
fmt-file $file:
    if ($env:file -like '*.rs') { rustfmt --edition 2024 -- $env:file }

# Formata um único arquivo .rs; outras extensões são ignoradas (chamado pelo hook PostToolUse)
[unix]
fmt-file $file:
    case "$file" in *.rs) rustfmt --edition 2024 -- "$file" ;; esac

# Clippy em todo o workspace, avisos viram erro
lint:
    cargo clippy --workspace --all-targets --locked -- -D warnings

# Testes; aceita filtro e opções do cargo: just test -p nfe-xml, just test nome_do_teste
test *args:
    cargo test --locked {{args}}

# Testes do workspace para o check
[windows]
_test-workspace:
    cargo test --workspace --locked

# Testes do workspace para o check; identidade_mtls_a_partir_do_pfx só passa no Windows (fixture RC2-40 e OpenSSL 3)
[unix]
_test-workspace:
    cargo test --workspace --locked -- --skip identidade_mtls_a_partir_do_pfx

# Testes ignorados que precisam de xmllint e xmlsec1 no PATH (XSD oficial e conferência das assinaturas). Ficam de fora pfx_reais_abrem_ate_o_mac (precisa de PFX reais) e as consultas reais à BrasilAPI e ao ViaCEP (consulta_real, busca_real_por_endereco), para o CI não depender delas
test-xml:
    cargo test --workspace --locked -- --ignored --skip identidade_mtls_a_partir_do_pfx --skip pfx_reais_abrem_ate_o_mac --skip consulta_real --skip busca_real_por_endereco

# Licenças e alertas de segurança das dependências
deny:
    cargo deny check advisories licenses

# Build de release do workspace
build:
    cargo build --workspace --release --locked

# Compila o xmllint.exe (libxml2, fonte oficial com SHA-256 fixado) que vai no instalador do Windows; precisa de CMake e MSVC (ADR 0014)
[windows]
xmllint-instalador:
    powershell -NoLogo -NoProfile -ExecutionPolicy Bypass -File crates/app/xmllint/compilar.ps1

# Gera o instalador desta plataforma em target/release/bundle/ (docs/distribuicao.md); opções extras vão para o `cargo tauri build`
[windows]
instalador *args: xmllint-instalador
    Set-Location crates/app; cargo tauri build --config tauri.windows-xmllint.conf.json {{args}}

# Gera o instalador desta plataforma em target/release/bundle/ (docs/distribuicao.md); opções extras vão para o `cargo tauri build`
[unix]
instalador *args:
    cd crates/app && cargo tauri build {{args}}

# Procura segredos no histórico git
scan-secrets:
    gitleaks git --redact --no-banner .

# Roda todos os hooks do pre-commit em todos os arquivos
hooks-run:
    pre-commit run --all-files --show-diff-on-failure

# Atualiza as versões dos hooks do pre-commit
hooks-update:
    pre-commit autoupdate
