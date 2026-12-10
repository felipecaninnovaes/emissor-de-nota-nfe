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

/** Aviso de que a nota não foi gravada por completo na pasta das notas (spec 0009, R7): fica até fechar. */
export function avisarPasta(r) {
  if (r?.avisoPasta) toast(`Atenção: ${r.avisoPasta}`, true);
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

/** Valor em décimos de milésimo com vírgula, de 2 a 4 casas: 503300 → "50,33"; 3333 → "0,3333". */
export function decimalE4(v) {
  const n = Number(v);
  const inteiro = Math.floor(n / 10000);
  let casas = String(n % 10000).padStart(4, "0");
  while (casas.length > 2 && casas.endsWith("0")) casas = casas.slice(0, -1);
  return `${inteiro.toLocaleString("pt-BR")},${casas}`;
}

/** Centavos em reais com vírgula: 12345 → "123,45". */
export function reais(centavos) {
  return (Number(centavos) / 100).toLocaleString("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

/** dd/mm/aaaa hh:mm de uma data RFC 3339. */
/** Nome do ambiente da SEFAZ-SP (spec 0008). */
export function nomeAmbiente(ambiente) {
  return ambiente === "producao" ? "Produção" : "Homologação";
}

/** Para onde vai o envio, para os textos de revisão e dos eventos (spec 0008, R10). */
export function destinoSefaz(ambiente) {
  return ambiente === "producao"
    ? "a Produção da SEFAZ-SP e tem valor fiscal"
    : "a homologação da SEFAZ-SP (testes, sem valor fiscal)";
}

/** Selo "Homologação" das notas de teste (spec 0008, R11); nas de Produção, nada. */
export function seloHomologacao(ambiente) {
  return ambiente === "homologacao"
    ? ' <span class="selo homologacao" title="Nota de testes, sem valor fiscal">Homologação</span>'
    : "";
}

export function dataHora(iso) {
  const d = new Date(iso);
  return Number.isNaN(d.getTime())
    ? ""
    : d.toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
}

/** CPF ou CNPJ com máscara (sem máscara se o tamanho não bate). */
export function documento(d) {
  const s = String(d ?? "");
  if (s.length === 11) return `${s.slice(0, 3)}.${s.slice(3, 6)}.${s.slice(6, 9)}-${s.slice(9)}`;
  if (s.length === 14) return `${s.slice(0, 2)}.${s.slice(2, 5)}.${s.slice(5, 8)}/${s.slice(8, 12)}-${s.slice(12)}`;
  return s;
}
