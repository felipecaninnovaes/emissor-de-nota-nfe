// Importação de produtos do CSV exportado pelo Bling (spec 0020). O seletor e a leitura do
// arquivo ficam no Rust: aqui só chegam as linhas lidas e a prévia. A grade é editável; a regra é
// a do Rust, chamada por "Conferir", ao trocar a opção ou ao marcar e desmarcar uma linha.

import { $, chamar, esc, toast } from "./util.js";
import { crtAtual, emitenteAtual } from "./navegacao.js";

const POR_PAGINA = 100;

/** Campo do erro (o do cadastro, R5) → campo da linha na grade. */
const CAMPO_DO_ERRO = {
  código: "codigo",
  descrição: "descricao",
  unidade: "unidade",
  NCM: "ncm",
  "preço unitário": "preco",
  origem: "origem",
  "informações adicionais": "informacoesAdicionais",
};

const COLUNAS = [
  { campo: "codigo", rotulo: "Código" },
  { campo: "descricao", rotulo: "Descrição" },
  { campo: "unidade", rotulo: "Unidade" },
  { campo: "ncm", rotulo: "NCM" },
  { campo: "preco", rotulo: "Preço", modo: "decimal" },
  { campo: "origem", rotulo: "Origem", modo: "numeric" },
];

const painel = $("#importacao");
const corpo = $("#importacao-linhas");
const soErros = $("#importacao-so-erros");
const botao = $("#importar-bling");
const erro = $("#erro-importacao");

/** Linhas da grade (`LinhaImportacao`), como a pessoa as deixou. */
let linhas = [];
/** Número da linha → `LinhaConferida` da última conferência. */
let conferidas = new Map();
let resumo = null;
let pagina = 0;
/** Emitente da prévia: trocar o emitente no topo descarta a prévia. */
let empresaDaPrevia = null;
let aoImportar = () => {};

/** A tela Produtos avisa aqui como recarregar a lista depois de importar. */
export function ligarImportacao(recarregar) {
  aoImportar = recarregar;
}

/** R2: com o emitente do Regime Normal, o botão fica desabilitado, com a explicação. */
function ajustarBotao() {
  const normal = crtAtual() === 3;
  botao.disabled = normal;
  $("#importar-bling-ajuda").hidden = !normal;
}

const modo = () => document.querySelector('input[name="importacao-modo"]:checked').value;
const errosDa = (l) => conferidas.get(l.linha)?.erros ?? [];

function fechar() {
  linhas = [];
  conferidas = new Map();
  resumo = null;
  empresaDaPrevia = null;
  corpo.innerHTML = "";
  erro.hidden = true;
  painel.hidden = true;
}

function aplicar(previa) {
  conferidas = new Map(previa.linhas.map((l) => [l.linha, l]));
  resumo = previa.resumo;
  desenhar();
}

function desenharResumo() {
  const r = resumo;
  const el = $("#importacao-resumo");
  el.className = "aviso " + (r.comErro ? "atencao" : "ok");
  el.textContent =
    `${r.novos} novo(s) · ${r.atualizados} a atualizar · ${r.ignorados} ignorado(s) por já estarem cadastrados · ` +
    `${r.desmarcados} desmarcado(s) · ${r.comErro} com erro`;
  $("#importacao-gravar").disabled = !linhas.some((l) => l.importar);
}

function celula(l, { campo, rotulo, modo: teclado }, erros) {
  const id = `imp-${l.linha}-${campo}`;
  const motivos = erros.filter((e) => CAMPO_DO_ERRO[e.campo] === campo).map((e) => e.motivo);
  const invalido = motivos.length
    ? ` aria-invalid="true" aria-describedby="${id}-erro"`
    : "";
  return `<td><input id="${id}" data-linha="${l.linha}" data-campo="${campo}" value="${esc(l[campo])}"
      aria-label="${esc(rotulo)} da linha ${l.linha}"${teclado ? ` inputmode="${teclado}"` : ""}${invalido} autocomplete="off">${
    motivos.length ? `<p class="erro-campo" id="${id}-erro">${esc(motivos.join("; "))}</p>` : ""
  }</td>`;
}

function linhaHtml(l) {
  const c = conferidas.get(l.linha);
  const erros = c?.erros ?? [];
  // Erro de um campo que a grade não tem (não deveria acontecer) fica junto do número da linha.
  const outros = erros.filter((e) => !CAMPO_DO_ERRO[e.campo]).map((e) => `${e.campo}: ${e.motivo}`);
  const marcar = (campo, rotulo, valor) =>
    `<td><input type="checkbox" data-linha="${l.linha}" data-campo="${campo}" aria-label="${rotulo} da linha ${l.linha}"${
      valor ? " checked" : ""
    }></td>`;
  return `<tr${c?.jaCadastrado ? ' class="ja-cadastrado"' : ""}>
    <td class="dado">${l.linha}${c?.jaCadastrado ? ' <span class="selo pendente">já cadastrado</span>' : ""}${
      outros.length ? `<p class="erro-campo">${esc(outros.join("; "))}</p>` : ""
    }</td>
    ${marcar("importar", "Importar", l.importar)}
    ${COLUNAS.map((col) => celula(l, col, erros)).join("")}
    ${marcar("ativo", "Ativo", l.ativo)}
    ${celula(l, { campo: "informacoesAdicionais", rotulo: "Informações adicionais" }, erros)}
  </tr>`;
}

function desenhar() {
  // Redesenhar troca os campos: o foco volta ao mesmo campo da mesma linha, se ele continuar na página.
  const focado = corpo.contains(document.activeElement) ? document.activeElement.dataset : null;
  const lista = soErros.checked ? linhas.filter((l) => errosDa(l).length) : linhas;
  const paginas = Math.max(1, Math.ceil(lista.length / POR_PAGINA));
  pagina = Math.min(pagina, paginas - 1);
  const inicio = pagina * POR_PAGINA;
  const fatia = lista.slice(inicio, inicio + POR_PAGINA);
  corpo.innerHTML = fatia.length
    ? fatia.map(linhaHtml).join("")
    : `<tr><td colspan="10" class="vazio">${soErros.checked ? "Nenhuma linha com erro." : "Nenhuma linha."}</td></tr>`;
  $("#paginacao-importacao").hidden = paginas <= 1;
  $("#importacao-faixa").textContent = lista.length
    ? `${inicio + 1} a ${Math.min(inicio + POR_PAGINA, lista.length)} de ${lista.length} · página ${pagina + 1} de ${paginas}`
    : "";
  $("#importacao-anterior").disabled = pagina === 0;
  $("#importacao-proxima").disabled = pagina >= paginas - 1;
  desenharResumo();
  if (focado?.linha) {
    corpo.querySelector(`input[data-linha="${focado.linha}"][data-campo="${focado.campo}"]`)?.focus();
  }
}

async function conferir() {
  erro.hidden = true;
  aplicar(await chamar("conferir_importacao", { empresaId: empresaDaPrevia, linhas, modo: modo() }));
}

const avisar = (p) => p.catch((e) => toast(String(e), true));

botao.addEventListener("click", async () => {
  const empresaId = emitenteAtual();
  if (!empresaId) return toast("Escolha um emitente no topo.", true);
  try {
    const lido = await chamar("escolher_csv_bling", { empresaId });
    if (!lido) return; // seletor cancelado (R1)
    linhas = lido.linhas;
    empresaDaPrevia = empresaId;
    pagina = 0;
    soErros.checked = false;
    document.querySelector('input[name="importacao-modo"][value="ignorar"]').checked = true;
    erro.hidden = true;
    painel.hidden = false;
    aplicar(lido.previa);
    $("#titulo-importacao").focus();
  } catch (e) {
    toast(String(e), true);
  }
});

const linhaPorNumero = (n) => linhas.find((l) => l.linha === Number(n));

corpo.addEventListener("input", (ev) => {
  const el = ev.target;
  if (!el.dataset.campo || el.type === "checkbox") return;
  const l = linhaPorNumero(el.dataset.linha);
  if (l) l[el.dataset.campo] = el.value;
});

corpo.addEventListener("change", (ev) => {
  const el = ev.target;
  if (el.type !== "checkbox" || !el.dataset.campo) return;
  const l = linhaPorNumero(el.dataset.linha);
  if (!l) return;
  l[el.dataset.campo] = el.checked;
  // Marcar ou desmarcar muda o resumo e os códigos repetidos (R5, R7).
  if (el.dataset.campo === "importar") avisar(conferir());
});

for (const r of document.querySelectorAll('input[name="importacao-modo"]')) {
  r.addEventListener("change", () => avisar(conferir()));
}
soErros.addEventListener("change", () => {
  pagina = 0;
  desenhar();
});
$("#importacao-anterior").addEventListener("click", () => {
  pagina = Math.max(0, pagina - 1);
  desenhar();
});
$("#importacao-proxima").addEventListener("click", () => {
  pagina += 1;
  desenhar();
});
$("#importacao-conferir").addEventListener("click", () => avisar(conferir()));
$("#importacao-cancelar").addEventListener("click", fechar);

$("#importacao-gravar").addEventListener("click", async (ev) => {
  // Desabilitado enquanto grava: um duplo clique gravaria a importação duas vezes na auditoria.
  const gravar = ev.currentTarget;
  if (gravar.disabled) return;
  gravar.disabled = true;
  erro.hidden = true;
  try {
    const r = await chamar("importar_produtos", { empresaId: empresaDaPrevia, linhas, modo: modo() });
    if (r.comErros) {
      aplicar(r.comErros);
      erro.textContent = "Nada foi gravado: corrija ou desmarque as linhas com erro e importe de novo.";
      erro.hidden = false;
      return;
    }
    const g = r.gravado;
    toast(`Importação concluída: ${g.criados} criado(s), ${g.atualizados} atualizado(s), ${g.ignorados} ignorado(s).`);
    fechar();
    await aoImportar();
  } catch (e) {
    erro.textContent = String(e);
    erro.hidden = false;
  } finally {
    gravar.disabled = !linhas.some((l) => l.importar);
  }
});

document.addEventListener("emitente", () => {
  fechar();
  ajustarBotao();
});
document.addEventListener("tela", (ev) => {
  if (ev.detail === "produtos") ajustarBotao();
});
ajustarBotao();
