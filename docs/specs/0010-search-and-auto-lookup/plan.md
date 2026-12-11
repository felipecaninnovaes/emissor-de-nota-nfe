# 0010 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Respostas às questões em aberto da spec
- **Normalização sem acento.** `nfe-core/src/texto.rs` ganha `sem_acento_minusculo`, adaptada de `nfse-core/src/texto.rs:4` do NFS-e (`to_lowercase` e um mapa manual, sem dependência). Acrescenta o descarte dos acentos combinantes (U+0300 a U+036F), para nomes colados em NFD. Fica fora da regra de cópias da [ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md), que vale só para `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs`.
- **Paginação em memória**, como no NFS-e (`nfse-db/src/tomadores.rs:393`): o banco traz os cadastros do emitente, o filtro roda em Rust e a página é fatiada.
  - O `LIKE … COLLATE NOCASE` do SQLite não ignora acento.
  - Com 5.000 linhas, o filtro custa poucos milissegundos; um teste no `nfe-db` com 5.000 destinatários confere o limite de 200 ms.
- **Campos dos erros do Rust (R15).** O erro continua `String`, no formato `"campo: motivo"` do Display de `ErroCadastro`.
  - Cada diálogo tem um mapa explícito do nome do Rust para o `name` do campo no formulário (`"CPF/CNPJ"` → `documento`, `"código do município (IBGE)"` → `municipio`, `"preço unitário"` → `preco`, `"indIEDest"` → `indIeDest`…). Prefixo fora do mapa vai para o aviso geral, o que evita falso positivo.
  - Os erros que hoje não têm campo passam a ter, como `ErroCadastro`: documento repetido (`"CPF/CNPJ"`), código de produto repetido (`"código"`), senha do certificado vazia ou errada (`"senha"`).
  - Continuam no aviso geral: CNPJ do certificado diferente, validade, emitente já cadastrado.

## Abordagem

### 1. Busca e paginação no `nfe-db` (R1, R2, R8)
- `nfe-db/src/busca.rs`:
  - `Termo::novo(&str)` guarda o termo normalizado (para nome e descrição) e o termo só com letras e números ASCII em maiúsculas (para documento).
  - `casa_destinatario` (R1): nome com `contains`; documento com `starts_with`; termo sem letras nem números não casa por documento.
  - `casa_produto` (R2): código com `starts_with` sem diferenciar maiúsculas; descrição com `contains`.
  - `Pagina<T> { itens, total }` (camelCase) e `paginar`, com a página contada de 0.
  - Ordem: destinatário por `(sem_acento_minusculo(nome), id)`, para "Ávila" não ir para o fim; produto por `(código em minúsculas, id)`.
- `Banco`: `buscar_destinatarios(empresa, termo, limite)` e `buscar_produtos` (só ativos); `listar_destinatarios(empresa, termo, incluir_desativados, pagina, por_pagina)` e `listar_produtos`; `produtos_por_id(empresa, ids)`, que inclui desativados e nunca traz de outro emitente. `destinatarios()` e `produtos()` continuam, como base.

### 2. Erros com campo (R15)
Documento repetido, código repetido e senha do certificado passam de `ErroBanco::Regra` a `ErroBanco::Cadastro` pelo `erro()` do `nfe-db`.

### 3. CRT sugerido (R11)
`DadosCnpj.crt_sugerido: Option<u8>`, calculado em `cnpj::interpretar`: MEI → 4; Simples → 1; não optante → 3; sem informação → `None`.

### 4. Serviços e comandos (R3, R5, R7, R8, R17)
- Novos: `buscar_destinatarios(empresaId, termo)`, `buscar_produtos(empresaId, termo)` (até 20), `destinatario_por_id(empresaId, id) -> Option<Destinatario>` e `produtos_por_id(empresaId, ids)`.
- Alterados: `listar_destinatarios` e `listar_produtos` recebem `termo`, `incluirDesativados`, `pagina` e `porPagina` e devolvem `Pagina`. Só a interface os chama.
- `DetalheNota.pode_emitir_outra`: nota autorizada cujo destinatário do formulário está ativo no mesmo emitente. A regra fica no Rust.

### 5. Interface
Módulos novos em `ui/js/`, adaptados do NFS-e (`componentes.js`, `consultas.js`, `formularios.js` e `tomadores.js` de `E:\emissor-de-nota\crates\app\ui\js\`):
- `formularios.js`: máscaras ao sair do campo por `data-formato`, só a máscara, sem validação (R16); `ErroCampo`, `marcarErro`, `limparErro` e `erroNoCampo(e, mapa)` (R15); `confirmar()` com `#dlg-confirmar` (R14); `abrirDialogo`, com retrato do formulário e "Descartar as alterações feitas?" no Cancelar e no Esc, e a senha no retrato só como "preenchida ou não" (R14); Enter global: num campo salva, num campo `[data-consulta]` consulta, em `textarea` só Ctrl+Enter salva. O "Cancelar" vira `type="button"`, para o envio implícito nunca acioná-lo (R13).
- `consultas.js`: `ligarConsultaCnpj` e `ligarConsultaCep` (R9, R10, R11, R12): consulta no `change` com 14 caracteres e nome vazio; Enter sempre consulta; CPF nunca; "Consultando…" com o botão travado; número de sequência que descarta resposta antiga e é incrementado ao abrir e fechar o diálogo; preenche sem apagar o digitado; falha da automática só avisa; faixa de situação; CRT só no emitente novo; CEP com foco no Número ou, se geral, no Logradouro.
- `componentes.js`: `ligarCombobox` (ARIA 1.2, espera de 200 ms, sequência contra respostas fora de ordem, `anunciar`), `mostrarEscolhido` com "Trocar" e uma opção final opcional ("Cadastrar novo produto…").
- Telas Destinatários e Produtos: busca e páginas de 25, como em `tomadores.js:10-65` do NFS-e (R8).
- `emitir.js`: destinatário e produto por combobox; "Cadastrar novo destinatário" e "Cadastrar novo produto…"; "Revisar" sem destinatário com o erro junto do campo; reenvio por `destinatario_por_id` e `produtos_por_id`; `emitirPara(destinatarioId)` para o detalhe da nota (R3 a R7, R17). `lerFormulario` não muda.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Filtro no SQL com `LIKE` | Não ignora acento, e a ordem por nome com acento sai errada. |
| Paginação no SQL com `LIMIT/OFFSET` | O filtro roda em Rust; paginar em memória com 5.000 linhas cabe no limite de 200 ms. |
| Erro estruturado (JSON) nos comandos de salvar | Muda o contrato de todos os comandos; o Display `"campo: motivo"` já existe e o mapa por diálogo resolve. |
| `unicode-normalization` | Dependência nova para um mapa de poucas letras. |
| Copiar a validação dos formatos do NFS-e para o JS | A spec deixa a validação só no Rust. |
| Um comando por produto no reenvio | Até 990 chamadas; `produtos_por_id` faz numa só. |

## Contratos alterados
- **`nfe-core`:** `texto::sem_acento_minusculo`.
- **`nfe-db`:** módulo `busca` (`Termo`, `Pagina`), `Banco::{buscar,listar}_{destinatarios,produtos}`, `Banco::produtos_por_id`; documento e código repetidos e senha do certificado viram `ErroBanco::Cadastro`, com texto `"campo: motivo"`.
- **App:** comandos novos `buscar_destinatarios`, `buscar_produtos`, `destinatario_por_id`, `produtos_por_id`; `listar_destinatarios` e `listar_produtos` com termo e página; `consultar_cnpj` devolve também `crt_sugerido`; `detalhe_nota` devolve também `podeEmitirOutra`.
- **Sem mudança:** `FormularioEmissao`, XMLs, eventos, pasta das notas, migrações, CLI, `nfe-cert`, `c14n.rs`, `assinatura.rs`, `escrita.rs`.

## Estratégia de teste
| R / CA | Tipo | Onde |
|---|---|---|
| R1, R2 (normalização) | unitário | `nfe-core` `texto::tests` |
| R1, R2, R8 / CA1 a CA6 | integração | `nfe-db/tests/busca.rs` |
| Desempenho (5.000) | integração | `nfe-db/tests/busca.rs` |
| R15 (erros com campo) | integração | `nfe-db/tests/{destinatarios,produtos,certificados}.rs` |
| R11 / CA7 | unitário | `emissor_nfe::cnpj::testes` |
| R3, R5, R7, R8, R17 / CA4, CA5 | integração | `app/tests/cadastros.rs` |
| R3 a R17 (interface) / CA8 a CA15 | manual | conferência em homologação |

## Riscos e mitigação
- **990 comboboxes num reenvio grande:** a ligação de cada linha é leve; se pesar, a lista é criada no primeiro foco.
- **Lista de resultados cortada dentro da tabela de itens:** ajustar o `overflow` da `.linhas-itens`.
- **Mapa de campos desatualizado** quando o Rust criar um campo novo: o erro cai no aviso geral, como hoje.
- **Ordem dos produtos na tela** passa de descrição para código (R2, R8): vai no CHANGELOG.

## Rollback
Reverter os commits. Não há migração nem dado novo no banco.

## Decisões que viram ADR
- Nenhuma: nada difícil de reverter.
