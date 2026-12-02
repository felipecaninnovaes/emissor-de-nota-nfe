// Utilitários comuns: comandos Tauri, seletores, avisos. Trechos do util.js do Emissor de NFS-e.

export const invoke = window.__TAURI__.core.invoke;

export const $ = (sel, raiz = document) => raiz.querySelector(sel);
export const $$ = (sel, raiz = document) => [...raiz.querySelectorAll(sel)];

export function esc(texto) {
  return String(texto ?? "").replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c],
  );
}

/** Confirmação some em 4 s; erro fica até fechar (e é anunciado como alerta). */
export function toast(texto, erro = false) {
  const el = document.createElement("div");
  el.className = "toast" + (erro ? " erro" : "");
  const msg = document.createElement("span");
  msg.textContent = texto;
  el.append(msg);
  if (erro) {
    el.setAttribute("role", "alert");
    const fechar = document.createElement("button");
    fechar.type = "button";
    fechar.className = "fechar";
    fechar.textContent = "Fechar";
    fechar.addEventListener("click", () => el.remove());
    el.append(fechar);
  } else {
    setTimeout(() => el.remove(), 4000);
  }
  $("#toasts").append(el);
}

/** Chama um comando mostrando o cursor de espera; o erro volta como texto. */
export async function chamar(comando, args) {
  document.body.classList.add("ocupado");
  $("main")?.setAttribute("aria-busy", "true");
  try {
    return await invoke(comando, args);
  } finally {
    document.body.classList.remove("ocupado");
    $("main")?.removeAttribute("aria-busy");
  }
}

export function mostrarErro(el, e) {
  el.textContent = String(e);
  el.hidden = false;
}

/** dd/mm/aaaa de uma data RFC 3339. */
export function data(iso) {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? "" : d.toLocaleDateString("pt-BR");
}
