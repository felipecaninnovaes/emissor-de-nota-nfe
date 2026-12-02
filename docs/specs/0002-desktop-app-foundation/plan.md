# 0002 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Contexto
A spec 0002 (aprovada) pede a base da Fase 1:
- o app Tauri 2 atrás de uma senha mestra;
- o banco SQLCipher;
- empresas emitentes e certificados A1 cifrados;
- o status da SEFAZ-SP em homologação, de dentro do app.

Quase tudo já existe no Emissor de NFS-e (`D:\PROJECTS\emissor-de-nota`) e deve ser copiado sem mudar comportamento (ADR 0004). O que falta é decidir o que copiar, o que adaptar ao vocabulário da NF-e e como testar os comandos sem a janela.

## Decisões do usuário (2026-12-01)
- **Esquema:** `pessoa` + `empresa`, como no NFS-e, com colunas da NF-e. O destinatário vai reutilizar `pessoa` numa spec futura.
- **Instância única:** trava de arquivo com `std::fs::File::try_lock` sobre `emissor-nfe.trava`, na pasta de dados. Não entra dependência nova, mas o `rust-version` do workspace sobe de 1.88 para 1.89.
- **Raízes ICP-Brasil:** na Fase 0, o repositório do Windows bastou. O app embute as raízes vigentes do ITI (v5, v10 e v11, se publicada). O usuário baixa os arquivos do site do ITI, e o registro guarda a URL e o SHA-256 de cada um.

## Questões em aberto da spec, resolvidas
- **Identidade do app:** identifier `br.emissor-nfe.app`, productName "Emissor NF-e". Os arquivos são `emissor-nfe.db` e `emissor-nfe.cofre` (via `caminho_cabecalho` = `with_extension("cofre")`, `nfse-db/src/cofre.rs:266`), além de `logs/emissor-nfe.*.log`. No macOS, a pasta é `br.emissor-nfe`, como na ADR 0014 do NFS-e. Os dois apps convivem na mesma máquina.
- **Tabela `pessoa`:** fica como decidido acima.
- **Raízes:** ficam como decidido acima.

## Abordagem
**1. `crates/nfe-db` (novo)**
Copia de `nfse-db`:
- `lib.rs`: `Banco`, `ErroBanco`, `transacao()` com `BEGIN IMMEDIATE` (L117), `configuracao`, `auditar`/`auditar_em` (L173/L198), `agora()`;
- `abertura.rs`: `opcoes_do_arquivo` com WAL, `synchronous=Full`, `pragma key` em hex e log de SQL desligado; `criar_protegido`/`abrir_protegido` com `spawn_blocking`; NOTADB vira "senha mestra incorreta"; recusa abrir com `.cofre` presente e sem `.db`;
- `cofre.rs` inteiro: Argon2id 64 MiB/3/1, `SENHA_MIN=10`, `senha_previsivel`, `cifrar`/`decifrar` com AAD;
- `build.rs`;
- a feature `teste` (`criar_protegido_rapido`).

Duas diferenças, registradas na ADR:
- sai `cifrar_banco_em_claro` (`abertura.rs:115-148`), porque não há banco legado da NF-e;
- as migrações começam limpas: `0001_inicial` (`configuracao`, `auditoria`), `0002_empresas` (`pessoa`, `empresa`), `0003_certificados`.

`empresas.rs` e `certificados.rs` vêm de `nfse-db/src/empresas.rs`:
- `contexto_certificado` em `"certificado:{empresa}:{thumbprint}:{pfx|senha}"`;
- `importar_certificado` (L404-465);
- `certificado_ativo` (L468);
- índice parcial `certificado_um_ativo`.

As colunas mudam para a NF-e:
- `pessoa`: `tipo`, `documento UNIQUE`, `nome`, `nome_fantasia`, `logradouro`, `numero`, `complemento`, `bairro`, `codigo_municipio` (IBGE), `municipio`, `uf`, `cep`, `telefone`, `email`, `fonte`, `atualizado_em`;
- `empresa`: `pessoa_id UNIQUE`, `ie`, `crt CHECK 1..4`, `ambiente CHECK = 'homologacao'`, `ativa`, `criado_em`.

Não existe função de apagar.

**2. Validação de cadastro em `nfe-core` (novo módulo `cadastro.rs`)**
- `Cnpj` reutiliza `documento.rs:72`, já alfanumérico e com normalização para maiúsculas.
- Código novo:
  - `InscricaoEstadualSp`: 12 dígitos, dois DV no algoritmo da SEFAZ-SP;
  - `CodigoMunicipio`: 7 dígitos, com DV do IBGE e cUF 35;
  - `Cep`: 8 dígitos;
  - `Crt`: 1 a 4;
  - `Uf::Sp` como única UF aceita.
- Cada erro diz o campo, para a mensagem de CA5.

**3. Validação do certificado sem fixtures novas**
A função pura é `validar_certificado(info: &InfoCertificado, cnpj: &Cnpj, agora) -> Result<(), ErroBanco>` em `nfe-db`. Ela confere, nesta ordem:
- raiz do CNPJ (`InfoCertificado::pertence_a`);
- `client_auth`;
- vencimento (`vencido_em(agora)`).

CA8 usa o `.pfx` de teste existente (`teste-ecnpj-aes.pfx`, senha 1234):
- outro CNPJ: a empresa é cadastrada com outro CNPJ;
- vencido: `agora` simulado depois de `valido_ate`;
- sem EKU: um `InfoCertificado` com `client_auth=false`, montado a partir do real;
- senha errada e arquivo não PKCS#12: casos diretos.

O aviso de vencimento (≤ 30 dias) é calculado na listagem, com `agora` injetado (`dias_para_vencer`).

**4. `crates/app` (pacote `emissor-nfe`), com lib + bin para testar sem janela**
- `src/lib.rs` expõe `Estado`, que não depende de tipos do Tauri:
  - `dados: PathBuf`;
  - `banco: RwLock<Option<(Banco, Cofre)>>`;
  - `status_em_andamento: Mutex<HashSet<i64>>`.
- Também expõe `servicos::{cofre, empresas, certificados, status, consultas}` como funções `async` comuns.
- `exigir_cofre()` devolve "cofre bloqueado" (texto exigido por CA4, diferente do NFS-e).
- `src/main.rs` + `src/comandos/*.rs` só trazem `#[tauri::command]` finos que chamam os serviços.
- `crates/app/tests/*.rs` testa os serviços com pasta temporária e cofre rápido.
- Itens copiados do app do NFS-e:
  - `tauri.conf.json`, com a mesma CSP e sem `updater`/`bundle` de distribuição;
  - `capabilities/default.json` (`core:default`);
  - `dialogo.rs`, porque o caminho do `.pfx` vem do `pick_file` no Rust e a interface só recebe um id;
  - `pasta_dados.rs`, `registro.rs` (log com retenção de 14 dias), `cnpj.rs`, `cep.rs`;
  - `em_thread_bloqueante` (`comandos/cofre.rs:49`).
- Plugins: `dialog` e `window-state`. Ficam de fora `updater` e o plugin de instância única.
- `instancia.rs` (novo): adquire a trava antes de `manage(Estado)`. Se ela já estiver presa, aparece um diálogo nativo "o Emissor NF-e já está aberto" e o app sai.
- Interface copiada de `ui/`, sem bundler e com IBM Plex:
  - `index.html`, `estilo.css`, `fonts/`;
  - `js/{util,componentes,formularios,tabela,navegacao,trava}.js`;
  - `empresas.js` adaptado para Emitente, com IE, CRT e IBGE, a área de certificados e o botão "Status da SEFAZ".
  - O resto (emitir, notas, lote…) fica de fora.

**5. Status da SEFAZ**
`servicos::status::consultar(estado, empresa_id, fabrica: impl Fn(&CertificadoA1) -> Result<S: Sefaz>)`:
- devolve "sem certificado ativo" quando não há um;
- marca a empresa em `status_em_andamento` e recusa uma segunda consulta concorrente;
- usa `pedido_status(Uf::Sp)` (`nfe-xml/src/pedidos.rs:40`), `Servico::StatusServico` e `ler_status` (`retornos.rs:165`);
- devolve `{c_stat, x_motivo, t_med, orientacao}`, com a orientação do 656 copiada de `nfe-poc/src/mensagens.rs:24`;
- audita `status_consultado` com `cStat` e `tMed` apenas.

A tabela de autorizador por UF fica em `servicos/status.rs` (`fn autorizador(uf) -> Option<…>` só com SP), o que deixa a API do `nfe-sefaz` intacta. Em produção, a fábrica é `ClienteSefaz::novo(&cert, &raizes::todas())`. Nos testes, é o padrão `SefazSimulada` de `nfe-poc/tests/comum/mod.rs:27`.

**6. Raízes ICP-Brasil**
- `crates/app/raizes/*.crt` (PEM) e `crates/app/raizes/ORIGEM.md`, com URL do ITI, data e SHA-256.
- `src/raizes.rs`: `include_bytes!` mais uma tabela `const` (nome, SHA-256).
- O teste de CA12 recalcula cada SHA-256 com `sha2` e carrega cada raiz com `reqwest::Certificate::from_pem`.

**7. CI e ambiente**
- `devbox.json` ganha os pacotes Linux do NFS-e (glib, gtk3, webkitgtk_4_1, libsoup_3, librsvg, libayatana-appindicator, patchelf).
- O job `xml` (`devbox run -- just test-xml`) passa a compilar o app no Linux.
- O job Windows `check` já roda `just check` no workspace inteiro.
- `deny.toml` ganha os advisories que o NFS-e ignora e que se apliquem (RUSTSEC-2026-0459, do WAL do SQLite). Os do `zip` não entram, porque não há `updater`.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Lógica dentro dos `#[tauri::command]`, como no NFS-e | R13 exige testar os comandos sem janela. Serviços puros com wrappers finos resolvem isso. |
| Status no `nfe-sefaz` com tabela por UF | Mudaria o crate da Fase 0. A tabela no app atende "só SP" sem tocar na API. |
| Gerar `.pfx` vencido e sem EKU como fixtures | Arquivos novos com chave privada e geração frágil. `agora` injetado e `InfoCertificado` montado cobrem os casos. |
| Manter a conversão de banco legado do NFS-e | Não existe banco em claro da NF-e. Seria código morto. |
| `tauri-plugin-single-instance` | Seria dependência nova. A stdlib resolve com a trava de arquivo (decisão do usuário). |

## Contratos alterados
- **Novos:**
  - formato do banco `emissor-nfe.db` (migrações 0001–0003);
  - cabeçalho `emissor-nfe.cofre`, no mesmo formato do NFS-e;
  - comandos IPC do app.
- **Aditivos:** `nfe-core::cadastro`.
- **Sem mudança:** `nfe-cert`, `nfe-xml`, `nfe-sefaz` e a CLI `nfe-poc`.
- **Toolchain:** `rust-version` vai para 1.89.

## Estratégia de teste
| R / CA | Tipo | Onde |
|---|---|---|
| R1 / CA1, CA2, CA3 | integração (pasta temporária, cofre rápido) | `nfe-db/src/lib.rs` + `cofre.rs`, testes copiados do NFS-e mais SHA-256 dos arquivos intactos |
| R5 / CA5 | unitário + integração | `nfe-core::cadastro::tests`, `nfe-db/tests/empresas.rs` |
| R5 / CA6 | integração | `nfe-db/tests/empresas.rs::desativar_e_reativar` |
| R7 / CA7, CA8, CA9 | integração | `nfe-db/tests/certificados.rs` (busca dos bytes do pfx e da senha no arquivo `.db`) |
| R8 / CA10 | integração (data simulada, 30 × 31 dias) | `nfe-db/tests/certificados.rs::aviso_de_vencimento` |
| R4 / CA4 | integração sem janela | `app/tests/cofre.rs::bloquear_exige_senha` |
| R6 | unitário (`interpretar`) + `#[ignore]` de rede | `app/src/cnpj.rs`, `app/src/cep.rs`, copiados |
| R9 / CA12 | unitário | `app/src/raizes.rs::tests` |
| R10 / CA11 | integração com `SefazSimulada` | `app/tests/status.rs` (107, 656, sem certificado, concorrência) |
| R11, R12 / CA13 | integração do fluxo completo | `app/tests/fluxo.rs`: varre `auditoria` e o log em pasta temporária procurando as senhas e os bytes do pfx |
| instância única | unitário | `app/src/instancia.rs::tests` (segunda trava falha) |
| R13 | CI | `just check` (Windows) e `just test-xml` (Linux, compila o app) |
| R14 / CA14 | manual (usuário) | `docs/roteiros/0002-app-homologacao.md` |

## Riscos e mitigação
- **OpenSSL vendorizado do SQLCipher precisa de perl.** No Windows, o runner já tem; localmente, o mesmo acontece no NFS-e. No Linux, o devbox já traz perl.
- **Compilar Tauri no Linux deixa o CI mais lento.** O rust-cache resolve. Os pacotes são os mesmos do NFS-e.
- **A raiz do certificado do servidor SP pode não estar entre as do ITI.** O repositório do sistema continua valendo. CA14 confirma no Windows.
- **O IE-SP tem um formato antigo, de produtor rural ("P…").** Fica fora, porque o emitente aqui é pessoa jurídica. A mensagem do campo explica.

## Rollback
Não há Produção. Basta reverter os commits da branch. A CLI `nfe-poc` não depende do app.

## Decisões que viram ADR
- → ADR 0007: cópia do banco, do cofre e do app do NFS-e. Registra o que mudou (sem conversão legada, migrações limpas, "cofre bloqueado", serviços separados dos comandos, trava de instância única com `rust-version` 1.89).
- → ADR 0008: ACs raiz ICP-Brasil embutidas só para validar o servidor da SEFAZ, com origem e SHA-256 registrados.
