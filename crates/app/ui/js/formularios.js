// Diálogos de cadastro (spec 0010, R13 a R16): máscaras ao sair do campo, erro do Rust junto do
// campo, Enter que salva e pergunta antes de descartar alterações. Adaptado do formularios.js do
// Emissor de NFS-e, sem a validação dos formatos: aqui ela é só do Rust.

import { $, $$, mostrarErro, toast } from "./util.js";

/** Erro de um campo específico: aparece embaixo dele em vez de no aviso geral. */
export class ErroCampo extends Error {
  constructor(campo, mensagem) {
    super(mensagem);
    this.campo = campo;
  }
}

const soDigitos = (t) => String(t ?? "").replace(/\D/g, "");
const soLetrasENumeros = (t) => String(t ?? "").replace(/[^0-9A-Za-z]/g, "").toUpperCase();

const mascaraCnpj = (t) => {
  const c = soLetrasENumeros(t);
  return c.length === 14 ? `${c.slice(0, 2)}.${c.slice(2, 5)}.${c.slice(5, 8)}/${c.slice(8, 12)}-${c.slice(12)}` : t;
};
const mascaraCpf = (t) => {
  const c = soDigitos(t);
  return c.length === 11 && !/[A-Za-z]/.test(t)
    ? `${c.slice(0, 3)}.${c.slice(3, 6)}.${c.slice(6, 9)}-${c.slice(9)}`
    : t;
};

/**
 * Máscaras dos campos marcados com data-formato (R16): arrumam o texto ao sair do campo, aceitando
 * colar com ou sem pontuação. Texto fora do tamanho esperado fica como foi digitado; quem confere é
 * o Rust, que também tira a pontuação antes de gravar.
 */
const MASCARAS = {
  cnpj: mascaraCnpj,
  /** CPF (11 dígitos) ou CNPJ (14 caracteres, inclusive o alfanumérico). */
  documento: (t) => (soLetrasENumeros(t).length === 14 ? mascaraCnpj(t) : mascaraCpf(t)),
  cep: (t) => {
    const c = soDigitos(t);
    return c.length === 8 && !/[A-Za-z]/.test(t) ? `${c.slice(0, 5)}-${c.slice(5)}` : t;
  },
  telefone: (t) => {
    const c = soDigitos(t);
    if (/[A-Za-z]/.test(t)) return t;
    if (c.length === 10) return `(${c.slice(0, 2)}) ${c.slice(2, 6)}-${c.slice(6)}`;
    if (c.length === 11) return `(${c.slice(0, 2)}) ${c.slice(2, 7)}-${c.slice(7)}`;
    return t;
  },
};

export function aplicarMascara(el) {
  const mascara = MASCARAS[el.dataset?.formato];
  if (mascara && el.value.trim()) el.value = mascara(el.value.trim());
}

/** Só letras e números, em maiúsculas: o documento como o Rust grava. */
export const documentoLimpo = soLetrasENumeros;
export { soDigitos };

// ---------------------------------------------------------------- erro junto do campo (R15)

function celulaDe(el) {
  return el.closest(".grade > *") ?? el.parentElement;
}

/** O parágrafo do erro do campo, pelo id: outros avisos da mesma célula não são tocados. */
const idDoErro = (el) => `${el.id || el.name}-erro`;
const erroDe = (el) => $(`#${CSS.escape(idDoErro(el))}`, celulaDe(el));

export function marcarErro(el, mensagem) {
  let p = erroDe(el);
  if (!p) {
    p = document.createElement("p");
    p.className = "erro-campo";
    p.id = idDoErro(el);
    celulaDe(el).append(p);
  }
  p.textContent = mensagem;
  el.setAttribute("aria-invalid", "true");
  const descritos = new Set((el.getAttribute("aria-describedby") ?? "").split(" ").filter(Boolean));
  descritos.add(p.id);
  el.setAttribute("aria-describedby", [...descritos].join(" "));
}

export function limparErro(el) {
  const p = erroDe(el);
  if (p) {
    const resto = (el.getAttribute("aria-describedby") ?? "").split(" ").filter((id) => id && id !== p.id);
    if (resto.length) el.setAttribute("aria-describedby", resto.join(" "));
    else el.removeAttribute("aria-describedby");
    p.remove();
  }
  el.removeAttribute("aria-invalid");
}

export function limparErros(raiz) {
  for (const el of $$('[aria-invalid="true"]', raiz)) limparErro(el);
}

/** "obrigatório" → "Obrigatório." */
function frase(texto) {
  const t = texto.trim();
  return t.charAt(0).toUpperCase() + t.slice(1) + (/[.!?]$/.test(t) ? "" : ".");
}

/**
 * Erro do Rust no formato "campo: motivo" (Display de `ErroCadastro`): se `mapa` conhece o campo,
 * marca o elemento do formulário e põe o foco nele. Devolve se marcou; senão, o erro vai para o
 * aviso geral. Só nomes conhecidos contam, para um ":" no meio de outra mensagem não virar campo.
 */
export function erroNoCampo(e, mapa, form) {
  if (e instanceof ErroCampo) {
    const el = form.elements.namedItem(e.campo);
    if (!el) return false;
    marcarErro(el, e.message);
    el.focus();
    return true;
  }
  const texto = String(e);
  const i = texto.indexOf(": ");
  if (i < 0) return false;
  const nome = mapa[texto.slice(0, i)];
  const el = nome && form.elements.namedItem(nome);
  if (!el || el.disabled) return false;
  marcarErro(el, frase(texto.slice(i + 2)));
  el.focus();
  return true;
}

// Ao sair do campo, arruma o formato; corrigir um campo marcado tira a marca.
document.addEventListener("change", (ev) => {
  const el = ev.target;
  if (el.dataset?.formato) aplicarMascara(el);
});
document.addEventListener("input", (ev) => {
  const el = ev.target;
  if (el.getAttribute?.("aria-invalid") === "true") limparErro(el);
});
document.addEventListener("change", (ev) => {
  const el = ev.target;
  if (el.tagName === "SELECT" && el.getAttribute("aria-invalid") === "true") limparErro(el);
});

// ---------------------------------------------------------------- confirmação e descarte (R14)

/**
 * Confirmação do próprio app: o `confirm()` do navegador não funciona em todos os webviews.
 * Devolve uma promessa de true/false.
 */
export function confirmar(texto, { ok = "Confirmar", cancelar = "Cancelar" } = {}) {
  const dlg = $("#dlg-confirmar");
  $("#confirmar-texto").textContent = texto;
  $("#confirmar-sim").textContent = ok;
  $("#confirmar-nao").textContent = cancelar;
  return new Promise((resolve) => {
    dlg.addEventListener("close", () => resolve(dlg.returnValue === "sim"), { once: true });
    dlg.returnValue = "nao";
    dlg.showModal();
    $("#confirmar-sim").focus();
  });
}

/**
 * Retrato do formulário, para saber se houve alterações. A senha entra só como "preenchida ou
 * não": o valor dela não fica guardado aqui.
 */
function retrato(form) {
  const valores = [];
  for (const el of form.elements) {
    const chave = el.name || el.id;
    if (!chave || el.tagName === "BUTTON") continue;
    if (el.type === "password") valores.push([chave, el.value !== ""]);
    else valores.push([chave, el.type === "checkbox" ? el.checked : el.value]);
  }
  return JSON.stringify(valores);
}

/** Foco inicial: o primeiro campo vazio do diálogo (ou o primeiro campo, se já vem preenchido). */
function focarPrimeiroCampo(form) {
  const campos = $$("input, select, textarea", form).filter(
    (el) => !el.disabled && !el.readOnly && el.type !== "hidden" && el.getClientRects().length,
  );
  const vazio = campos.find((el) => el.tagName !== "SELECT" && el.type !== "checkbox" && !el.value);
  (vazio ?? campos[0])?.focus();
}

/**
 * Abre um diálogo de cadastro já preenchido (R13, R14, R15). `salvar()` roda ao salvar e pode
 * devolver o que fazer com o diálogo já fechado (recarregar a lista, por exemplo). Erro de um campo
 * conhecido em `mapa` (nome do campo no Rust → `name` no formulário) aparece embaixo dele; os
 * outros, em `erro`. "Cancelar" (`[data-cancelar]`) e Esc perguntam antes de descartar alterações.
 */
export function abrirDialogo(dlg, { erro, mapa = {}, salvar }) {
  const form = $("form", dlg);
  form.dataset.cadastro = "";
  erro.hidden = true;
  limparErros(form);
  const inicial = retrato(form);
  const descartar = async () => {
    if (
      retrato(form) === inicial ||
      (await confirmar("Descartar as alterações feitas?", { ok: "Descartar", cancelar: "Continuar editando" }))
    ) {
      dlg.close();
    }
  };

  // Um envio por vez: o Enter usa requestSubmit(), que envia mesmo com o botão travado.
  let salvando = false;
  form.onsubmit = async (ev) => {
    ev.preventDefault();
    if (salvando) return;
    salvando = true;
    const botao = ev.submitter ?? $("button[type=submit], button:not([type])", form);
    erro.hidden = true;
    limparErros(form);
    botao.disabled = true;
    let depois;
    try {
      depois = await salvar();
    } catch (e) {
      if (!erroNoCampo(e, mapa, form)) {
        mostrarErro(erro, e);
        erro.scrollIntoView({ block: "nearest" });
      }
      return;
    } finally {
      botao.disabled = false;
      salvando = false;
    }
    dlg.close();
    // Com o diálogo já fechado, uma falha aqui (recarregar a lista) não parece falha do cadastro.
    if (typeof depois === "function") Promise.resolve().then(depois).catch((e) => toast(String(e), true));
  };
  for (const b of $$("[data-cancelar]", form)) b.onclick = descartar;
  dlg.oncancel = (ev) => {
    ev.preventDefault(); // o Esc passa pela mesma pergunta do "Cancelar"
    descartar();
  };
  if (!dlg.open) dlg.showModal();
  const corpo = $(".dialogo-corpo", dlg);
  if (corpo) corpo.scrollTop = 0;
  focarPrimeiroCampo(form);
}

// Enter nos diálogos de cadastro (R13): num campo, salva; no CNPJ e no CEP (`data-consulta`),
// consulta; num texto longo, só Ctrl+Enter salva. O "Cancelar" é type="button", então nem o envio
// implícito do navegador o aciona.
document.addEventListener("keydown", (ev) => {
  if (ev.key !== "Enter" || ev.defaultPrevented || ev.shiftKey || ev.altKey || ev.isComposing) return;
  const el = ev.target;
  const form = el.closest?.("form[data-cadastro]");
  if (!form || el.tagName === "BUTTON") return;
  if (el.tagName === "TEXTAREA" && !ev.ctrlKey) return;
  ev.preventDefault();
  // Campo só de leitura (o CNPJ na edição) não consulta: o Enter salva.
  if (!ev.ctrlKey && el.dataset.consulta !== undefined && !el.readOnly) {
    el.dispatchEvent(new CustomEvent("consultar", { bubbles: true }));
    return;
  }
  form.requestSubmit();
});
