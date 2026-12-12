# FCN Emissor NF-e

FCN Emissor NF-e: emissor de NF-e modelo 55 (leiaute 4.00 com IBS/CBS da reforma tributária) para pequenas empresas, escrito em Rust. Faz parte da família de emissores FCN, ao lado do FCN Emissor NFS-e.

> **Estado atual: Fase 0 — prova de conceito.** Só a CLI `nfe-poc`, só contra a **homologação da SEFAZ-SP**, sem valor fiscal. Veja a [spec 0001](docs/specs/0001-nfe-proof-of-concept/spec.md).

## Começando

```bash
direnv allow            # ou: devbox shell (Linux/macOS/WSL)
just setup              # git hooks e dependências
just check              # fmt-check + clippy + testes
```

### Windows sem devbox
```powershell
winget install Rustlang.Rustup Casey.Just jqlang.jq Gitleaks.Gitleaks GitHub.cli
pipx install pre-commit
```
A `nfe-poc` valida todo XML no XSD oficial com o `xmllint` antes de enviar: instale-o (por exemplo, `choco install xsltproc` ou pelo MSYS2) e deixe-o no `PATH`.

## Crates

| Crate | Papel |
|---|---|
| `nfe-core` | tipos de domínio, CNPJ, chave de acesso |
| `nfe-cert` | certificado A1 (cópia do Emissor de NFS-e) |
| `nfe-xml` | geração dos XML, C14N, XMLDSIG, validação XSD, leitura dos retornos |
| `nfe-sefaz` | SOAP 1.2 com mTLS para os web services da SEFAZ-SP (homologação) |
| `nfe-pdf` | DANFE simples em PDF |
| `nfe-poc` | CLI da prova de conceito |

Arquitetura: [docs/architecture.md](docs/architecture.md). Decisões: [docs/adr/](docs/adr/).

## Fluxo de trabalho

Desenvolvido com Claude Code em fluxo spec-driven (`/spec` → `/plan` → `/implement` → `/review` → `/ship`); detalhes em [docs/workflow.md](docs/workflow.md) e [CONTRIBUTING.md](CONTRIBUTING.md).

## Licença
[GNU AGPL-3.0-only](LICENSE) ([ADR 0003](docs/adr/0003-licenca-idioma-e-merge.md)).
