# 0001 — Tarefas

Cada tarefa: um commit, `just check` verde ao terminar, um teste que a prova.

Preparação (feita no `/plan`, fora da numeração): branch `master` renomeada para `main`, commit inicial do repositório-modelo, branch `feat/0001-nfe-poc`. Push só com confirmação do usuário.

- [x] **T1** — workspace Cargo, toolchain, justfile, devbox, `.gitignore`, `deny.toml` e esqueleto dos 6 crates
  - Requisitos: R1, R14
  - Arquivos: `Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `deny.toml`, `justfile`, `devbox.json`, `.gitignore`, `.env.example`, `crates/*/Cargo.toml`, `crates/*/src/{lib,main}.rs`
  - Teste: `nfe_core::tests::workspace_compila`
  - Verificar: `just check`

- [x] **T2** — AGPL, pt-BR e merge por rebase; zerar `TODO(bootstrap)`
  - Requisitos: R2, R14
  - Arquivos: `LICENSE`, `CLAUDE.md`, `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, `docs/workflow.md`, `docs/architecture.md`, `.github/workflows/pr-title.yml`, `.github/CODEOWNERS`, `.github/ISSUE_TEMPLATE/config.yml`, `.claude/settings.json`, `docs/adr/0002-*`, `docs/adr/0003-*`
  - Teste: `rg "TODO\(bootstrap\)"` sem ocorrências fora de `.claude/`
  - Verificar: `just check`

- [x] **T3** — CI: `check` no Windows, `xml` (devbox: `just test-xml`, pre-commit, gitleaks) e `licencas`
  - Requisitos: R1
  - Arquivos: `.github/workflows/ci.yml`, `.github/dependabot.yml`, `.claude/rules/ci.md`
  - Teste: CA1 — CI verde no PR
  - Verificar: `just check`

- [x] **T4** — `nfe-core`: `Cnpj` (cópia + alfanumérico), `Uf`, `Serie`, `NumeroNf`, `Justificativa`
  - Requisitos: R4
  - Arquivos: `crates/nfe-core/src/{lib,cnpj,tipos}.rs`
  - Teste: `nfe_core::cnpj::tests::*`, `nfe_core::tipos::tests::recusa_*`
  - Verificar: `just test -p nfe-core`

- [x] **T5** — `nfe-cert` copiado com fixtures e testes; ADR 0004
  - Requisitos: R3, R14
  - Arquivos: `crates/nfe-cert/src/{lib,ber}.rs`, `crates/nfe-cert/tests/fixtures/*`, `docs/adr/0004-*`
  - Teste: testes copiados de `nfse-cert` (CA2)
  - Verificar: `just test -p nfe-cert`

- [x] **T6** — `nfe-xml`: c14n, assinatura e escrita copiados com testes
  - Requisitos: R3
  - Arquivos: `crates/nfe-xml/src/{lib,c14n,assinatura,escrita}.rs`
  - Teste: `nfe_xml::assinatura::tests::*` e `confere_com_xmlsec1` (ignorado) (CA2)
  - Verificar: `just test -p nfe-xml` e `just test-xml`

- [x] **T7** — chave de acesso (DV módulo 11) e `gerar_cnf`
  - Requisitos: R4
  - Arquivos: `crates/nfe-core/src/chave.rs`
  - Teste: `nfe_core::chave::tests::{dv_confere_exemplo_manual, cnf_oito_digitos_diferente_de_nnf}` (CA3, CA4)
  - Verificar: `just test -p nfe-core`

- [x] **T8** — pacote XSD vigente com RTC (baixado com confirmação) e validador `xmllint`
  - Requisitos: R7
  - Arquivos: `xsd/<pacote>/*`, `xsd/<pacote>/README.md`, `crates/nfe-xml/src/xsd.rs`
  - Teste: `nfe_xml::xsd::tests::{xmllint_aceita_xml_valido, xmllint_recusa_obrigatorio_ausente}` (ignorados)
  - Verificar: `just test-xml`

- [x] **T9** — montagem da NF-e mínima (IBS/CBS, homologação, `infRespTec`, CSRT opcional) e assinatura
  - Requisitos: R5, R6
  - Arquivos: `crates/nfe-xml/src/nfe.rs`
  - Teste: `nfe_xml::nfe::tests::{xnome_homologacao, contem_ibscbs, valida_no_xsd_oficial}` (CA5, CA6)
  - Verificar: `just test -p nfe-xml` e `just test-xml`

- [x] **T10** — pedidos `enviNFe`, `consStatServ`, `consSitNFe`, `consReciNFe`, evento 110111 e `inutNFe` assinados
  - Requisitos: R6, R7
  - Arquivos: `crates/nfe-xml/src/{pedidos,evento,inutilizacao}.rs`, `crates/nfe-xml/tests/assinaturas.rs`
  - Teste: `assinaturas::tres_assinaturas_conferem_xmlsec1` e validação XSD de cada pedido (CA7)
  - Verificar: `just test-xml`

- [x] **T11** — leitura dos retornos e montagem de `nfeProc`, `procEventoNFe` e `procInutNFe`
  - Requisitos: R9
  - Arquivos: `crates/nfe-xml/src/{retornos,proc}.rs`, `crates/nfe-xml/tests/fixtures/ret*.xml`
  - Teste: `nfe_xml::retornos::tests::*`, `nfe_xml::proc::tests::preserva_bytes_da_nfe`
  - Verificar: `just test -p nfe-xml`

- [x] **T12** — `nfe-sefaz`: SOAP 1.2, cliente mTLS, trait `Sefaz`, endpoints de homologação SP conferidos no Portal, raízes extras
  - Requisitos: R8
  - Arquivos: `crates/nfe-sefaz/src/{lib,soap,endpoints,cliente}.rs`
  - Teste: `nfe_sefaz::tests::{envelope_soap12, so_homologacao, extrai_corpo, soap_fault}`
  - Verificar: `just test -p nfe-sefaz`

- [x] **T13** — `nfe-poc` base: clap, config + `exemplos/`, senha sem eco, `status` e `consultar`, gravação em `saida/`
  - Requisitos: R10, R11, R14
  - Arquivos: `crates/nfe-poc/src/*`, `crates/nfe-poc/tests/{senha,fluxos}.rs`, `exemplos/nfe-poc.toml`
  - Teste: `senha::nao_aparece_em_saida_nem_log` (CA16), `fluxos::status_107` (CA13)
  - Verificar: `just test -p nfe-poc`

- [x] **T14** — `emitir`: XSD antes do envio, 100, 103 → `NFeRetAutorizacao4`, rejeição, `--forcar`, reconciliação; ADR 0005
  - Requisitos: R7, R8, R9, R11, R12
  - Arquivos: `crates/nfe-poc/src/emitir.rs`, `crates/nfe-poc/tests/{xsd,fluxos,reconciliacao}.rs`, `docs/adr/0005-*`
  - Teste: `xsd::recusa_antes_de_enviar` (CA8), `fluxos::{emitir_100, emitir_103_consulta_recibo, emitir_rejeitada}` (CA9–CA11), `reconciliacao::{timeout, duplicidade_204, duplicidade_539}` (CA12)
  - Verificar: `just test -p nfe-poc`

- [x] **T15** — `cancelar` (135; 573 sem falha da CLI) e `inutilizar` (102)
  - Requisitos: R8, R11
  - Arquivos: `crates/nfe-poc/src/{cancelar,inutilizar}.rs`, `crates/nfe-poc/tests/fluxos.rs`
  - Teste: `fluxos::{cancelar_135, cancelar_573, inutilizar_102}` (CA13)
  - Verificar: `just test -p nfe-poc`

- [x] **T16** — `nfe-pdf`: fontes, CODE-128C e DANFE simples; subcomando `danfe`
  - Requisitos: R13
  - Arquivos: `crates/nfe-pdf/src/{lib,fontes,code128,danfe}.rs`, `crates/nfe-poc/src/danfe.rs`
  - Teste: `nfe_pdf::code128::tests::decodifica_chave`, `nfe_pdf::danfe::tests::gera_pdf` (CA14)
  - Verificar: `just test -p nfe-pdf`

- [x] **T17** — roteiro manual, `architecture.md`, `CHANGELOG.md`; execução pelo usuário; mensagens pt-BR para os `cStat` vistos
  - Requisitos: R15, R16
  - Arquivos: `docs/roteiro-homologacao-sp.md`, `docs/architecture.md`, `CHANGELOG.md`, `crates/nfe-poc/src/mensagens.rs`
  - Teste: `nfe_poc::mensagens::tests::*`; CA15 manual (107, 100, 100, 135, 102 registrados)
  - Verificar: `just check` e roteiro preenchido

Cobertura: R1 T1/T3 · R2 T2 · R3 T5/T6 · R4 T4/T7 · R5 T9 · R6 T9/T10 · R7 T8/T10/T14 · R8 T12/T14/T15 · R9 T11/T14 · R10 T13 · R11 T13–T15 · R12 T14 · R13 T16 · R14 T1/T2/T5/T13 · R15 T17 · R16 T17.

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T4: `Cnpj`/`Cpf` copiados como `documento.rs` (testes em `nfe_core::documento::testes`), não `cnpj.rs`; `Cpf` veio junto para o destinatário.
- T5: `teste-ecnpj.pem` não foi copiado (nenhum teste o usa); `just test-xml` pula `pfx_reais_abrem_ate_o_mac`, que precisa de PFX reais.
- T6: `escrita.rs` trocou `Xml::raiz` (namespace fixo da NFS-e, com `format!`) por `com_declaracao`/`abrir_com`/`embutir`; o escape é o mesmo. `xmlsec1` não existe no Windows local: `confere_com_xmlsec1` roda só no job `xml`.
- T7: `gerar_cnf` usa `getrandom` 0.2 (MIT/Apache-2.0), que já estava na árvore via `rsa`; nenhum crate novo no `Cargo.lock`.
- T8: o pacote vigente (PL_010h) é parcial; `xsd/nfe-v4.00/` junta PL_010h + PL_010d + PL_009 (o mais novo de cada arquivo) e `xsd/evento-cancelamento-v1.00/` vem do pacote do evento 110111 (origem e SHA-256 em `xsd/README.md`). `xsd/` fica fora dos hooks e do ajuste de fim de linha.
- T9: IBS/CBS com os valores do ano-teste 2026 (CST 000, `cClassTrib` 000001, CBS 0,9%, IBS UF 0,1%) em `IbsCbs::ano_teste_2026`, sobrescrevíveis na config; PIS/COFINS como `PISOutr`/`COFINSOutr` CST 49 zerados. Ainda precisam de confirmação da contabilidade (questão aberta da spec).
- T10: os pedidos ficaram num só `pedidos.rs` (não `evento.rs`/`inutilizacao.rs`); o teste é `assinaturas::tres_assinaturas_conferem_xmlsec1` mais `pedidos_validam_no_xsd_oficial`.
- T11: retornos sintéticos ficaram em `nfe_xml::retornos::exemplos` (código, não arquivos em `tests/fixtures`), para a CLI simulada reaproveitar; os três `proc` também passam no XSD (`proc::tests::procs_validam_no_xsd_oficial`).
- T12: o Portal só lista os endereços de Produção; os de homologação usam os mesmos caminhos no host `homologacao.nfe.fazenda.sp.gov.br`, que existe, mas apresenta cadeia ICP-Brasil que o Windows não reconhece (ERR_CERT_AUTHORITY_INVALID em 2026-12-01). Logo as raízes extras em PEM são necessárias no roteiro. Tudo num só `lib.rs`; o trait `Sefaz` tem um método `enviar(servico, pedido)`.
- T13: o modelo de config é `exemplos/nfe-poc.exemplo.toml` (a regra que nega leitura de `nfe-poc.toml` também pegava `exemplos/nfe-poc.toml`). `toml` 1.2 (MIT/Apache-2.0) é dependência nova, prevista no plano. CA16 é coberto por `senha::{senha_vem_do_leitor, senha_errada_nao_aparece_na_mensagem, cli_nao_aceita_senha_por_argumento_nem_por_ambiente}` e `config::tests::recusa_senha_na_configuracao`.
- T14: a checagem de repetição também recusa série/número com `-nfe.xml` sem `procNFe` (envio anterior sem resultado), não só com `procNFe`. Teste extra `fluxos::emissao::emitir_103_em_processamento_nao_insiste`.
- T15: código em `src/eventos.rs` (não `cancelar.rs`/`inutilizar.rs`); sem `--protocolo`, o `cancelar` lê o `nProt` do `procNFe` gravado (`nfe_xml::ler_proc_nfe`).
- T16: DANFE testado por leitura dos campos, decodificação do CODE-128C e geração de `%PDF-`; o layout não foi conferido visualmente pelo agente (sem renderizador de PDF no ambiente). `danfe` não pede senha nem usa rede.
- Revisão (`/review`): retorno ilegível depois do envio agora reconcilia pela chave; 539 consulta a chave do `xMotivo` e não diz mais que o número está livre; denegação grava o `procNFe` e não manda usar `--forcar`; CODE-128 B para chave alfanumérica; valores além do leiaute viram erro (sem estouro); repetir cancelamento/inutilização grava `-N` em vez de sobrescrever; `fmt-file` recebe o caminho por variável de ambiente; CA16 ganhou `senha_e_pedida_uma_vez_sem_eco_e_nao_vai_para_a_saida`.
- T17: roteiro, `architecture.md` e `CHANGELOG.md` prontos; `mensagens.rs` já orienta 108/109, 204/539, 217 e 656. Roteiro executado em 2026-12-01 (107, 100, 100, DANFE conferido, 135, 998); a 696 e a 998 viraram mensagens em `mensagens.rs`. A inutilização em SP devolve 998 (Ajuste SINIEF 40/2026), e o CA15 foi ajustado na spec.
