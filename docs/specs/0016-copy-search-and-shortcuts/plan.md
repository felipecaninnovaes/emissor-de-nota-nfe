# 0016 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Abordagem
A cópia só preenche a tela: o formulário guardado já vem no detalhe da nota, e a emissão continua a de hoje. A busca e os meses ficam no `nfe-db`, filtrados em memória como a busca dos cadastros (spec 0010), porque o `LIKE` do SQLite não ignora acento e o mês depende do fuso de Brasília.

**1. Busca e meses (`crates/nfe-db/src/busca.rs` e `notas.rs`)**
- `TermoNota::novo(&str)`: o texto sem acento e em minúsculas (`sem_acento_minusculo`); o número, quando o termo sem as pontas é só dígitos, de 1 a 9 (zeros à esquerda somem); a chave, quando o termo sem espaços, pontos e traços tem 44 dígitos. `casa(&Nota, &HashSet<i64>)`: vazio casa tudo; senão nome contém, número igual ou nota entre as que têm a chave numa tentativa (R7).
- `Mes { ano, mes }`: `parse("AAAA-MM")`, `de_emitida_em` (RFC 3339 levado a −03:00, Brasília sem horário de verão), `rotulo()` ("dezembro de 2026"); serializa como `{ valor, rotulo }` (R8).
- `Banco::buscar_notas(empresa, ambiente, termo, mes)`: as notas de `notas()` filtradas; só com chave no termo consulta `tentativa` junto de `nota` (chave atual e anteriores, CA6). `Banco::meses_das_notas(empresa, ambiente)`: `emitida_em` do emitente no ambiente, meses únicos do mais recente ao mais antigo. `notas()` não muda (o arquivamento usa).

**2. Serviço e comandos (`crates/app`)**
- `servicos::notas::listar` ganha `termo` e `mes` opcionais (mês inválido é recusado); `servicos::notas::meses` novo.
- `DetalheNota.pode_copiar`: formulário legível e situação autorizada, cancelada, denegada ou rejeitada sem reenvio (R1).
- `comandos::listar_notas` com `termo` e `mes` opcionais (compatível) e o comando novo `meses_notas`.

**3. Tela Notas (`index.html`, `notas.js`)**: campo de busca com espera de 200 ms e só a última resposta (como `listaComBusca`), filtro "Mês" com os meses do Rust, situação filtrada como hoje sobre o resultado, contagem com `aria-live`. Trocar ambiente ou emitente recarrega os meses, volta para "Todos" e mantém o termo (R9).

**4. Copiar nota (`notas.js`, `emitir.js`)**: botão "Copiar" pela regra do Rust. Com a tela Emitir preenchida (destinatário, linha com produto ou reenvio), `confirmar` pergunta antes (R4). A carga do formulário sai de `corrigirEReenviar` para `preencherComNota`, usada pelo reenvio e pela cópia; a cópia limpa a tela antes (deixa de ser reenvio) e guarda o ambiente da nota para o aviso de R5, zerado por `limpar()` e pela troca de emitente.

**5. Copiar chave e protocolo (`notas.js`)**: botões ao lado dos valores; `navigator.clipboard.writeText` com o valor só com dígitos e o aviso curto; falha vira o aviso de erro de R10. Sem plugin.

**6. Copiar produto (`cadastros.js`)**: "Copiar" nos ativos; `abrirProduto(p, { copia: true })` preenche como a edição, sem o código e como produto novo. `abrirDialogo` tira o retrato depois do preenchimento, então só o que a pessoa mudar conta como alteração (R6).

**7. Atalhos (`emitir.js`, `index.html`)**: um `keydown` no documento, com Ctrl (⌘ no macOS), que só age com a tela Emitir visível, a emissão disponível e nenhum `dialog[open]`: I adiciona linha e foca o produto (fecha a lista de busca aberta); Enter faz `requestSubmit()`. Linha de ajuda, `title` e `aria-keyshortcuts` montados conforme a plataforma (R11, R12).

**8. Documentação (R13)**: `CHANGELOG.md`, roteiro de homologação do app com CA10 a CA14 e uma linha em `docs/architecture.md` (comando novo).

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Filtrar no JS | A spec põe a regra no Rust; as chaves das tentativas anteriores nem chegam à tela |
| `LIKE` e `strftime` no SQL | Não ignoram acento; `emitida_em` guarda o fuso da máquina, e o mês é o de Brasília |
| Comando de busca separado | Duplicaria a listagem; parâmetros opcionais mantêm o contrato |
| Plugin de área de transferência | Dependência e permissão novas; a API da webview basta, e a falha tem aviso |
| Comando que monta a cópia no Rust | O formulário já vem no detalhe; a cópia só preenche a tela (invariante) |

## Mudanças
| Módulo / arquivo | Mudança | Requisitos |
|---|---|---|
| `crates/nfe-db/src/busca.rs` | `TermoNota`, `Mes` | R7, R8 |
| `crates/nfe-db/src/notas.rs` | `buscar_notas`, `meses_das_notas` | R7, R8 |
| `crates/app/src/servicos/notas.rs` | `listar` com filtros, `meses`, `pode_copiar` | R1, R7, R8 |
| `crates/app/src/comandos.rs`, `main.rs` | `listar_notas` com filtros, `meses_notas` | R7, R8 |
| `crates/app/ui/index.html`, `js/notas.js` | busca, mês, contagem, "Copiar", copiar chave e protocolo | R1, R4, R9, R10 |
| `crates/app/ui/js/emitir.js` | `preencherComNota`, `copiarNota`, aviso de ambiente, atalhos | R2 a R5, R11, R12 |
| `crates/app/ui/js/cadastros.js` | "Copiar" produto | R6 |
| `CHANGELOG.md`, `docs/roteiro-app-homologacao-sp.md`, `docs/architecture.md` | documentação | R13 |

## Contratos alterados
- `nfe-db`: `buscar_notas`, `meses_das_notas`, `busca::{TermoNota, Mes}` novos. Sem migração.
- IPC: `listar_notas` aceita `termo` e `mes` (opcionais); `meses_notas` novo; `DetalheNota.podeCopiar` novo. O `FormularioEmissao` não muda.

## Estratégia de teste
| Requisito / CA | Tipo de teste | Onde |
|---|---|---|
| R7, R8 | unitário | `nfe-db::busca` (termo, mês em Brasília, rótulo) |
| Restrição de desempenho | integração | `nfe-db/tests/busca.rs` (10.000 notas, busca e meses em menos de 200 ms) |
| R1 / CA1 | integração | `app/tests/notas.rs` |
| R2 / CA2, CA3 | integração | `app/tests/notas.rs` (formulário do detalhe) e `app/tests/emissao.rs` (cópia emitida com o próximo número) |
| R6 / CA4 | integração | `app/tests/cadastros.rs` |
| R7, R8 / CA5 a CA9 | integração | `app/tests/notas.rs` |
| CA10 a CA14 | manual | roteiro de homologação do app |

## Riscos e rollback
- WebKitGTK pode recusar `navigator.clipboard`: vale o aviso de R10.
- Ctrl+I e Ctrl+Enter só têm `preventDefault` quando agem.
- Sem migração: reverter os commits volta ao comportamento de hoje.
