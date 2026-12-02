# 0002 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — `plan.md`, `tasks.md` e ADRs 0007 e 0008
  - Requisitos: —
  - Arquivos: `docs/specs/0002-*/`, `docs/adr/0007-*.md`, `docs/adr/0008-*.md`, `docs/adr/README.md`
  - Verificar: `just check`
- [x] **T2** — Crate `nfe-db`: abertura, cofre, auditoria e migração 0001
  - Requisitos: R1, R3, R11, R12
  - Arquivos: `crates/nfe-db/{Cargo.toml,build.rs,src/{lib,abertura,cofre}.rs,migrations/0001_inicial.sql}`; `rust-version` em `Cargo.toml`
  - Teste: `nfe_db::tests::{cria_arquivos_cifrados, senha_errada_mantem_arquivos, senha_curta_ou_previsivel, cofre_sem_banco_recusa}`
  - Verificar: `just test -p nfe-db`
- [x] **T3** — Validação de cadastro em `nfe-core::cadastro`
  - Requisitos: R5
  - Teste: `nfe_core::cadastro::tests::*` (IE-SP, IBGE, CEP, CRT, UF)
  - Verificar: `just test -p nfe-core cadastro`
- [x] **T4** — Empresas no `nfe-db`: migração 0002 e listar, criar, editar, desativar e reativar
  - Requisitos: R5, R11
  - Teste: `nfe-db/tests/empresas.rs` (CA5, CA6, CNPJ duplicado, CNPJ em minúsculas/máscara)
  - Verificar: `just test -p nfe-db empresas`
- [x] **T5** — Certificados no `nfe-db`: migração 0003, validação, importar, ativar, histórico e aviso de vencimento
  - Requisitos: R7, R8, R11, R12
  - Teste: `nfe-db/tests/certificados.rs` (CA7, CA8, CA9, CA10, senha vazia, não PKCS#12, pfx legado)
  - Verificar: `just test -p nfe-db certificados`
- [x] **T6** — Esqueleto do app: Tauri, `Estado`, pasta de dados, log, instância única, tela de senha, devbox/CI
  - Requisitos: R2, R3, R13
  - Arquivos: `crates/app/{Cargo.toml,build.rs,tauri.conf.json,capabilities/,icons/,ui/,src/{lib,main,instancia,pasta_dados,registro}.rs}`, `devbox.json`, `deny.toml`
  - Teste: `emissor_nfe::instancia::tests::segunda_instancia_recusada`, `pasta_dados::tests`
  - Verificar: `just check` (e o CI `xml` no PR)
- [x] **T7** — Serviço e comandos do cofre: criar, abrir, bloquear e situação, com "cofre bloqueado"
  - Requisitos: R3, R4, R11
  - Teste: `app/tests/cofre.rs` (CA4, criar/abrir/senha errada pelo serviço)
  - Verificar: `just test -p emissor-nfe cofre`
- [x] **T8** — Empresas no app: serviço, comandos, `empresas.js`, consulta de CNPJ e CEP
  - Requisitos: R5, R6
  - Teste: `app/tests/empresas.rs`; `cnpj::tests`, `cep::tests` copiados
  - Verificar: `just test -p emissor-nfe empresas`
- [x] **T9** — Certificados no app: diálogo do sistema, importar, ativar, histórico e aviso na lista e no detalhe
  - Requisitos: R7, R8
  - Teste: `app/tests/certificados.rs` (importa pelo id do arquivo escolhido, nunca por caminho vindo da interface)
  - Verificar: `just test -p emissor-nfe certificados`
- [x] **T10** — Raízes ICP-Brasil embutidas
  - Requisitos: R9
  - Antes de começar: o usuário baixa os PEM do ITI em `crates/app/raizes/`
  - Arquivos: `crates/app/raizes/{*.crt,ORIGEM.md}`, `src/raizes.rs`
  - Teste: `emissor_nfe::raizes::tests::sha256_e_carga` (CA12)
  - Verificar: `just test -p emissor-nfe raizes`
- [x] **T11** — Status da SEFAZ: serviço, comando e botão
  - Requisitos: R10, R11
  - Teste: `app/tests/status.rs` (CA11, 656, sem certificado, consulta concorrente recusada)
  - Verificar: `just test -p emissor-nfe status`
- [x] **T12** — Fluxo completo sem vazamento de segredo
  - Requisitos: R11, R12
  - Teste: `app/tests/fluxo.rs::nenhum_segredo_em_auditoria_ou_log` (CA13)
  - Verificar: `just check`
- [x] **T13** — Documentação
  - Requisitos: R14
  - Arquivos: roteiro manual `docs/roteiros/0002-app-homologacao.md`, `docs/architecture.md` (banco, cofre, app, raízes), `CHANGELOG.md` `[Unreleased]`
  - Verificar: `just check`. CA14 o usuário executa e registra no roteiro.

Todos os requisitos de R1 a R14 aparecem em pelo menos uma tarefa.

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T2: o `just` passa a apontar `OPENSSL_SRC_PERL` para o Strawberry Perl no Windows; o perl do Git Bash não compila o OpenSSL do SQLCipher.
- T5: os testes de certificado ficaram em `nfe-db/src/certificados.rs`, e não em `tests/`, porque o CA7 e o CA9 leem e gravam linhas direto no pool. O CA9 usa um segundo certificado inserido por SQL, já que só existe um `.pfx` de teste.
- T6–T8: saíram num commit só, porque a casca do app, o cofre e a tela de emitentes dependem uns dos outros para compilar e abrir. O Argon2 passa a ser otimizado no perfil dev (`[profile.dev.package.argon2]`), para os testes usarem os parâmetros reais do cofre. O `deny.toml` ignora o RUSTSEC-2026-0459 com a justificativa do NFS-e.
- T11 antes da T10: a T10 depende dos arquivos das raízes que o usuário baixa do ITI. Até lá, o comando de status monta o cliente só com o repositório do sistema (`raizes_extras` vazio), como na Fase 0. A orientação dos `cStat` do status foi copiada de `nfe-poc/src/mensagens.rs`, porque o app não depende da CLI.
- T13: o roteiro ficou em `docs/roteiro-app-homologacao-sp.md`, ao lado do roteiro da Fase 0, e não em `docs/roteiros/`. O justfile ganhou a receita `app` para abrir o app. O CA14 continua pendente: o usuário executa o roteiro e preenche o registro.
- T10: o ITI publica as raízes v5, v10 e v11 como `.crt` em PEM; os arquivos ficaram com o nome e a extensão originais, e só `crates/app/raizes/*.crt` foi liberado no `.gitignore`. O `ORIGEM.md` registra a origem (repositório do ITI), a data, o SHA-256 do arquivo e o do certificado. O teste do CA12 também confere que cada arquivo está no `ORIGEM.md`.
- Revisão (/review): o `test-xml` pula as consultas reais à BrasilAPI e ao ViaCEP; o status audita também a resposta ilegível e recusa certificado ativo vencido antes de ir à SEFAZ; o aviso de vencimento usa os mesmos dias inteiros mostrados na tela; o teste do CA13 ignora os horários ao procurar a senha curta; o `.pfx` acima de 1 MiB é recusado sem ser lido.
