// Destinatários e produtos do emitente escolhido no topo, e o responsável técnico (spec 0003,
// R1, R3, R4). Desativar não apaga: o cadastro some das escolhas da emissão e pode ser reativado.

import { $, chamar, decimalE4, documento, esc, invoke, mostrarErro, toast } from "./util.js";
import { abrirDialogo, aplicarMascara } from "./formularios.js";
import { emitenteAtual } from "./navegacao.js";
import { quandoEntrar } from "./trava.js";

document.addEventListener("emitente", () => {
  carregarDestinatarios().catch((e) => toast(String(e), true));
  carregarProdutos().catch((e) => toast(String(e), true));
});

const semEmitente = (colunas) =>
  `<tr><td colspan="${colunas}" class="vazio">Cadastre um emitente em Emitentes e escolha-o no topo.</td></tr>`;

// ================================================================ destinatários

let destinatarios = [];
let destinatarioEditado = null;
const formDest = $("#form-destinatario");
const campoDest = (nome) => formDest.elements.namedItem(nome);

$("#mostrar-destinatarios-desativados").addEventListener("change", () =>
  carregarDestinatarios().catch((e) => toast(String(e), true)),
);

async function carregarDestinatarios() {
  const empresaId = emitenteAtual();
  const corpo = $("#lista-destinatarios");
  if (!empresaId) {
    destinatarios = [];
    corpo.innerHTML = semEmitente(4);
    return;
  }
  destinatarios = (
    await invoke("listar_destinatarios", {
      empresaId,
      termo: "",
      incluirDesativados: $("#mostrar-destinatarios-desativados").checked,
      pagina: 0,
      porPagina: 100,
    })
  ).itens;
  corpo.innerHTML = destinatarios.length
    ? destinatarios
        .map(
          (d, i) => `<tr>
        <td class="dado">${esc(documento(d.documento))}</td>
        <td>${esc(d.nome)}${d.ativo ? "" : ` <span class="selo cancelada">Desativado</span>`}</td>
        <td>${esc(d.endereco.municipio)}/${esc(d.endereco.uf)}</td>
        <td>${
          d.ativo
            ? `<button type="button" class="botao pequeno" data-acao="editar" data-i="${i}">Editar</button>
               <button type="button" class="botao pequeno" data-acao="desativar" data-i="${i}">Desativar</button>`
            : `<button type="button" class="botao pequeno" data-acao="reativar" data-i="${i}">Reativar</button>`
        }</td>
      </tr>`,
        )
        .join("")
    : `<tr><td colspan="4" class="vazio">Nenhum destinatário cadastrado neste emitente.</td></tr>`;
}

$("#lista-destinatarios").addEventListener("click", async (ev) => {
  const b = ev.target.closest("button[data-acao]");
  if (!b) return;
  const d = destinatarios[Number(b.dataset.i)];
  try {
    if (b.dataset.acao === "editar") abrirDestinatario(d);
    else if (b.dataset.acao === "desativar") {
      await chamar("desativar_destinatario", { id: d.id });
      toast("Destinatário desativado.");
    } else if (b.dataset.acao === "reativar") {
      await chamar("reativar_destinatario", { id: d.id });
      toast("Destinatário reativado.");
    }
    await carregarDestinatarios();
  } catch (e) {
    toast(String(e), true);
  }
});

$("#novo-destinatario").addEventListener("click", () => {
  if (!emitenteAtual()) return toast("Escolha um emitente no topo.", true);
  abrirDestinatario(null);
});

function abrirDestinatario(d) {
  destinatarioEditado = d;
  formDest.reset();
  $("#erro-destinatario").hidden = true;
  $("#titulo-destinatario").textContent = d ? "Editar destinatário" : "Novo destinatário";
  campoDest("documento").readOnly = !!d;
  if (d) {
    const valores = {
      documento: documento(d.documento),
      nome: d.nome,
      indIeDest: String(d.indIeDest),
      ie: d.ie ?? "",
      email: d.email ?? "",
      telefone: d.telefone ?? "",
      cep: d.endereco.cep,
      logradouro: d.endereco.logradouro,
      numero: d.endereco.numero,
      complemento: d.endereco.complemento ?? "",
      bairro: d.endereco.bairro,
      municipio: d.endereco.municipio,
      codigoMunicipio: d.endereco.codigo_municipio,
      uf: d.endereco.uf,
    };
    for (const [k, v] of Object.entries(valores)) campoDest(k).value = v;
    for (const nome of ["cep", "telefone"]) aplicarMascara(campoDest(nome));
  }
  ajustarIe();
  abrirDialogo($("#dlg-destinatario"), {
    erro: $("#erro-destinatario"),
    mapa: CAMPOS_DESTINATARIO,
    salvar: salvarDestinatario,
  });
}

/** Nome do campo nos erros do Rust → campo do formulário (spec 0010, R15). */
const CAMPOS_ENDERECO = {
  CEP: "cep",
  logradouro: "logradouro",
  número: "numero",
  complemento: "complemento",
  bairro: "bairro",
  município: "municipio",
  "código do município (IBGE)": "codigoMunicipio",
  UF: "uf",
};
const CAMPOS_DESTINATARIO = {
  ...CAMPOS_ENDERECO,
  "CPF/CNPJ": "documento",
  nome: "nome",
  indIEDest: "indIeDest",
  IE: "ie",
  "e-mail": "email",
  telefone: "telefone",
};
const CAMPOS_PRODUTO = {
  código: "codigo",
  descrição: "descricao",
  NCM: "ncm",
  unidade: "unidade",
  "preço unitário": "preco",
};

/** IE só com indIEDest 1 (R3). */
function ajustarIe() {
  const comIe = campoDest("indIeDest").value === "1";
  campoDest("ie").disabled = !comIe;
  if (!comIe) campoDest("ie").value = "";
}
campoDest("indIeDest").addEventListener("change", ajustarIe);

async function salvarDestinatario() {
  const texto = (n) => campoDest(n).value.trim();
  const opcional = (n) => texto(n) || null;
  const formulario = {
    documento: texto("documento"),
    nome: texto("nome"),
    indIeDest: Number(campoDest("indIeDest").value),
    ie: opcional("ie"),
    email: opcional("email"),
    telefone: opcional("telefone"),
    logradouro: texto("logradouro"),
    numero: texto("numero"),
    complemento: opcional("complemento"),
    bairro: texto("bairro"),
    codigoMunicipio: texto("codigoMunicipio"),
    municipio: texto("municipio"),
    uf: campoDest("uf").value,
    cep: texto("cep"),
  };
  await chamar("salvar_destinatario", {
    empresaId: emitenteAtual(),
    id: destinatarioEditado?.id ?? null,
    formulario,
  });
  toast(destinatarioEditado ? "Destinatário atualizado." : "Destinatário cadastrado.");
  return carregarDestinatarios;
}

const preencherDest = (nome, valor) => {
  if (valor) campoDest(nome).value = valor;
};

// Enter no CNPJ e no CEP consulta (R13); a consulta automática vem em consultas.js.
campoDest("documento").addEventListener("consultar", () => $("#dest-consultar-cnpj").click());
campoDest("cep").addEventListener("consultar", () => $("#dest-consultar-cep").click());

$("#dest-consultar-cnpj").addEventListener("click", async () => {
  const erro = $("#erro-destinatario");
  erro.hidden = true;
  try {
    const d = await chamar("consultar_cnpj", { cnpj: campoDest("documento").value });
    preencherDest("nome", d.razao_social);
    preencherDest("logradouro", d.logradouro);
    preencherDest("numero", d.numero);
    preencherDest("complemento", d.complemento);
    preencherDest("bairro", d.bairro);
    preencherDest("cep", d.cep);
    preencherDest("municipio", d.municipio_nome);
    preencherDest("codigoMunicipio", d.municipio);
    preencherDest("telefone", d.telefone);
    preencherDest("email", d.email);
    toast("Dados da Receita preenchidos; confira antes de salvar.");
  } catch (e) {
    mostrarErro(erro, `Não foi possível consultar o CNPJ (${e}). Preencha os dados à mão.`);
  }
});

$("#dest-consultar-cep").addEventListener("click", async () => {
  const erro = $("#erro-destinatario");
  erro.hidden = true;
  try {
    const d = await chamar("consultar_cep", { cep: campoDest("cep").value });
    preencherDest("logradouro", d.logradouro);
    preencherDest("bairro", d.bairro);
    preencherDest("municipio", d.municipio_nome);
    preencherDest("codigoMunicipio", d.municipio);
    campoDest("numero").focus();
  } catch (e) {
    mostrarErro(erro, `Não foi possível buscar o CEP (${e}). Preencha o endereço à mão.`);
  }
});

// ================================================================ produtos

let produtos = [];
let produtoEditado = null;
const formProd = $("#form-produto");
const campoProd = (nome) => formProd.elements.namedItem(nome);

$("#mostrar-produtos-desativados").addEventListener("change", () =>
  carregarProdutos().catch((e) => toast(String(e), true)),
);

async function carregarProdutos() {
  const empresaId = emitenteAtual();
  const corpo = $("#lista-produtos");
  if (!empresaId) {
    produtos = [];
    corpo.innerHTML = semEmitente(6);
    return;
  }
  produtos = (
    await invoke("listar_produtos", {
      empresaId,
      termo: "",
      incluirDesativados: $("#mostrar-produtos-desativados").checked,
      pagina: 0,
      porPagina: 100,
    })
  ).itens;
  corpo.innerHTML = produtos.length
    ? produtos
        .map(
          (p, i) => `<tr>
        <td class="dado">${esc(p.codigo)}</td>
        <td>${esc(p.descricao)}${p.ativo ? "" : ` <span class="selo cancelada">Desativado</span>`}</td>
        <td class="dado">${esc(p.ncm)}</td>
        <td>${esc(p.unidade)}</td>
        <td class="num">${esc(decimalE4(p.precoE4))}</td>
        <td>${
          p.ativo
            ? `<button type="button" class="botao pequeno" data-acao="editar" data-i="${i}">Editar</button>
               <button type="button" class="botao pequeno" data-acao="desativar" data-i="${i}">Desativar</button>`
            : `<button type="button" class="botao pequeno" data-acao="reativar" data-i="${i}">Reativar</button>`
        }</td>
      </tr>`,
        )
        .join("")
    : `<tr><td colspan="6" class="vazio">Nenhum produto cadastrado neste emitente.</td></tr>`;
}

$("#lista-produtos").addEventListener("click", async (ev) => {
  const b = ev.target.closest("button[data-acao]");
  if (!b) return;
  const p = produtos[Number(b.dataset.i)];
  try {
    if (b.dataset.acao === "editar") return abrirProduto(p);
    if (b.dataset.acao === "desativar") {
      await chamar("desativar_produto", { id: p.id });
      toast("Produto desativado.");
    } else if (b.dataset.acao === "reativar") {
      await chamar("reativar_produto", { id: p.id });
      toast("Produto reativado.");
    }
    await carregarProdutos();
  } catch (e) {
    toast(String(e), true);
  }
});

$("#novo-produto").addEventListener("click", () => {
  if (!emitenteAtual()) return toast("Escolha um emitente no topo.", true);
  abrirProduto(null);
});

function abrirProduto(p) {
  produtoEditado = p;
  formProd.reset();
  $("#erro-produto").hidden = true;
  $("#titulo-produto").textContent = p ? "Editar produto" : "Novo produto";
  if (p) {
    campoProd("codigo").value = p.codigo;
    campoProd("descricao").value = p.descricao;
    campoProd("ncm").value = p.ncm;
    campoProd("unidade").value = p.unidade;
    campoProd("preco").value = decimalE4(p.precoE4).replace(/\./g, "");
  }
  abrirDialogo($("#dlg-produto"), { erro: $("#erro-produto"), mapa: CAMPOS_PRODUTO, salvar: salvarProduto });
}

async function salvarProduto() {
  const texto = (n) => campoProd(n).value.trim();
  await chamar("salvar_produto", {
    empresaId: emitenteAtual(),
    id: produtoEditado?.id ?? null,
    formulario: {
      codigo: texto("codigo"),
      descricao: texto("descricao"),
      ncm: texto("ncm"),
      unidade: texto("unidade"),
      preco: texto("preco"),
    },
  });
  toast(produtoEditado ? "Produto atualizado." : "Produto cadastrado.");
  return carregarProdutos;
}

// ================================================================ responsável técnico (R1)

const formResp = $("#form-responsavel");
const campoResp = (nome) => formResp.elements.namedItem(nome);

quandoEntrar(carregarResponsavel);

async function carregarResponsavel() {
  const r = await invoke("responsavel_tecnico");
  formResp.reset();
  if (!r) return;
  campoResp("cnpj").value = r.cnpj;
  campoResp("contato").value = r.contato;
  campoResp("email").value = r.email;
  campoResp("fone").value = r.fone;
  campoResp("idCsrt").value = r.idCsrt ?? "";
  $("#resp-csrt-ajuda").textContent = r.temCsrt
    ? "Há um CSRT guardado (cifrado, nunca exibido). Deixe em branco para mantê-lo."
    : "Guardado cifrado; nunca é exibido.";
}

formResp.addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const erro = $("#erro-responsavel");
  erro.hidden = true;
  const texto = (n) => campoResp(n).value.trim();
  try {
    await chamar("salvar_responsavel_tecnico", {
      formulario: {
        cnpj: texto("cnpj"),
        contato: texto("contato"),
        email: texto("email"),
        fone: texto("fone"),
        idCsrt: texto("idCsrt") || null,
        csrt: texto("csrt") || null,
      },
    });
    toast("Responsável técnico salvo.");
    await carregarResponsavel();
  } catch (e) {
    mostrarErro(erro, e);
  }
});
