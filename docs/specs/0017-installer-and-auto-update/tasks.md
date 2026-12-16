# 0017 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

- [x] **T1** — `xmllint` sem janela de console no Windows e o do lado do executável primeiro
  - Requisitos: R3, R4
  - Arquivos: `crates/nfe-xml/src/xsd.rs`, `crates/app/src/xsd.rs`
  - Teste: `xsd::tests::usa_o_xmllint_ao_lado_do_executavel`, `xsd::tests::sem_xmllint_ao_lado_usa_o_do_path`
  - Verificar: `just test -p emissor-nfe xsd`

- [x] **T2** — Reserva da atualização no backend
  - Requisitos: R9
  - Arquivos: `crates/app/src/estado.rs`
  - Teste: `estado::testes::atualizacao_espera_as_operacoes_em_andamento`, `estado::testes::atualizacao_reservada_recusa_operacoes_na_sefaz`
  - Verificar: `just test -p emissor-nfe atualizacao`

- [x] **T3** — Plugin do updater, comandos e interface
  - Requisitos: R7, R8, R10
  - Arquivos: `crates/app/Cargo.toml`, `src/main.rs`, `src/comandos.rs`, `tauri.conf.json`, `ui/`, `deny.toml`
  - Teste: T2 cobre a trava; interface manual
  - Verificar: `just check`, `just deny`

- [x] **T4** — Bundle, xmllint compilado, `just instalador` e workflow
  - Requisitos: R1, R2, R5, R6
  - Arquivos: `crates/app/tauri*.json`, `crates/app/xmllint/compilar.ps1`, `justfile`, `.github/workflows/instalador.yml`, `.gitignore`
  - Teste: manual (CA5)
  - Verificar: `just instalador`

- [x] **T5** — Documentação e changelog
  - Arquivos: `docs/distribuicao.md`, `docs/architecture.md`, `CHANGELOG.md`, `README.md`, índices de specs e ADRs

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T2: a reserva ficou em `Estado::reservar_atualizacao` (e não num `servicos::atualizacao`), porque precisa dos campos privados de `Estado` e do mutex de `em_andamento`.
- T4: o CMake do Strawberry Perl usa o Ninja por padrão; o `compilar.ps1` escolhe o gerador do Visual Studio mais novo pelo `vswhere`. Os pacotes de cada sistema ficaram em `tauri.macos.conf.json` e `tauri.linux.conf.json` (mesclados pelo Tauri), e o workflow não passa `--bundles`.
- Verificação (CA5): `just instalador` gerou `FCN Emissor NF-e_0.1.0_x64_pt-BR.msi` (11 MiB) com `emissor-nfe.exe`, `xmllint.exe` e `libxml2-Copyright.txt` em `INSTALLDIR`; o `xmllint.exe` depende só de `KERNEL32.dll` e `bcrypt.dll`, e os testes de XSD (`--ignored`) passaram com ele no PATH. A instalação do MSI e a primeira atualização real ficam para o teste manual.
- /review (spec-reviewer): o `xmllint.exe` compilado não abria XSD com acento no caminho absoluto (página de código ANSI); o `nfe-xml` passou a rodar o `xmllint` na pasta dos XSD com o esquema relativo (`xsd::tests::esquema_vai_relativo_a_pasta_dos_xsd`, `xmllint_valida_com_acento_no_caminho_dos_xsd`, este `#[ignore]`, verificado com o binário embutido). No macOS e no Linux o plugin não reabre o app: `instalar_atualizacao` chama `app.restart()`, e a abertura espera até 3 s pela trava de instância (`instancia::testes::espera_a_trava_ser_solta`).
