# 0011 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Respostas às questões em aberto da spec
- **Cópia da tabela e do gerador.** `dados/municipios.tsv` vem do `nfse-core` do Emissor de NFS-e byte a byte (134 KB, `# fonte: RELATORIO_DTB_BRASIL_2025_MUNICIPIOS.xls`), e `municipios.rs` é adaptado para o `nfe-core`.
  - O gerador (`examples/gerar_municipios.rs`) **não** vem: ele lê o `.xls` com o `calamine`, dependência nova só para regenerar um arquivo que muda uma vez por ano. O cabeçalho do módulo e o `docs/architecture.md` dizem como regenerar (rodar o exemplo no Emissor de NFS-e e copiar o TSV); os testes de contagem (5.571 e 645 de SP) e de fonte travam a cópia.
  - Fica fora da regra de cópias da [ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md), que vale só para `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs`: o módulo é adaptado (a busca recebe a UF e não procura a UF no fim do termo). Sem ADR.
- **Nome gravado vs. formulário.** O formulário manda só o código. `FormularioEmpresa` e `FormularioDestinatario` perdem o campo `municipio`, e o `de_formulario` preenche `Endereco.municipio` com o nome da tabela. O serde ignora campo desconhecido, então a interface antiga continua funcionando entre as tarefas. O que é gravado é o mesmo (o nome oficial), com uma fonte só.

## Abordagem

### 1. Tabela no `nfe-core` (R1, R2)
`crates/nfe-core/src/municipios.rs` e `crates/nfe-core/dados/municipios.tsv`:
- `Municipio { codigo, nome, uf }` (`Serialize`), `fonte()`, `itens()`, `por_codigo()`; a tabela é lida uma vez (`OnceLock`), com os nomes normalizados por `texto::sem_acento_minusculo`.
- `buscar(termo, uf, limite)`: só os municípios da UF. Só dígitos (com `.`, `-` e espaço) → código que começa com eles, em ordem de código. Texto → nome com todas as palavras; nome igual, nome que começa com o termo, palavra que começa com ele e o resto, empate pelo nome. Termo vazio ou só pontuação → nada.
- `municipio_oficial(entrada, uf) -> Result<(CodigoMunicipio, &Municipio), ErroCadastro>`: `CodigoMunicipio::parse` (formato, UF e dígito verificador, como hoje) e depois a tabela; fora dela, `"código do município (IBGE): município não está na tabela do IBGE (DTB 2025)"`.

### 2. Nome oficial ao salvar (R4)
`nfe-db/src/{empresas,destinatarios}.rs`: `de_formulario` usa `municipio_oficial`. A leitura do banco não muda: continua só com `CodigoMunicipio::parse` e o nome gravado (CA6 e invariantes).

### 3. Serviços e comandos (R2, R7, R8)
- `cep.rs`: `url_por_endereco(uf, cidade, logradouro)`, usada por `buscar_por_endereco`, testável sem rede (CA7).
- `servicos/consultas.rs`:
  - `buscar_municipios(termo, uf)`: até 30, com a fonte. Não lê dado do usuário: dispensa a sessão.
  - `buscar_cep_por_endereco(estado, uf, municipio, logradouro)`: exige a sessão; `pedido_busca_cep` recusa antes da rede a UF diferente de SP, o código fora da tabela da UF (`"cidade: …"`) e a rua com menos de 3 letras (`"nome da rua: …"`). Ao ViaCEP vão a sigla, o nome oficial da tabela e a rua.
- Comandos `buscar_municipios` e `buscar_cep_por_endereco`, registrados no `generate_handler!`.

### 4. Interface
- **Campo de município (R3, R5, R6).** Nos diálogos de emitente e de destinatário, "Município" e "Código IBGE do município" viram um campo só (`name="codigoMunicipio"`), ligado por `ligarCampoMunicipio` (`componentes.js`, adaptado do NFS-e sobre o `ligarCombobox` da spec 0010). Abaixo dele, "Nome/UF" ou "Município não encontrado na tabela do IBGE de SP". Na edição, se o nome gravado é diferente do oficial, uma dica diz que ele será trocado ao salvar. As consultas de CNPJ e de CEP põem o código e atualizam a descrição.
- **"Não sei o CEP" (R7, R8).** Botão abaixo do CEP nos dois diálogos e `#dlg-buscar-cep` (adaptado do NFS-e): UF só leitura, cidade com `ligarCampoMunicipio`, rua e o aviso do que sai do computador. "Buscar" com sequência (só a última resposta vale), erro junto do campo, falha de conexão no aviso sem fechar, "CEP geral da cidade" e aviso com 50. Escolher uma rua fecha o diálogo, põe o CEP e dispara a consulta de CEP (evento `consultar`, que consulta mesmo que seja o último CEP consultado).

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Copiar o gerador com o `calamine` | Dependência nova para um arquivo anual; o Emissor de NFS-e já o tem, e a cópia é travada por teste. |
| O formulário continua mandando o nome | Duas fontes para o mesmo dado; o Rust o ignoraria de qualquer jeito. |
| Conferir a tabela também ao ler do banco | Quebraria cadastros antigos e o invariante de CA6. |
| Cidade como texto livre na busca de CEP | A spec pede a cidade da tabela; o nome oficial evita erro de grafia na consulta. |

## Contratos alterados
- **`nfe-core`:** módulo `municipios` (`Municipio`, `fonte`, `itens`, `por_codigo`, `buscar`, `municipio_oficial`).
- **`nfe-db`:** `FormularioEmpresa` e `FormularioDestinatario` sem `municipio`; código fora da tabela é recusado como `ErroBanco::Cadastro` no campo do código.
- **App:** comandos novos `buscar_municipios` e `buscar_cep_por_endereco`; `cep::url_por_endereco`.
- **Sem mudança:** montagem e XML, leitura do banco, migrações, CLI `nfe-poc`, `nfe-cert`, `c14n.rs`, `assinatura.rs`, `escrita.rs`, consultas de CEP e de CNPJ da spec 0010.

## Estratégia de teste
| R / CA | Tipo | Onde |
|---|---|---|
| R1, R2 / CA1, CA2, CA3; desempenho | unitário | `nfe-core` `municipios::testes` |
| R4 / CA5 (regra) | unitário | `nfe-core` `municipios::testes` |
| R4 / CA4, CA5, CA6 | integração e unitário | `nfe-db/tests/{empresas,destinatarios}.rs`, `nfe-db` `destinatarios::testes` |
| CA6 (XML) | unitário | `emissor_nfe::emissao::montagem` |
| R7 / CA7 | unitário | `emissor_nfe::cep::testes` |
| R8 / CA8; R2 (comando) | unitário e integração | `emissor_nfe::servicos::consultas`, `app/tests/cadastros.rs` |
| R3, R5, R6, R7, R8 (interface) / CA9, CA10 | manual | conferência em homologação |

## Riscos e mitigação
- **Enter no campo de município não salva:** o `ligarCombobox` consome o Enter, como na emissão. Aceito.
- **Diálogo sobre diálogo** (busca de CEP sobre o cadastro): o Esc do combobox para a propagação; o Esc do diálogo de busca fecha só ele.
- **Cadastro antigo com código fora da tabela:** carrega e emite como hoje; só a edição exige um código da tabela.

## Rollback
Reverter os commits. Não há migração nem dado novo no banco.

## Decisões que viram ADR
- Nenhuma: nada difícil de reverter.
