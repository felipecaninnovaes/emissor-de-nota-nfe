# 0008 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Decisões do usuário (2026-12-10)
- **Recriar `nota` na migração 0010.** A unicidade `UNIQUE (empresa_id, serie, numero)` é uma restrição de tabela, que o SQLite não remove nem altera. O R2/CA2 exige o mesmo número nos dois ambientes, então a tabela é recriada com o ambiente na unicidade. É a primeira recriação de tabela do projeto. → [ADR 0011](../../adr/0011-production-environment-and-numbering.md)

## Respostas às questões em aberto da spec
- **URLs de Produção.** A T2 começa conferindo a tabela de web services do Portal da NF-e. Esperado: `https://nfe.fazenda.sp.gov.br/ws/<serviço>4.asmx`, com os mesmos caminhos da homologação. Se divergir, vale a tabela oficial e o desvio vai para as notas de desvio.
- **Esquema.**
  - `nota` é recriada com `ambiente` e `UNIQUE (empresa_id, ambiente, serie, numero)`.
  - `empresa` não é recriada. `ALTER TABLE empresa DROP COLUMN ambiente` e `ADD COLUMN ambiente … CHECK (ambiente IN ('homologacao','producao'))` trocam o CHECK. O SQLite (≥ 3.35, e o SQLCipher do `libsqlite3-sys` 0.30 é mais novo) aceita `DROP COLUMN` quando o CHECK é da própria coluna. As 4 tabelas filhas de `empresa` não são tocadas.
  - Tabela nova `numeracao(empresa_id → empresa, ambiente, serie, proximo_numero, PRIMARY KEY (empresa_id, ambiente))`, com os CHECKs de hoje. É preenchida a partir de `empresa.serie/proximo_numero` como `homologacao`, e essas colunas saem com `DROP COLUMN`. Linha ausente vale série 1, próximo 1; as gravações usam UPSERT.
- **Ambiente das notas antigas.** Coluna própria, gravada `'homologacao'` na migração. É exato: o CHECK antigo garantia que todo emitente, e portanto toda nota, era de homologação. Não é derivado do XML.
- **CSRT em Produção na SP.** Nenhum código muda: o app já envia `hashCSRT` quando há CSRT cadastrado, e a rejeição chega como `cStat` normal (caso de borda da spec). A exigência é conferida na T13 e registrada no roteiro.

## Abordagem

### 1. `nfe-core`: tipo `Ambiente`
- `pub enum Ambiente { Homologacao, Producao }` em `crates/nfe-core/src/ambiente.rs`, com:
  - `tp_amb() -> &'static str` ("2"/"1");
  - `texto()`/`de()` ("homologacao"/"producao");
  - serde em minúsculas.
- `nfe_db::empresas::Ambiente` (`nfe-db/src/empresas.rs:15-35`) passa a ser `pub use nfe_core::Ambiente`. O caminho e o JSON (`"homologacao"`) não mudam.

### 2. `nfe-sefaz` (R7, CA11)
- `Servico::url_sp(self, ambiente)` substitui `url_homologacao_sp` (`lib.rs:69`), e entra `BASE_PRODUCAO_SP`.
- `ClienteSefaz::novo(certificado, raizes, ambiente)` guarda o ambiente. O `debug_assert!` (`lib.rs:214`) passa a conferir a base do próprio ambiente.
- A trait `Sefaz` não muda.
- A CLI (`nfe-poc/src/main.rs:129`) passa `Ambiente::Homologacao` e não ganha opção nova.
- O teste `so_homologacao` (`lib.rs:271`) vira dois:
  - homologação: as URLs exatas de hoje;
  - Produção: host `nfe.fazenda.sp.gov.br`, mesmos caminhos.

  Os testes só comparam strings; nenhum se conecta.

### 3. `nfe-xml` (R7, CA10; homologação byte a byte)
- O ambiente entra como campo ou parâmetro:
  - `DadosNfe.ambiente`;
  - `PedidoCancelamento.ambiente` e `PedidoCartaCorrecao.ambiente`, levados a `CabecalhoEvento`;
  - `pedido_status(ambiente, uf)`, `pedido_consulta_protocolo(ambiente, chave)` e `pedido_consulta_recibo(ambiente, recibo)`.
- A inutilização (só na CLI) continua fixa em homologação.
- Em Produção, o `xNome` do destinatário recebe `d.destinatario.nome`. A `validar()` (`nfe.rs:359`) passa a validar esse nome, como já faz com o do emitente. Em homologação, nada muda.
- `TP_AMB_HOMOLOGACAO` (`nfe.rs:25`) dá lugar a `Ambiente::tp_amb()`.
- Chamadas atualizadas com `Homologacao`:
  - CLI: `operacoes.rs:119,167`, `emitir.rs:84,182`, `eventos.rs:37` e a montagem de `DadosNfe` a partir da configuração;
  - app: provisoriamente, até a T7.
- Os testes que comparam o XML exato (`pedidos.rs:293,346,369`, `nfe.rs:1008`) não mudam e provam a invariante.
- A chave de acesso não muda: o `tpAmb` não entra nela (`nfe-core/src/chave.rs:101`).

### 4. `nfe-pdf` (R8, CA12)
Não há código novo: o DANFE já lê o `tpAmb` (`leitura.rs:375`), e o texto de homologação do destinatário só aparece porque está no XML. Entram testes com o `PROC` em `tpAmb` 1:
- sem "SEM VALOR FISCAL" e sem o texto de homologação em nenhuma folha;
- cancelado: "CANCELADA" em todas as folhas.

### 5. Banco: migração `0010_ambiente_producao.sql` e `nfe-db` (R1, R2, R4, R5, R11, R12, CA1)
Tudo roda na transação da migração do sqlx, com as chaves estrangeiras ligadas. A ordem importa:
1. `PRAGMA defer_foreign_keys = ON`.
2. `empresa`: `DROP COLUMN ambiente` e `ADD COLUMN ambiente TEXT NOT NULL DEFAULT 'homologacao' CHECK (ambiente IN ('homologacao','producao'))`.
3. `CREATE TABLE numeracao`, `INSERT … SELECT id, 'homologacao', serie, proximo_numero FROM empresa`, e `DROP COLUMN` de `serie` e de `proximo_numero`.
4. `nota`:
   1. `CREATE TABLE nota_copia AS SELECT * FROM nota`;
   2. `DROP TABLE nota`, cujo DELETE implícito soma violações adiadas;
   3. `CREATE TABLE nota (…, ambiente TEXT NOT NULL CHECK (ambiente IN (…)), …, UNIQUE (empresa_id, ambiente, serie, numero))`, já com o nome final, de modo que as referências das filhas (`tentativa`, `cancelamento`, `carta_correcao`) continuam valendo;
   4. `INSERT INTO nota SELECT …, 'homologacao', … FROM nota_copia`, que desconta as violações;
   5. `DROP TABLE nota_copia`;
   6. recriar o índice `nota_por_situacao` como `(empresa_id, ambiente, situacao)`.

   Se sobrar violação, o commit falha e a migração inteira volta atrás.

**Funções novas ou alteradas no `nfe-db`:**
- `Nota.ambiente` e `SELECT_NOTA` com a coluna.
- `notas(empresa_id, ambiente)` filtra por ambiente (R11).
- `numeracao(empresa_id, ambiente)` e `alterar_numeracao(empresa_id, ambiente, nova)`. As regras de hoje (`numeracao.rs:36`) passam a valer por ambiente: o número só sobe, e a série fica fixa quando há nota naquele ambiente.
- `reservar_numero(empresa_id, ambiente, serie, numero, dados)` (`notas.rs:254`) faz o CAS na linha de `numeracao`, confere `empresa.ambiente == ambiente` e grava `nota.ambiente`.
- `envio_sem_resposta(empresa_id) -> Option<String>` (R4): devolve o motivo quando há nota `enviando`/`incerta`, ou cancelamento/CC-e `enviando`/`incerto`, em qualquer ambiente.
- `ativar_producao(empresa_id, Numeracao, c_stat)`, numa transação `BEGIN IMMEDIATE` (`lib.rs:105`) com `auditar_em` (`lib.rs:163`):
  - confere de novo o envio sem resposta, que o emitente está em homologação e as regras de numeração;
  - grava a numeração de Produção por UPSERT e muda o ambiente;
  - audita `producao_ativada` com série, próximo número e `cStat`.
- `voltar_homologacao(empresa_id)`: o mesmo, com a ação `homologacao_retomada`.
- `auditar_recusa_producao(empresa_id, motivo)`: ação `producao_recusada`.
- O detalhe da auditoria de `registrar_desfecho`, `registrar_desfecho_cancelamento` e `registrar_desfecho_carta_correcao` passa a citar o ambiente da nota (R12).

### 6. App: roteamento pelo ambiente (R6, R7, CA2, CA9, CA10)
- A closure `cliente` passa a ser `FnOnce(&CertificadoA1, Ambiente) -> R<S>`. Em `comandos.rs` ela vira `ClienteSefaz::novo(cert, &raizes::todas(), ambiente)`.
- A `SefazSimulada` (`app/tests/comum/mod.rs:24`) grava os ambientes recebidos. O "vai à URL de Produção" dos CA7/CA9 é provado pela escolha do ambiente, e o CA11 prova a URL de cada ambiente.
- Emissão, `status` e `disponibilidade` usam `empresa.ambiente`, lido dentro do `EmAndamento`.
- `notas::consultar`, `cancelamento::*` e `carta_correcao::*` usam `nota.ambiente`, no `tpAmb` e no cliente.
- `preparar` devolve a `Revisao` com `ambiente` e `serie`.
- `confirmar_emissao` recebe `ambiente_esperado`, `serie_esperada` e `numero_esperado`. Se algum mudou, recusa e pede nova revisão (caso de borda "revisada em homologação, confirmada depois de ativar Produção").
- O `tracing` ganha o campo `ambiente` na emissão, na consulta, no cancelamento, na CC-e e no status.

### 7. Barreira de 2027 e relógio injetável (R9, CA13)
- Função pura `emissao::barreira::exigir_regras_vigentes(ambiente, dh_emi) -> Result<(), String>`. Em Produção, recusa `dh_emi >= 2027-01-01T00:00:00-03:00` com a mensagem das regras do IBS/CBS de 2027.
- O `dhEmi` passa a sair do `agora` injetado: `agora.with_timezone(&Local).fixed_offset()`, sem nanossegundos. Em execução real é o mesmo valor de hoje (`agora_local`, `servicos/notas.rs:124`).
- Entram `preparar_em` e `reenviar_em`. A barreira é conferida:
  - no `preparar`;
  - de novo no `confirmar`, com o `dhEmi` que vai na nota;
  - no `reenviar`.

  Quando recusa, nada é gravado nem enviado.
- `motivos_de_bloqueio` (`servicos/notas.rs:36`) também mostra a barreira na disponibilidade.

### 8. Serviço de ambiente: `servicos/ambiente.rs` (R3, R4, R5, R12, CA3–CA8)
- `preparar_ativacao(estado, empresa_id)` devolve a numeração de Produção guardada (ou 1/1, CA8) e o CNPJ formatado. Não grava nada.
- `ativar_producao_em(estado, empresa_id, cnpj_digitado, serie, proximo_numero, agora, cliente)`, em ordem:
  1. `EmAndamento::marcar` (`estado.rs:97`);
  2. CNPJ: só alfanuméricos, sem diferenciar maiúsculas de minúsculas; vazio recusa (CA3);
  3. faixas: série 0–889 e número 1–999.999.999 (CA4);
  4. `envio_sem_resposta` (CA5);
  5. certificado ativo e dentro da validade, com `certificado_valido` (`servicos/cancelamento.rs:114`), e responsável técnico cadastrado (CA6);
  6. `cliente(cert, Producao)` e `pedido_status(Producao, Sp)` em `StatusServico`;
  7. com 107, `banco.ativar_producao`;
  8. com outro `cStat` ou com falha (`tipo_da_falha`, `servicos/status.rs:50`), recusa com `cStat`/`xMotivo` ou com a falha (CA7).

  Toda recusa grava `producao_recusada` com o motivo, nunca com o CNPJ digitado. A recusa por CNPJ registra só "CNPJ de confirmação não confere".
- `voltar_homologacao(estado, empresa_id)`: `EmAndamento`, `envio_sem_resposta` e `banco.voltar_homologacao` (R5, CA5, CA8).

### 9. Comandos e interface (R1, R3, R5, R10, R11, CA14, CA15)
- **Comandos** (`comandos.rs`, registrados em `main.rs`):
  - novos: `preparar_ativacao_producao`, `ativar_producao`, `voltar_homologacao`;
  - alterados: `confirmar_emissao`, com ambiente e série esperados, e `listar_notas`, com o ambiente.
- **Cabeçalho** (`navegacao.js::carregarEmitentes`): o selo mostra "Homologação" ou "Produção", com as classes `.selo.homologacao`/`.selo.producao` que já existem (`estilo.css:402-403`). A `.faixa-teste` fica `hidden` em Produção.
- **Emitente** (`index.html:232`, `empresas.js`, `detalhe.js`):
  - o ambiente aparece no cadastro;
  - "Ativar Produção" abre `<dialog id="dlg-producao">` com os avisos do R3, a série, o número e o CNPJ. "Ativar" fica desabilitado até o CNPJ conferir, e o diálogo mostra o motivo da recusa;
  - "Voltar para Homologação" pede uma confirmação simples;
  - "Status da SEFAZ (…)" mostra o ambiente.
- **Revisão e diálogos** (`index.html:380`, `emitir.js:313`, cancelamento `:440`, CC-e `:459`): o texto vem do ambiente da revisão ou da nota. Em Produção: "vai para a Produção da SEFAZ-SP e tem valor fiscal".
- **Lista** (`notas.js:57-77`, `index.html:115`): `<select id="notas-ambiente">` começa no ambiente do emitente, e a nota de homologação leva o selo "Homologação" na linha e no detalhe.

### 10. Documentação (R13)
- `docs/roteiro-app-producao-sp.md`: ativação, emissão de uma venda real de baixo valor combinada com o contador, exportação e registro do CA17. Executado pela pessoa responsável, nunca pelo agente.
- `docs/architecture.md`: ambiente por emitente, numeração por ambiente e URLs de Produção na tabela de integrações.
- `CLAUDE.md`: "nada de Produção" passa a valer só para a CLI e para o agente.
- `CHANGELOG.md` `[Unreleased]` e `docs/specs/README.md`.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Não recriar `nota` e proibir o mesmo número nos dois ambientes | Mudaria o R2 e o CA2 da spec aprovada. O usuário escolheu recriar. |
| Recriar também `empresa` | Tem 4 tabelas filhas. `DROP/ADD COLUMN` troca o CHECK sem recriar. |
| `serie_producao`/`proximo_numero_producao` em `empresa` | Duplica colunas por ambiente. A tabela `numeracao` segue a ADR 0006 do Emissor de NFS-e e deixa a numeração num lugar só. |
| Migração `-- no-transaction` com `foreign_keys = OFF` (os 12 passos da documentação do SQLite) | Uma falha no meio deixaria o banco do usuário pela metade, e o estado do pool ficaria alterado. Com `defer_foreign_keys` na transação, a migração é atômica e o commit confere as FKs. Fica como plano B se o teste da T5 mostrar que o SQLCipher recusa. |
| Derivar o ambiente da nota do `tpAmb` do XML | Exigiria ler o XML a cada listagem e filtro. A coluna é exata para as notas antigas. |
| Funções `_producao` paralelas no `nfe-xml` | Duplicaria os geradores. Com o parâmetro, a homologação continua byte a byte, e os testes exatos provam isso. |
| Capturar a URL na `SefazSimulada` | A trait só vê o `Servico`. Gravar o `Ambiente` passado à closure, somado ao teste de URL do `nfe-sefaz` (CA11), prova o mesmo sem que nenhum teste use URL de Produção. |

## Contratos alterados
- **Banco:** migração 0010, com a primeira recriação de tabela do projeto (`nota`), `DROP/ADD COLUMN` em `empresa` e a tabela nova `numeracao`. As migrações 0001 a 0009 não mudam.
- **`nfe-core`:** `Ambiente`.
- **`nfe-sefaz`:**
  - `Servico::url_sp(ambiente)` substitui `url_homologacao_sp`;
  - `ClienteSefaz::novo` ganha o ambiente.
- **`nfe-xml`:**
  - campo `ambiente` em `DadosNfe`, `PedidoCancelamento` e `PedidoCartaCorrecao`;
  - parâmetro `ambiente` em `pedido_status`, `pedido_consulta_protocolo` e `pedido_consulta_recibo`;
  - `TP_AMB_HOMOLOGACAO` sai.
- **`nfe-db`:**
  - `Ambiente::Producao`, `Nota.ambiente`;
  - `numeracao`/`alterar_numeracao`/`reservar_numero`/`notas` por ambiente;
  - funções de ativação e de volta.
- **App:**
  - três comandos IPC novos;
  - `confirmar_emissao` e `listar_notas` com parâmetros novos;
  - `Revisao` com `ambiente` e `serie`;
  - a closure do cliente recebe o `Ambiente`.
- **Sem mudança de comportamento:** a CLI (que passa `Homologacao` e não conhece Produção), `nfe-cert`, `c14n.rs`, `assinatura.rs`, `escrita.rs` e `nfe-pdf`.

## Estratégia de teste
| R / CA | Tipo | Onde |
|---|---|---|
| R1 (tipo) | unitário | `nfe-core` `ambiente::tests` |
| R7 / CA11 | unitário | `nfe-sefaz` `tests` |
| R7 / CA10 (XML), invariante de homologação | unitário | `nfe-xml` `nfe::tests`, `pedidos::tests` |
| R7 / CA10 (XSD e `xmlsec1` dos geradores) | `#[ignore]`, `just test-xml` | `nfe-xml/tests/assinaturas.rs` |
| R8 / CA12 | unitário | `nfe-pdf` `danfe::tests` |
| R1, R2, R11 / CA1, CA2 (banco) | integração | `nfe-db/tests/migracao_ambiente.rs` |
| R4, R5, R12 (banco) | integração | `nfe-db/tests/ambiente.rs` |
| R9 / CA13 (regra pura) | unitário | `emissor_nfe::emissao::barreira::tests` |
| R2, R6, R7, R9 / CA2, CA9, CA10, CA13 | integração com `SefazSimulada` | `app/tests/producao.rs` |
| R3, R4, R5, R12 / CA3–CA8 | integração com `SefazSimulada` | `app/tests/ambiente.rs` |
| R12 / CA16 | integração do fluxo completo | `app/tests/fluxo_producao.rs` |
| R7 / CA10 (XSD e `xmlsec1` no app) | `#[ignore]`, `just test-xml` | `app/tests/producao.rs` |
| R10, R11 / CA14, CA15 (interface) | serviço (`Revisao.ambiente`, filtro da lista) + manual | `app/tests/producao.rs`, roteiro |
| CA17 | manual (pessoa responsável) | `docs/roteiro-app-producao-sp.md` |

## Riscos e mitigação
- **Recriação de `nota`.** É o maior risco, e a T5 começa pelo teste de migração com FKs ligadas, sobre um banco na 0009 com notas, tentativas, XMLs, cancelamentos e CC-e. Se o SQLCipher não descontar as violações adiadas como esperado, a implementação para e traz o plano B antes de seguir.
- **`tentativa.chave UNIQUE`.** Notas de homologação e de Produção com a mesma série, número e mês só colidem se o `cNF` aleatório coincidir (≈10⁻⁸). Nesse caso, a reserva falha com erro e nada é enviado.
- **Fuso.** O `dhEmi` segue o fuso da máquina, como hoje. A barreira compara o instante com 01/01/2027 00:00 −03:00.
- **Produção nos testes.** Nenhum teste, script do `just` ou CI fala com a Produção: o serviço é coberto pela `SefazSimulada`, e o CA11 só compara strings.

## Rollback
- **Antes de ativar a Produção:** reverter os commits. O banco migrado para a 0010 não abre com um binário antigo (o sqlx recusa uma versão desconhecida), então reverter exige restaurar a cópia do arquivo do cofre feita antes de atualizar. O roteiro pede essa cópia.
- **Depois de emitir em Produção:** as notas reais ficam no banco e na SEFAZ, e não há como desfazê-las. A saída é "Voltar para Homologação", que preserva a numeração e as notas.

## Decisões que viram ADR
- → [ADR 0011](../../adr/0011-production-environment-and-numbering.md): ambiente por emitente, numeração por emitente e ambiente, nota marcada com o ambiente e roteada por ele, e a recriação de `nota` com `defer_foreign_keys` dentro da transação da migração. Complementa as ADRs 0009 e 0010.
