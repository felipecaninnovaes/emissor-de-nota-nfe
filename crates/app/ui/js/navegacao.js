// Navegação entre as telas (botões `data-tela` da barra lateral) e o emitente escolhido no topo,
// que vale para Emitir, Notas, Destinatários e Produtos (spec 0003).

import { $, $$, esc, invoke } from "./util.js";
import { quandoEntrar } from "./trava.js";

const CHAVE_EMITENTE = "emitente-atual";

/** Mostra a tela `nome` e avisa quem precisa recarregar. */
export function irPara(nome) {
  for (const b of $$("nav button[data-tela]")) {
    const ativo = b.dataset.tela === nome;
    b.classList.toggle("ativo", ativo);
    if (ativo) b.setAttribute("aria-current", "page");
    else b.removeAttribute("aria-current");
  }
  for (const s of $$("section[data-tela]")) s.hidden = s.dataset.tela !== nome;
  $(`section[data-tela="${nome}"] h1`)?.focus();
  document.dispatchEvent(new CustomEvent("tela", { detail: nome }));
}

for (const b of $$("nav button[data-tela]")) b.addEventListener("click", () => irPara(b.dataset.tela));

/** Id do emitente escolhido no topo, ou null se não há emitente ativo. */
export function emitenteAtual() {
  const v = $("#emitente-atual").value;
  return v ? Number(v) : null;
}

/** Recarrega a lista do topo, mantendo a escolha (guardada só nesta janela). */
export async function carregarEmitentes() {
  const ativos = (await invoke("listar_empresas", { incluirDesativadas: false })).filter((e) => e.ativa);
  const sel = $("#emitente-atual");
  const anterior = sel.value || sessionStorage.getItem(CHAVE_EMITENTE) || "";
  sel.innerHTML = ativos.length
    ? ativos.map((e) => `<option value="${e.id}">${esc(e.razao_social)} — ${esc(e.cnpj)}</option>`).join("")
    : `<option value="">Cadastre um emitente</option>`;
  if (ativos.some((e) => String(e.id) === anterior)) sel.value = anterior;
  avisarMudanca();
}

function avisarMudanca() {
  sessionStorage.setItem(CHAVE_EMITENTE, $("#emitente-atual").value);
  document.dispatchEvent(new CustomEvent("emitente", { detail: emitenteAtual() }));
}

$("#emitente-atual").addEventListener("change", avisarMudanca);
document.addEventListener("empresas-atualizadas", () => carregarEmitentes().catch(() => {}));
quandoEntrar(carregarEmitentes);
