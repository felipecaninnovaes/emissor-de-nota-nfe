// Campo de busca no padrão combobox (ARIA 1.2) para o destinatário e o produto da emissão
// (spec 0010, R3, R5, R6), o campo de município (spec 0011, R3) e o campo NCM do produto
// (spec 0019, R5). Adaptado do componentes.js do Emissor de NFS-e.

import { $, esc, invoke, toast } from "./util.js";
import { limparErro, soDigitos } from "./formularios.js";

/** Anuncia um texto curto no leitor de tela sem mostrar nada (região viva escondida). */
export function anunciar(texto) {
  const el = $("#anuncio");
  el.textContent = "";
  setTimeout(() => (el.textContent = texto), 50);
}

let proximoId = 0;

/**
 * Liga o combobox: o foco fica no campo e a opção ativa é indicada por aria-activedescendant;
 * setas, Home/End, Enter, Esc e clique. Digitar busca depois de 200 ms; com o campo vazio, seta para
 * baixo ou clique mostram os primeiros. Só a resposta do último termo aparece.
 *
 * - `buscar(termo)` devolve a lista (ou null para não abrir);
 * - `opcao(item)` devolve o HTML de cada opção (com o texto já escapado);
 * - `aoEscolher(item)` recebe o escolhido;
 * - `acaoFinal`, opcional: `{ texto, aoEscolher(termo) }`, a última opção da lista ("Cadastrar
 *   novo produto…");
 * - `termo()`, opcional: o termo buscado pelo clique e pela seta para baixo com a lista fechada
 *   (o produto da linha mostra "código — descrição", que não é termo de busca).
 */
export function ligarCombobox(input, caixa, { rotulo, vazio, contagem, buscar, opcao, aoEscolher, acaoFinal, termo }) {
  const termoDoCampo = termo ?? (() => input.value.trim());
  let pendente = 0;
  let sequencia = 0;
  let resultados = [];
  let termoAtual = "";
  let foco = -1;
  /** Busca agendada ou em curso cuja resposta ainda não chegou. */
  let esperando = false;
  /** Enter apertado enquanto a busca do termo novo não chegou: escolhe o primeiro dela. */
  let escolherAoChegar = false;
  caixa.id ||= input.id ? `${input.id}-lista` : `combobox-${++proximoId}`;
  caixa.setAttribute("role", "listbox");
  caixa.setAttribute("aria-label", `${rotulo} encontrados`);
  input.setAttribute("role", "combobox");
  input.setAttribute("aria-autocomplete", "list");
  input.setAttribute("aria-controls", caixa.id);
  input.setAttribute("aria-expanded", "false");

  // A lista também é escondida por quem escolhe o item: aria-expanded acompanha o atributo hidden.
  new MutationObserver(() => {
    input.setAttribute("aria-expanded", String(!caixa.hidden));
    if (caixa.hidden) input.removeAttribute("aria-activedescendant");
  }).observe(caixa, { attributes: true, attributeFilter: ["hidden"] });

  /** Quantas opções dá para escolher: os resultados e, no fim, a ação. */
  const total = () => resultados.length + (acaoFinal ? 1 : 0);

  function desenhar() {
    caixa.hidden = false;
    const opcoes = resultados.map(
      (item, i) =>
        `<div role="option" id="${caixa.id}-${i}" data-i="${i}" aria-selected="${i === foco}" class="${
          i === foco ? "foco" : ""
        }">${opcao(item)}</div>`,
    );
    if (!resultados.length) {
      opcoes.push(`<div class="vazio" role="option" aria-disabled="true" aria-selected="false">${esc(vazio)}</div>`);
    }
    if (acaoFinal) {
      const i = resultados.length;
      opcoes.push(
        `<div role="option" id="${caixa.id}-${i}" data-i="${i}" aria-selected="${i === foco}" class="acao ${
          i === foco ? "foco" : ""
        }">${esc(acaoFinal.texto)}</div>`,
      );
    }
    caixa.innerHTML = opcoes.join("");
    if (foco >= 0) {
      input.setAttribute("aria-activedescendant", `${caixa.id}-${foco}`);
      document.getElementById(`${caixa.id}-${foco}`)?.scrollIntoView({ block: "nearest" });
    } else {
      input.removeAttribute("aria-activedescendant");
    }
  }

  function escolher(i) {
    // Quem escolhe recebe a lista já fechada (o produto da linha não a fecha sozinho).
    caixa.hidden = true;
    if (i < resultados.length) aoEscolher(resultados[i]);
    else if (acaoFinal && i === resultados.length) {
      acaoFinal.aoEscolher(termoAtual);
    }
  }

  /** Busca `termo` (vazio traz os primeiros) e abre a lista; `espera` em ms. */
  function pesquisar(termo, espera) {
    clearTimeout(pendente);
    const minha = ++sequencia;
    esperando = true;
    pendente = setTimeout(async () => {
      let achados;
      try {
        achados = await buscar(termo);
      } catch (e) {
        if (minha === sequencia) {
          esperando = escolherAoChegar = false;
          toast(String(e), true);
        }
        return;
      }
      // Resposta de uma busca antiga que chega depois da nova: descartada.
      if (minha !== sequencia || document.activeElement !== input) return;
      esperando = false;
      if (!achados) {
        escolherAoChegar = false;
        caixa.hidden = true;
        return;
      }
      resultados = achados;
      termoAtual = termo;
      foco = total() ? 0 : -1;
      if (escolherAoChegar && resultados.length) {
        escolherAoChegar = false;
        escolher(0);
        return;
      }
      escolherAoChegar = false;
      desenhar();
      anunciar(resultados.length ? contagem(resultados.length) : vazio);
    }, espera);
  }

  input.addEventListener("input", () => {
    const termo = input.value.trim();
    escolherAoChegar = false;
    if (!termo) {
      clearTimeout(pendente);
      sequencia++;
      esperando = false;
      caixa.hidden = true;
      return;
    }
    pesquisar(termo, 200);
  });

  // Clique no campo com a lista fechada: mostra os primeiros (ou os do termo digitado).
  input.addEventListener("click", () => {
    if (caixa.hidden) pesquisar(termoDoCampo(), 0);
  });

  input.addEventListener("keydown", (ev) => {
    // Ctrl+Enter (⌘+Enter) não é do campo: é o atalho de revisar ou de salvar (spec 0016, R11).
    if (ev.key === "Enter" && !ev.ctrlKey && !ev.metaKey) {
      // Enter na busca nunca envia o formulário da emissão. Com a busca do termo digitado ainda a
      // caminho, a lista na tela é a do termo anterior: o Enter vale para o primeiro da nova.
      ev.preventDefault();
      if (esperando) escolherAoChegar = true;
      else if (!caixa.hidden && foco >= 0) escolher(foco);
      return;
    }
    if (caixa.hidden) {
      if (ev.key === "ArrowDown") {
        ev.preventDefault();
        pesquisar(termoDoCampo(), 0);
      }
      return;
    }
    const n = total();
    const destino = { ArrowDown: foco + 1, ArrowUp: foco - 1, Home: 0, End: n - 1 }[ev.key];
    if (destino !== undefined && n) {
      ev.preventDefault();
      foco = (destino + n) % n;
      desenhar();
    } else if (ev.key === "Escape") {
      // Esc fecha só a lista, não o diálogo nem a tela.
      ev.preventDefault();
      ev.stopPropagation();
      caixa.hidden = true;
    }
  });

  // mousedown com preventDefault: o clique escolhe sem tirar o foco do campo antes da hora.
  caixa.addEventListener("mousedown", (ev) => {
    ev.preventDefault();
    const item = ev.target.closest("[data-i]");
    if (item) escolher(Number(item.dataset.i));
  });

  input.addEventListener("blur", () => {
    clearTimeout(pendente);
    sequencia++;
    esperando = escolherAoChegar = false;
    caixa.hidden = true;
  });
}

/**
 * Campo de município (spec 0011, R3): aceita o nome ou o código IBGE e busca na tabela embutida, só
 * na UF de `uf()`. O valor do campo é o código; `ajuda` mostra "Nome/UF" abaixo dele, ou o aviso de
 * código fora da tabela. `aoMudar()`, opcional, roda quando a pessoa digita ou escolhe na lista.
 * Devolve `descrever()`, que atualiza a ajuda (ao pôr um código no campo sem digitação) e resolve
 * com o município da tabela ou `null`.
 */
export function ligarCampoMunicipio(campo, ajuda, { uf = () => "SP", aoMudar = () => {} } = {}) {
  let sequencia = 0;

  async function descrever() {
    const minha = ++sequencia;
    const codigo = soDigitos(campo.value);
    if (codigo.length !== 7) {
      ajuda.textContent = "";
      return null;
    }
    try {
      const { itens } = await invoke("buscar_municipios", { termo: codigo, uf: uf() });
      // A pessoa já mudou o campo: a descrição desta resposta não vale mais.
      if (minha !== sequencia) return null;
      const m = itens.find((i) => i.codigo === codigo) ?? null;
      ajuda.textContent = m ? `${m.nome}/${m.uf}` : `Município não encontrado na tabela do IBGE de ${uf()}`;
      return m;
    } catch (e) {
      toast(String(e), true);
      return null;
    }
  }

  campo.addEventListener("input", () => {
    aoMudar();
    descrever();
  });
  ligarCombobox(campo, campo.parentElement.querySelector(".resultados"), {
    rotulo: "Municípios",
    vazio: "Nenhum município encontrado.",
    contagem: (n) => `${n} município(s) encontrado(s).`,
    // Campo vazio não abre a lista: a tabela tem centenas de municípios por UF.
    buscar: async (termo) => (termo ? (await invoke("buscar_municipios", { termo, uf: uf() })).itens : null),
    opcao: (m) => `${esc(m.nome)} · ${esc(m.uf)}<small>${esc(m.codigo)}</small>`,
    aoEscolher(m) {
      campo.value = m.codigo;
      limparErro(campo);
      aoMudar();
      descrever();
    },
  });
  return descrever;
}

/** NCM de 8 dígitos como na tabela do Siscomex: "61091000" → "6109.10.00". Outro tamanho fica como veio. */
export function formatarNcm(codigo) {
  const d = soDigitos(codigo);
  return d.length === 8 ? `${d.slice(0, 4)}.${d.slice(4, 6)}.${d.slice(6)}` : String(codigo ?? "");
}

/**
 * Campo NCM do produto (spec 0019, R5, R6): aceita o código ou a descrição da mercadoria e busca na
 * tabela do Siscomex embutida. Escolher na lista põe o código formatado no campo. Com um código de 8
 * dígitos no campo, `ajuda` mostra a descrição composta ou o aviso de código fora da tabela; o
 * produto pode ser salvo assim mesmo. Devolve `descrever()`, que atualiza a ajuda (ao abrir um
 * produto) e resolve com o código da tabela ou `null`.
 */
export function ligarCampoNcm(campo, ajuda) {
  let sequencia = 0;

  async function descrever() {
    const minha = ++sequencia;
    const valor = campo.value.trim();
    // Só um código (dígitos com pontos, hífens ou espaços) tem descrição; texto é termo de busca.
    const codigo = /^[\d.\-\s]+$/.test(valor) ? soDigitos(valor) : "";
    if (codigo.length !== 8) {
      ajuda.textContent = "";
      return null;
    }
    try {
      const { data, itens } = await invoke("buscar_ncm", { termo: codigo });
      // A pessoa já mudou o campo: a descrição desta resposta não vale mais.
      if (minha !== sequencia) return null;
      const item = itens.find((i) => i.codigo === codigo) ?? null;
      ajuda.textContent = item ? item.descricao : `NCM não encontrado na tabela do Siscomex de ${data}; confira o código`;
      return item;
    } catch (e) {
      toast(String(e), true);
      return null;
    }
  }

  campo.addEventListener("input", descrever);
  ligarCombobox(campo, campo.parentElement.querySelector(".resultados"), {
    rotulo: "Códigos NCM",
    vazio: "Nenhum NCM encontrado.",
    contagem: (n) => (n === 1 ? "1 NCM encontrado." : `${n} NCM encontrados.`),
    // Campo vazio não abre a lista: a tabela tem mais de 10 mil códigos.
    buscar: async (termo) => (termo ? (await invoke("buscar_ncm", { termo })).itens : null),
    opcao: (i) => `${esc(formatarNcm(i.codigo))}<small>${esc(i.descricao)}</small>`,
    aoEscolher(i) {
      campo.value = formatarNcm(i.codigo);
      limparErro(campo);
      descrever();
    },
  });
  return descrever;
}
