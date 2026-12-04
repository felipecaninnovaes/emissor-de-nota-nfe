# 0003 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Decisões do usuário (2026-12-04)
- **Orquestração copiada para o app**, em `crates/app/src/emissao/` (questão em aberto da spec). A CLI `nfe-poc` não muda. As regras das ADRs 0005 e 0006 ficam duplicadas e são testadas nos dois lados.
- **539 externa:** se a chave do `xMotivo` é de uma tentativa da própria nota, a nota fica autorizada ou denegada com o XML dessa tentativa. Se não é, a nota fica "rejeitada sem reenvio" (`cStat` 539, número consumido) e a próxima emissão usa o número seguinte. Isso segue a ADR 0006 e está registrado no histórico da spec.
- **Destinatário em tabela própria** por emitente, com `UNIQUE(empresa_id, documento)`. A tabela `pessoa` não é reutilizada; isso corrige o que o [plano 0002](../0002-desktop-app-foundation/plan.md) previa.

## Abordagem

**1. `nfe-xml`: preço com até 4 casas**
- `Item.valor_unitario_centavos` vira `valor_unitario_e4`.
- `vUnCom` e `vUnTrib` são escritos com 2 a 4 casas: os zeros depois da 2ª casa são cortados.
- `vProd` é q × v arredondado para centavos (meio para cima).
- A CLI converte centavos × 100.
- Um teste garante que o XML da Fase 0 sai byte a byte igual (invariante da spec), e o XSD é conferido com `xmllint`.
- "Até 10 casas no XML" é o limite do leiaute; a tela limita a 4.

**2. `nfe-core`: validações novas** (`cadastro.rs`)
- `Ncm`: 8 dígitos depois de tirar a máscara.
- Documento do destinatário: CNPJ alfanumérico (`Cnpj::parse`, `documento.rs:72`) ou CPF (`Cpf::parse`, `documento.rs:140`).
- Regra do `indIEDest`:
  - 1: IE-SP obrigatória (`InscricaoEstadual::parse_sp`, `cadastro.rs:58`);
  - 2: sem IE;
  - 9: IE proibida.
- Quantidade e preço decimais, com o limite de casas.

**3. `nfe-db`: migrações novas** (0001 a 0003 intactas)
Segue o padrão de um `impl Banco` por módulo, com `transacao()` em `BEGIN IMMEDIATE` (`lib.rs:98`) e `auditar_em` (`lib.rs:156`) na mesma transação.

- **`0004_responsavel_e_numeracao.sql`**
  - `responsavel_tecnico`, com uma única linha (`id = 1`): `cnpj`, `contato`, `email`, `fone`, `id_csrt`, `csrt`.
  - `empresa` ganha `serie` (0 a 889, padrão 1) e `proximo_numero` (1 a 999.999.999, padrão 1).
- **`0005_destinatarios_produtos.sql`**
  - `destinatario(empresa_id, tipo, documento, nome, ind_ie_dest, ie, email, endereço…, uf CHECK 'SP', ativo, UNIQUE(empresa_id, documento))`.
  - `produto(empresa_id, codigo, descricao, ncm, unidade, preco_e4, ativo, UNIQUE(empresa_id, codigo))`.
  - Não há função de apagar.
- **`0006_notas.sql`**
  - `nota(empresa_id, serie, numero, situacao, reenviavel, destinatario_nome, valor_total_centavos, emitida_em, chave, protocolo, UNIQUE(empresa_id, serie, numero))`. A `situacao` é uma de `enviando`, `autorizada`, `denegada`, `rejeitada` ou `incerta`.
  - `tentativa(nota_id, chave UNIQUE, criada_em, c_stat, x_motivo, falha)`.
  - `nota_xml(tentativa_id, tipo, xml)`. O `tipo` é um de `nfe`, `autorizacao-ret`, `recibo-ret`, `consulta-ret` ou `procNFe`.

Regras gravadas no banco:
- **Reserva.** A função recebe o número esperado e a NF-e assinada. Numa transação, ela:
  1. confere que `proximo_numero` ainda é o esperado;
  2. insere a nota (`enviando`), a tentativa e o XML `nfe`;
  3. incrementa `proximo_numero` e audita.

  Se outra mudança passou na frente, recusa sem gravar nada (compare-and-swap). O `synchronous = FULL` já vem de `abertura.rs:39`.
- **Reenvio (R9).** É uma nova tentativa na mesma nota e com o mesmo número. A nota volta a `enviando`.
- **Série.** Só muda enquanto o emitente não tem nota. O próximo número só sobe.
- **Abertura do cofre** (`servicos/cofre.rs::iniciar`). Uma nota em `enviando` vira `incerta`, porque o app fechou durante o envio.

**4. App: XSD embutido** (`crates/app/src/xsd.rs`)
- Uma tabela `const` com `include_bytes!` dos arquivos de `xsd/nfe-v4.00/`.
- Os arquivos são extraídos para uma pasta temporária por sessão, e a validação chama `Xmllint::new("xmllint", pasta)` (`nfe-xml/src/xsd.rs:70`).
- Um teste confere que a tabela cobre todos os `.xsd` da pasta.
- Sem `xmllint`, `ErroXsd::XmllintAusente` vira a orientação existente, antes de reservar número.

**5. App: emissão**
Fica em `crates/app/src/emissao/{desfecho,montagem}.rs` e `servicos/{responsavel,destinatarios,produtos,notas}.rs`.

O `desfecho.rs` é puro e copia as regras de `nfe-poc/src/emitir.rs`:

| Retorno | Situação da nota |
|---|---|
| 100 ou 150 | autorizada |
| 110, 301, 302 ou 303 | denegada |
| 103 | uma consulta do recibo; sem protocolo, incerta |
| 204 ou 539, retorno ilegível, ou `ErroSefaz::incerto()` | incerta |
| `SemConexao` | rejeitada, reenviável |
| qualquer outro `cStat` | rejeitada |

`chave_no_motivo` é copiada de `emitir.rs:70`. O `procNFe` sai de `montar_nfe_proc` (`proc.rs:35`), sobre os bytes guardados.

Funções do serviço `notas`:
- **`disponibilidade(empresa_id)`** devolve os motivos que bloqueiam a emissão: sem responsável técnico, empresa inativa, sem certificado ativo, certificado vencido ou nota incerta no emitente. Segue a sequência de `status.rs:122-137`.
- **`preparar(empresa_id, FormularioEmissao) -> Revisao`** não grava nada. Monta o `DadosNfe` e chama `gerar_nfe` para pegar os erros, inclusive a regra 696. Mostra a série e o número a partir do "próximo número" atual.
- **`confirmar(empresa_id, form, numero_esperado)`**, em ordem:
  1. marca a emissão em andamento;
  2. gera o cNF (`gerar_cnf`), assina e valida `EnviNFe` no XSD;
  3. reserva o número;
  4. envia pela `Sefaz` injetada (fábrica, como em `status.rs`);
  5. interpreta o retorno, grava o resultado e audita.
- **`reenviar(nota_id, form)`** atende R9.
- **`consultar(nota_id)`** atende R10:
  - Na 539, consulta pela chave do `xMotivo`. Se a chave for de uma tentativa da nota, monta o proc com o XML dela. Se for externa, a nota fica rejeitada sem reenvio.
  - O app nunca reenvia sozinho.
- **`listar` e `detalhe`** atendem R11.

Outros pontos da emissão:
- **Concorrência (R13).** `EmAndamento` sai de `status.rs:64` e vai para `estado.rs`, como trava genérica por emitente para status, emissão e consulta. O `bloquear` já consulta o conjunto (`cofre.rs:105`). Com o cofre bloqueado, `estado.sessao()?` responde "cofre bloqueado".
- **Campos da nota.** `emissao` em -03:00, `id_lote` como na CLI e `verProc` = "emissor-nfe x.y". O destinatário em homologação continua com `XNOME_HOMOLOGACAO`.

**6. App: exportação (R12)**
- O comando abre o `pick_folder` no Rust, no padrão de `escolher_certificado` (`comandos.rs:97`), e passa o `PathBuf` ao serviço.
- `notas::exportar(nota_id, pasta)` confere antes que nenhum dos dois arquivos exista e grava com `create_new`.
- O `<chave>-procNFe.xml` sai idêntico ao guardado.
- O `<chave>-danfe.pdf` vem de `nfe_pdf::gerar_danfe(proc, &Fontes::do_sistema())` (`danfe.rs:341`). Na nota denegada, só sai o XML.
- O app passa a depender de `nfe-pdf`, que já está no workspace.

**7. Interface** (ES modules sem build, no padrão de `ui/js/empresas.js`)
- Telas novas:
  - Responsável técnico;
  - Destinatários e Produtos, por emitente;
  - Emitir: formulário mais um `<dialog>` de revisão, com o botão Confirmar desabilitado no primeiro clique;
  - Notas: lista, detalhe com histórico e as ações Reenviar, Consultar na SEFAZ e Exportar.
- O formulário do emitente ganha série e próximo número.
- O banner "nesta versão nada é emitido" é atualizado.
- A consulta de CNPJ e CEP reutiliza os comandos existentes.

**8. Auditoria (R14)**
- Cadastros: `destinatario_{cadastrado,editado,desativado,reativado}` e `produto_*`.
- Configuração: `numeracao_alterada` e `responsavel_tecnico_alterado`. Nenhum dos dois registra o CSRT.
- Notas: `nfe_enviada` e `nfe_consultada`, com série, número, chave e o `cStat` ou o tipo da falha; `nfe_exportada`.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Crate `nfe-emissao` comum à CLI | O fluxo do app guarda o estado no banco, e o da CLI em arquivos. A CLI tem invariante de comportamento. O usuário escolheu copiar. |
| Reservar o número numa transação aberta durante a assinatura e o `xmllint` | Prende a escrita do banco enquanto o processo externo roda. A trava por emitente e o compare-and-swap na gravação bastam. |
| `include_dir` ou outro crate de recursos para os XSD | Seria dependência nova. Uma lista `const` com teste de cobertura resolve. |
| Reutilizar `pessoa` para o destinatário | O destinatário é por emitente. O usuário escolheu tabela própria. |
| `valor_unitario_e10` | O `u64` estoura no limite do leiaute, e a tela só aceita 4 casas. |

## Contratos alterados
- **Banco:** migrações 0004 a 0006, todas aditivas.
- **`nfe-xml`:** `Item.valor_unitario_e4` substitui `valor_unitario_centavos`. A API interna quebra e a CLI se ajusta; o XML da Fase 0 não muda.
- **`nfe-core`:** tipos novos.
- **App:** comandos IPC novos, e `EmAndamento` passa a ser compartilhado.
- **Sem mudança:** `nfe-cert`, `c14n.rs`, `assinatura.rs`, `escrita.rs`, `nfe-sefaz` e o comportamento da CLI.

## Estratégia de teste
| R / CA | Tipo | Onde |
|---|---|---|
| R4, R7 (preço com 4 casas, XML da Fase 0 igual) | unitário + `xmllint` | `nfe-xml/tests` |
| R3, R4 / CA4, CA5, CA7 | unitário + integração | `nfe-core::cadastro::tests`, `nfe-db/tests/{destinatarios,produtos}.rs` |
| R1, R2 / CA1, CA2, CA3 | integração | `nfe-db/tests/numeracao.rs`, `app/tests/emissao.rs` |
| R3, R4 / CA6 | integração | `app/tests/emissao.rs::inativos_fora_da_escolha` |
| R5, R6 / CA8, CA9 | integração | `app/tests/emissao.rs` |
| R7 / CA10 (`#[ignore]`, `xmllint`), CA11 | integração com `SefazSimulada` | `app/tests/emissao.rs` |
| R8 / CA12, CA13, CA14 | integração | `app/tests/emissao.rs` |
| R8, R9, R10 / CA15, CA16 (falha, 204, 539 própria e externa), CA17 | integração | `app/tests/reconciliacao.rs` |
| R8 (desfecho puro) | unitário | `emissor_nfe::emissao::desfecho::tests` |
| app fechado durante o envio | integração | `nfe-db` e `app/tests/reconciliacao.rs::enviando_vira_incerta_na_abertura` |
| R12 / CA18 | integração (pasta temporária) | `app/tests/exportar.rs` |
| R13 / CA19 | integração com trava `oneshot` | `app/tests/emissao.rs` (padrão de `status.rs:148,215`) |
| R14 / CA21 | integração do fluxo completo | `app/tests/fluxo.rs` (procura XML, senhas, pfx e CSRT na auditoria e no log) |
| XSD embutido | unitário | `emissor_nfe::xsd::tests` |
| R15 / CA20 | manual (usuário) | `docs/roteiro-app-homologacao-sp.md` |

A `SefazSimulada` do app (`tests/status.rs:15`) vai para `tests/comum/mod.rs`. As respostas vêm de `nfe_xml::retornos::exemplos`.

## Riscos e mitigação
- **O trait `Sefaz` não é `Send`.** O comando usa o `em_thread_bloqueante`/`block_on` que já existe.
- **As fontes do DANFE vêm do sistema.** No CI Linux, o teste do PDF é pulado quando faltam as fontes Liberation, como já acontece no `nfe-pdf`.
- **Arredondamento do `vProd`** pode causar a rejeição 629. Há testes com 4 casas.
- **Rejeitada abandonada** (questão em aberto da spec): fica para a fatia de inutilização.

## Rollback
Não há Produção. Basta reverter os commits. As migrações são novas e o banco de teste pode ser recriado.

## Decisões que viram ADR
- → [ADR 0009](../../adr/0009-notes-in-db-and-app-idempotency.md): notas no banco e idempotência no app. Cobre:
  - os estados da nota;
  - a reserva com compare-and-swap antes do envio;
  - `SemConexao` como rejeitada e reenviável;
  - a 539 resolvida pelas tentativas da própria nota;
  - a nota `enviando` órfã, que vira incerta.

  Ela complementa as ADRs 0005 e 0006 para o app, sem substituí-las.
