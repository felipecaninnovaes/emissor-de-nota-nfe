# 0017 — Instalador e atualização automática do app

- **Status:** aprovada
- **Autor:** Felipe CN
- **Data:** 2026-12-16
- **ADRs relacionados:** [0007](../../adr/0007-copy-db-vault-and-app-from-nfse.md), [0014](../../adr/0014-installer-bundled-xmllint-and-updater-key.md)

## Contexto e problema
O app `emissor-nfe` só roda pelo `just app`, numa máquina com o Rust e o `xmllint` instalados. A spec 0002 deixou de fora os instaladores e a atualização automática, e a ADR 0007 deixou de fora o `tauri-plugin-updater`. O Emissor de NFS-e já distribui o app assim: o workflow **Instalador** gera MSI, DMG, AppImage e DEB a cada tag `vX.Y.Z`, publica a Release com o `latest.json`, e o app se atualiza sozinho a partir dela.

O NF-e tem uma dependência que o NFS-e não tem: cada emissão, cancelamento e carta de correção é validada no XSD pelo `xmllint` do PATH (spec 0003). Numa máquina Windows limpa ele não existe, e o app instalado não emitiria nada. A spec 0003 já previa que "o instalador resolve isso na fatia de distribuição".

## Objetivos
- Instalar o app no Windows, no macOS e no Linux sem ferramentas de desenvolvimento.
- Emitir, cancelar e enviar carta de correção logo depois de instalar, sem instalar o `xmllint` à parte no Windows.
- Atualizar o app instalado a partir das Releases, com o pacote conferido por assinatura.
- Repetir o processo de publicação do NFS-e: tag `vX.Y.Z` → Release com os pacotes, as assinaturas e o `latest.json`.

## Fora de escopo
- Assinatura de código do MSI (SmartScreen) e assinatura/notarização da Apple (Gatekeeper). Como no NFS-e, ficam pendentes.
- `xmllint` embutido no macOS e no Linux: o macOS já traz `/usr/bin/xmllint`; o DEB declara a dependência; o AppImage usa o do sistema.
- Validação XSD sem programa externo (validador em Rust).
- Backup, exportação `.nfemp`, e-mail e instância única entre usuários.
- Bump de versão e a primeira tag: ficam para quando a pessoa responsável pedir.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | `just instalador` gera, na máquina em que roda, o pacote da plataforma: Windows MSI (pt-BR), macOS `.app` e DMG, Linux AppImage e DEB. | obrigatório |
| R2 | No Windows, o MSI leva um `xmllint.exe` compilado do código-fonte do libxml2 (versão e SHA-256 fixados, sem dependências de DLL além das do sistema) e o aviso de licença do libxml2. | obrigatório |
| R3 | O app usa o `xmllint.exe` que está ao lado do executável quando ele existe; senão, o do PATH (desenvolvimento, macOS e Linux). | obrigatório |
| R4 | No Windows, o `xmllint` roda sem abrir janela de console. | obrigatório |
| R5 | O DEB depende de `libxml2-utils` (que traz o `xmllint`). | obrigatório |
| R6 | O workflow **Instalador** roda numa tag `v*`, manualmente ou em push na `main` que altere o `Cargo.lock` (aquecer o cache), gera os pacotes das quatro plataformas do NFS-e (Windows, macOS Apple Silicon e Intel, Linux), assinados para o atualizador, e só na tag publica a Release com os pacotes, os `.sig` e o `latest.json`. A tag precisa ser igual à versão de `crates/app/Cargo.toml`. | obrigatório |
| R7 | O app procura uma versão nova ao abrir o cofre (em silêncio, sem internet não é erro) e em Configurações → "Versão e atualizações"; havendo, mostra um aviso com "Atualizar agora". | obrigatório |
| R8 | "Atualizar agora" pede confirmação, baixa o pacote com o andamento, confere a assinatura com a chave pública embutida, instala e abre o app de novo (no Windows, `installMode: passive`). | obrigatório |
| R9 | A atualização é recusada enquanto há uma operação na SEFAZ (status, emissão, cancelamento, carta de correção ou consulta de nota) ou uma gravação na pasta das notas em andamento; durante o download e a instalação, nenhuma operação na SEFAZ começa. A trava fica no backend. | obrigatório |
| R10 | O build de desenvolvimento não procura atualização ao abrir. | desejável |

## Critérios de aceite
- **CA1 (R3)** — Dado um `xmllint.exe` na pasta do executável, quando o app monta o validador, então usa esse caminho; sem ele, usa `xmllint` do PATH.
- **CA2 (R3)** — Fora do Windows, o validador usa sempre `xmllint` do PATH.
- **CA3 (R9)** — Dado um emitente com operação na SEFAZ em andamento, quando a atualização é pedida, então é recusada com a mensagem "espere terminar…"; o mesmo com uma gravação na pasta das notas.
- **CA4 (R9)** — Dada uma atualização reservada, quando uma operação na SEFAZ tenta começar, então é recusada; quando a reserva é desfeita (download falhou), as operações voltam a começar.
- **CA5 (R2, R1)** — Dado o Windows com CMake e MSVC, quando `just instalador` roda, então sai um MSI em `target/release/bundle/msi/` que instala `xmllint.exe` e `libxml2-Copyright.txt` ao lado de `emissor-nfe.exe`, e esse `xmllint.exe` valida um `enviNFe` no XSD (verificação manual, registrada no PR).
- **CA6 (R6)** — O workflow passa no `actionlint`/pre-commit e usa só ações fixadas por SHA, como o do NFS-e.

## Casos de borda e erros
- Sem internet ao abrir: a procura falha em silêncio; em Configurações, a falha aparece no texto da situação.
- Release sem `latest.json` (antes da primeira tag): mesma coisa que sem internet.
- Download interrompido ou assinatura que não confere: o app mostra o erro, desfaz a reserva e continua funcionando na versão atual.
- `xmllint.exe` ausente ao lado do executável no Windows (instalação antiga, build local sem `just instalador`): cai no do PATH, com a mensagem de hoje orientando a instalar.

## Invariantes (o que não pode mudar)
- Nenhum XML sai para a SEFAZ sem passar no XSD.
- Pasta de dados, banco, cofre e identificador `br.emissor-nfe.app` não mudam: atualizar mantém tudo.
- `just check` e os testes não dependem do `xmllint` embutido nem de rede; nenhum teste chama o endpoint de atualização.
- A chave privada do atualizador nunca entra no repositório; só a pública, em `tauri.conf.json`.

## Restrições
- Licença: libxml2 é MIT (compatível com AGPL-3.0); o aviso de copyright vai junto do binário. `tauri-plugin-updater` é MIT/Apache-2.0.
- O código-fonte do libxml2 é baixado do servidor oficial do GNOME e conferido por SHA-256 fixado no script; nada é baixado sem conferir.
- Perder a chave privada obriga a reinstalar à mão a versão que trouxer a chave nova (como no NFS-e).

## Questões em aberto
- [x] Chave própria ou a do NFS-e? Própria (`~/.tauri/emissor-nfe.key`).
- [x] Plataformas: as quatro do NFS-e.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-16 | Criada, com as decisões tomadas na conversa (xmllint embutido, updater, quatro plataformas, chave própria) | pedido de gerar o instalador como no NFS-e |
