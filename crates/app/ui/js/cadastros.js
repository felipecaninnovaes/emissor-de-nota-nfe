// Destinatários e produtos do emitente escolhido no topo, e o responsável técnico (spec 0003,
// R1, R3, R4). Desativar não apaga: o cadastro some das escolhas da emissão e pode ser reativado.

import { $, chamar, decimalE4, documento, esc, invoke, mostrarErro, toast } from "./util.js";
import { abrirDialogo, aplicarMascara } from "./formularios.js";
import { copiarSeVeio, ligarBuscaCep, ligarConsultaCep, ligarConsultaCnpj } from "./consultas.js";
import { ligarCampoMunicipio, ligarCampoNcm } from "./componentes.js";
import { crtAtual, emitenteAtual } from "./navegacao.js";
import { ligarImportacao } from "./importacao.js";
import { quandoEntrar } from "./trava.js";

document.addEventListener("emitente", () => {
  listaDestinatarios.doInicio().catch((e) => toast(String(e), true));
  listaProdutos.doInicio().catch((e) => toast(String(e), true));
});

const semEmitente = (colunas) =>
  `<tr><td colspan="${colunas}" class="vazio">Cadastre um emitente em Emitentes e escolha-o no topo.</td></tr>`;

const POR_PAGINA = 25;

/**
 * Lista de uma tela de cadastro com busca e páginas de 25 (spec 0010, R8). Mudar o termo, o
 * emitente ou "Mostrar desativados" volta à primeira página; se a página atual deixar de existir,
 * vai para a última que existe. Os elementos seguem o prefixo: `#busca-<p>`, `#lista-<p>`,
 * `#mostrar-<p>-desativados`, `#paginacao-<p>`, `#<p>-faixa`, `#<p>-anterior` e `#<p>-proxima`.
 */
function listaComBusca({ prefixo, comando, colunas, vazio, desenhar }) {
  const busca = $(`#busca-${prefixo}`);
  const desativados = $(`#mostrar-${prefixo}-desativados`);
  const corpo = $(`#lista-${prefixo}`);
  let pagina = 0;
  let itens = [];
  let sequencia = 0;

  function desenharPaginacao(total) {
    const paginas = Math.ceil(total / POR_PAGINA);
    $(`#paginacao-${prefixo}`).hidden = paginas <= 1;
    const inicio = pagina * POR_PAGINA;
    $(`#${prefixo}-faixa`).textContent =
      `${inicio + 1} a ${Math.min(inicio + POR_PAGINA, total)} de ${total} · página ${pagina + 1} de ${paginas}`;
    $(`#${prefixo}-anterior`).disabled = pagina === 0;
    $(`#${prefixo}-proxima`).disabled = pagina >= paginas - 1;
  }

  async function carregar() {
    const minha = ++sequencia;
    const empresaId = emitenteAtual();
    if (!empresaId) {
      itens = [];
      corpo.innerHTML = semEmitente(colunas);
      desenharPaginacao(0);
      return;
    }
    const termo = busca.value.trim();
    const pedir = () =>
      invoke(comando, { empresaId, termo, incluirDesativados: desativados.checked, pagina, porPagina: POR_PAGINA });
    let resultado = await pedir();
    // A página pode ter sumido (cadastro desativado, busca mais curta): volta para a última que existe.
    if (!resultado.itens.length && pagina > 0) {
      pagina = Math.max(0, Math.ceil(resultado.total / POR_PAGINA) - 1);
      resultado = await pedir();
    }
    // Só a resposta do último pedido aparece (digitação rápida).
    if (minha !== sequencia) return;
    itens = resultado.itens;
    desenharPaginacao(resultado.total);
    corpo.innerHTML = itens.length
      ? desenhar(itens)
      : `<tr><td colspan="${colunas}" class="vazio">${esc(vazio(termo))}</td></tr>`;
  }

  const doInicio = () => {
    pagina = 0;
    return carregar();
  };
  const avisar = (p) => p.catch((e) => toast(String(e), true));
  let espera = null;
  busca.addEventListener("input", () => {
    clearTimeout(espera);
    espera = setTimeout(() => avisar(doInicio()), 200);
  });
  desativados.addEventListener("change", () => avisar(doInicio()));
  $(`#${prefixo}-anterior`).addEventListener("click", () => {
    pagina = Math.max(0, pagina - 1);
    avisar(carregar());
  });
  $(`#${prefixo}-proxima`).addEventListener("click", () => {
    pagina += 1;
    avisar(carregar());
  });
  return { carregar, doInicio, item: (i) => itens[Number(i)] };
}

// ================================================================ destinatários

let destinatarioEditado = null;
/** Quem abriu o diálogo e quer o destinatário salvo (a emissão, spec 0010, R4). */
let aoSalvarDestinatario = null;
const formDest = $("#form-destinatario");
const campoDest = (nome) => formDest.elements.namedItem(nome);

const listaDestinatarios = listaComBusca({
  prefixo: "destinatarios",
  comando: "listar_destinatarios",
  colunas: 4,
  vazio: (termo) => (termo ? "Nenhum destinatário encontrado." : "Nenhum destinatário cadastrado neste emitente."),
  desenhar: (lista) =>
    lista
      .map(
        (d, i) => `<tr>
        <td class="dado">${esc(documento(d.documento))}</td>
        <td>${esc(d.nome)}${d.ativo ? "" : ` <span class="selo cancelada">Desativado</span>`}</td>
        <td>${esc(d.endereco.municipio)}/${esc(d.endereco.uf)}</td>
        <td><div class="acoes-linha">${
          d.ativo
            ? `<button type="button" class="botao pequeno" data-acao="editar" data-i="${i}">Editar</button>
               <button type="button" class="botao pequeno" data-acao="desativar" data-i="${i}">Desativar</button>`
            : `<button type="button" class="botao pequeno" data-acao="reativar" data-i="${i}">Reativar</button>`
        }</div></td>
      </tr>`,
      )
      .join(""),
});
const carregarDestinatarios = listaDestinatarios.carregar;

$("#lista-destinatarios").addEventListener("click", async (ev) => {
  const b = ev.target.closest("button[data-acao]");
  if (!b) return;
  const d = listaDestinatarios.item(b.dataset.i);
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

/** Abre o diálogo de destinatário; `aoSalvar(salvo)` roda depois de salvar (spec 0010, R4). */
export function abrirDestinatario(d, aoSalvar = null) {
  destinatarioEditado = d;
  aoSalvarDestinatario = aoSalvar;
  formDest.reset();
  $("#erro-destinatario").hidden = true;
  $("#titulo-destinatario").textContent = d ? "Editar destinatário" : "Novo destinatário";
  campoDest("documento").readOnly = !!d;
  reiniciarConsultaCnpj();
  $("#dest-municipio-troca").hidden = true;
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
      codigoMunicipio: d.endereco.codigo_municipio,
      uf: d.endereco.uf,
    };
    for (const [k, v] of Object.entries(valores)) campoDest(k).value = v;
    for (const nome of ["cep", "telefone"]) aplicarMascara(campoDest(nome));
  }
  mostrarMunicipioDest(d?.endereco.municipio);
  ajustarUfDest();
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
  "atividade no Simples": "atividadeSimples",
  origem: "origem",
  "CFOP dentro de SP": "cfopInterno",
  "CFOP para fora de SP": "cfopInterestadual",
  CSOSN: "csosn",
  "CST do ICMS": "cstIcms",
  "alíquota interna do ICMS": "aliquotaIcms",
  "redução da base": "reducaoBase",
  "percentual diferido": "percentualDiferido",
  cBenef: "cBenef",
  "CST do IBS/CBS": "cstIbsCbs",
  cClassTrib: "cClassTrib",
  "redução da alíquota do IBS/CBS": "reducaoAliquotaIbsCbs",
  informacoesAdicionais: "informacoesAdicionais",
};


/** IE só com indIEDest 1 (R3). */
function ajustarIe() {
  const comIe = campoDest("indIeDest").value === "1";
  campoDest("ie").disabled = !comIe;
  if (!comIe) campoDest("ie").value = "";
}
campoDest("indIeDest").addEventListener("change", ajustarIe);

/**
 * Destinatário de qualquer UF (spec 0013, R10): a dica da IE é a da UF escolhida, e "Não sei o
 * CEP" (busca por endereço, só de SP) só aparece com SP.
 */
function ajustarUfDest() {
  const sp = campoDest("uf").value === "SP";
  $("#dest-ie-dica").textContent = sp
    ? "IE de SP: 12 dígitos, conferidos pelo dígito verificador."
    : "IE de outra UF: de 2 a 14 dígitos (o app confere só o formato).";
  $("#dest-nao-sei-cep").hidden = !sp;
}
campoDest("uf").addEventListener("change", () => {
  ajustarUfDest();
  $("#dest-municipio-troca").hidden = true;
  descreverMunicipioDest();
});

/** A consulta trouxe a UF: escolhe no select se é uma das 27 (o resto fica como está). */
function preencherUfDest(uf) {
  const sigla = String(uf ?? "").trim().toUpperCase();
  if (![...campoDest("uf").options].some((o) => o.value === sigla)) return;
  campoDest("uf").value = sigla;
  ajustarUfDest();
}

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
    uf: campoDest("uf").value,
    cep: texto("cep"),
  };
  const salvo = await chamar("salvar_destinatario", {
    empresaId: emitenteAtual(),
    id: destinatarioEditado?.id ?? null,
    formulario,
  });
  toast(destinatarioEditado ? "Destinatário atualizado." : "Destinatário cadastrado.");
  const aoSalvar = aoSalvarDestinatario;
  return () => {
    aoSalvar?.(salvo);
    return carregarDestinatarios();
  };
}

// Município pela tabela do IBGE (spec 0011, R3, R5, R6).
const descreverMunicipioDest = ligarCampoMunicipio(campoDest("codigoMunicipio"), $("#dest-municipio-nome"), {
  uf: () => campoDest("uf").value,
  aoMudar: () => ($("#dest-municipio-troca").hidden = true),
});

/** "Nome/UF" do código e, se o nome gravado difere do oficial, a dica da troca ao salvar (R5). */
async function mostrarMunicipioDest(gravado) {
  const m = await descreverMunicipioDest();
  const troca = $("#dest-municipio-troca");
  if (m && gravado && gravado !== m.nome) {
    troca.textContent = `O nome gravado, "${gravado}", será trocado pelo oficial, "${m.nome}", ao salvar.`;
    troca.hidden = false;
  }
}

/** A consulta trouxe o código do município: põe no campo e descreve (R6). */
function preencherMunicipioDest(codigo) {
  if (!codigo) return;
  preencherDest("codigoMunicipio", codigo);
  $("#dest-municipio-troca").hidden = true;
  descreverMunicipioDest();
}

// Consultas de CNPJ e de CEP (spec 0010, R9, R10, R12).
const preencherDest = (nome, valor) => copiarSeVeio(campoDest(nome), valor);

const reiniciarConsultaCnpj = ligarConsultaCnpj({
  dlg: $("#dlg-destinatario"),
  campo: campoDest("documento"),
  botao: $("#dest-consultar-cnpj"),
  nome: campoDest("nome"),
  faixa: $("#situacao-destinatario"),
  erro: $("#erro-destinatario"),
  preencher: (d) => {
    preencherDest("nome", d.razao_social);
    preencherDest("logradouro", d.logradouro);
    preencherDest("numero", d.numero);
    preencherDest("complemento", d.complemento);
    preencherDest("bairro", d.bairro);
    preencherDest("cep", d.cep);
    preencherUfDest(d.uf);
    preencherMunicipioDest(d.municipio);
    preencherDest("telefone", d.telefone);
    preencherDest("email", d.email);
  },
});

ligarConsultaCep({
  dlg: $("#dlg-destinatario"),
  campo: campoDest("cep"),
  botao: $("#dest-consultar-cep"),
  erro: $("#erro-destinatario"),
  numero: campoDest("numero"),
  logradouro: campoDest("logradouro"),
  preencher: (d) => {
    preencherDest("logradouro", d.logradouro);
    preencherDest("bairro", d.bairro);
    preencherUfDest(d.uf);
    preencherMunicipioDest(d.municipio);
  },
});

// "Não sei o CEP" (spec 0011, R7).
ligarBuscaCep($("#dest-nao-sei-cep"), {
  cep: campoDest("cep"),
  municipio: campoDest("codigoMunicipio"),
  uf: campoDest("uf"),
});

// ================================================================ produtos

let produtoEditado = null;
/** Quem abriu o diálogo e quer o produto salvo (a linha da emissão, spec 0010, R6). */
let aoSalvarProduto = null;
const formProd = $("#form-produto");
const campoProd = (nome) => formProd.elements.namedItem(nome);
// NCM pela tabela do Siscomex (spec 0019, R5, R6).
const descreverNcm = ligarCampoNcm(campoProd("ncm"), $("#prod-ncm-descricao"));
/** Os CST do ICMS e do IBS/CBS com o que cada um pede (spec 0013, R7), vindos do Rust. */
let cstsIcms = [];
let cstsIbsCbs = [];

/** Preenche o select com a lista do Rust; `vazio` é a primeira opção (sem escolha), se houver. */
function preencherLista(nome, lista, vazio = null) {
  const campo = campoProd(nome);
  // A lista pode chegar com o diálogo já aberto: o código escolhido continua escolhido.
  const escolhido = campo.value;
  campo.innerHTML =
    (vazio === null ? "" : `<option value="">${esc(vazio)}</option>`) +
    lista.map((a) => `<option value="${esc(a.codigo)}">${esc(a.codigo)} — ${esc(a.texto)}</option>`).join("");
  escolher(nome, escolhido);
}

// Códigos de atividade do Simples (cAtivSN, spec 0012, R3) e as listas da tributação (spec 0013):
// vêm do Rust.
invoke("opcoes_emissao")
  .then((o) => {
    preencherLista("atividadeSimples", o.atividadesSimples);
    const t = o.tributacao;
    cstsIcms = t.cstsIcms;
    cstsIbsCbs = t.cstsIbsCbs;
    preencherLista("origem", t.origens);
    preencherLista("csosn", t.csosns, "Escolha o CSOSN");
    preencherLista("cstIcms", t.cstsIcms, "Escolha o CST");
    preencherLista("cstIbsCbs", t.cstsIbsCbs);
    ajustarTributacao();
  })
  // Sem as listas, os selects ficam com o padrão do HTML, mais o código do produto editado
  // (`escolher`); a falha não impede o cadastro, e o Rust confere o que for enviado.
  .catch(() => {});

/** Escolhe o código no select; se ele não está na lista (lista que não carregou), entra só com o código. */
function escolher(nome, codigo) {
  const campo = campoProd(nome);
  if (![...campo.options].some((o) => o.value === codigo)) campo.add(new Option(codigo, codigo));
  campo.value = codigo;
}

/**
 * Mostra os campos de ICMS do CRT do emitente (CSOSN no Simples, CST no Regime Normal) e, pelo
 * CST escolhido, os campos que ele pede (spec 0013, R7). O que fica escondido é ignorado pelo Rust.
 */
function ajustarTributacao() {
  const normal = crtAtual() === 3;
  for (const el of formProd.querySelectorAll("[data-regime]")) el.hidden = (el.dataset.regime === "normal") !== normal;
  const cst = cstsIcms.find((c) => c.codigo === campoProd("cstIcms").value);
  const rotulos = { obrigatorio: "", opcional: " (opcional)" };
  for (const el of formProd.querySelectorAll("[data-exige]")) {
    const exigencia = cst?.[el.dataset.exige] ?? "naoUsa";
    el.hidden = !normal || exigencia === "naoUsa";
    const rotulo = el.querySelector("label");
    rotulo.textContent = rotulo.textContent.replace(/ \(opcional\)$/, "") + (rotulos[exigencia] ?? "");
  }
  const cbenef = normal && cst?.exigeCbenef;
  $("#prod-cbenef-dica").textContent = cbenef
    ? "Obrigatório com este CST: 8 ou 10 caracteres, ou SEM CBENEF quando não há benefício."
    : "Opcional: 8 ou 10 caracteres, ou SEM CBENEF.";
  const ibs = cstsIbsCbs.find((c) => c.codigo === campoProd("cstIbsCbs").value);
  formProd.querySelector("[data-ibs-reducao]").hidden = !ibs?.exigeReducao;
}
campoProd("cstIcms").addEventListener("change", ajustarTributacao);
campoProd("cstIbsCbs").addEventListener("change", ajustarTributacao);

/** Percentual gravado (décimos de milésimo) no formato do campo; vazio se não há. */
const percentual = (v) => (v === null || v === undefined ? "" : decimalE4(v).replace(/\./g, ""));

const listaProdutos = listaComBusca({
  prefixo: "produtos",
  comando: "listar_produtos",
  colunas: 6,
  vazio: (termo) => (termo ? "Nenhum produto encontrado." : "Nenhum produto cadastrado neste emitente."),
  desenhar: (lista) =>
    lista
      .map(
        (p, i) => `<tr>
        <td class="dado">${esc(p.codigo)}</td>
        <td>${esc(p.descricao)}${p.ativo ? "" : ` <span class="selo cancelada">Desativado</span>`}</td>
        <td class="dado"${p.descricaoNcm ? ` title="${esc(p.descricaoNcm)}"` : ""}>${esc(p.ncm)}</td>
        <td>${esc(p.unidade)}</td>
        <td class="num">${esc(decimalE4(p.precoE4))}</td>
        <td><div class="acoes-linha">${
          p.ativo
            ? `<button type="button" class="botao pequeno" data-acao="editar" data-i="${i}">Editar</button>
               <button type="button" class="botao pequeno" data-acao="copiar" data-i="${i}" aria-label="Copiar o produto ${esc(p.codigo)}">Copiar</button>
               <button type="button" class="botao pequeno" data-acao="desativar" data-i="${i}">Desativar</button>`
            : `<button type="button" class="botao pequeno" data-acao="reativar" data-i="${i}">Reativar</button>`
        }</div></td>
      </tr>`,
      )
      .join(""),
});
const carregarProdutos = listaProdutos.carregar;
// Depois de importar o CSV, a lista mostra os novos sem reabrir o app (spec 0020, R10).
ligarImportacao(() => listaProdutos.doInicio());

$("#lista-produtos").addEventListener("click", async (ev) => {
  const b = ev.target.closest("button[data-acao]");
  if (!b) return;
  const p = listaProdutos.item(b.dataset.i);
  try {
    if (b.dataset.acao === "editar") return abrirProduto(p);
    if (b.dataset.acao === "copiar") return abrirProduto(p, { copia: true });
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

/**
 * Abre o diálogo de produto. Para um produto novo, `descricao` já vem preenchida (o termo digitado
 * na linha da emissão) e `aoSalvar(salvo)` roda depois de salvar (spec 0010, R6). Com `copia`, `p`
 * é o original de um produto novo: tudo preenchido menos o código (spec 0016, R6).
 */
export function abrirProduto(p, { descricao = "", aoSalvar = null, copia = false } = {}) {
  produtoEditado = copia ? null : p;
  aoSalvarProduto = aoSalvar;
  formProd.reset();
  $("#erro-produto").hidden = true;
  $("#titulo-produto").textContent = copia ? `Novo produto (cópia de ${p.codigo})` : p ? "Editar produto" : "Novo produto";
  if (p) {
    campoProd("codigo").value = copia ? "" : p.codigo;
    campoProd("descricao").value = p.descricao;
    campoProd("ncm").value = p.ncm;
    campoProd("unidade").value = p.unidade;
    campoProd("preco").value = decimalE4(p.precoE4).replace(/\./g, "");
    escolher("atividadeSimples", p.atividadeSimples);
    const t = p.tributacao;
    escolher("origem", t.origem);
    campoProd("cfopInterno").value = t.cfopInterno;
    campoProd("cfopInterestadual").value = t.cfopInterestadual;
    // Sem o grupo do regime (o emitente trocou de CRT, R8), o select fica sem escolha.
    escolher("csosn", t.csosn ?? "");
    escolher("cstIcms", t.icmsNormal?.cst ?? "");
    campoProd("aliquotaIcms").value = percentual(t.icmsNormal?.pIcmsE4);
    campoProd("reducaoBase").value = percentual(t.icmsNormal?.pRedBcE4);
    campoProd("percentualDiferido").value = percentual(t.icmsNormal?.pDifE4);
    campoProd("cBenef").value = t.cBenef ?? "";
    escolher("cstIbsCbs", t.cstIbsCbs);
    campoProd("cClassTrib").value = t.cClassTrib;
    campoProd("reducaoAliquotaIbsCbs").value = percentual(t.pRedAliqE4);
    campoProd("informacoesAdicionais").value = p.informacoesAdicionais ?? "";
  } else {
    campoProd("descricao").value = descricao;
    // Produto novo: o CSOSN de hoje (R9); o CST do Regime Normal fica para a pessoa escolher.
    escolher("csosn", "102");
  }
  ajustarTributacao();
  // A descrição do NCM gravado, ou o aviso de fora da tabela; no produto novo, limpa (R6).
  descreverNcm();
  // O retrato do "descartar alterações" é tirado aqui, já com a cópia: só o que mudar depois conta.
  abrirDialogo($("#dlg-produto"), { erro: $("#erro-produto"), mapa: CAMPOS_PRODUTO, salvar: salvarProduto });
  if (copia) campoProd("codigo").focus();
}

async function salvarProduto() {
  const texto = (n) => campoProd(n).value.trim();
  const salvo = await chamar("salvar_produto", {
    empresaId: emitenteAtual(),
    id: produtoEditado?.id ?? null,
    formulario: {
      codigo: texto("codigo"),
      descricao: texto("descricao"),
      ncm: texto("ncm"),
      unidade: texto("unidade"),
      preco: texto("preco"),
      atividadeSimples: campoProd("atividadeSimples").value,
      origem: campoProd("origem").value,
      cfopInterno: texto("cfopInterno"),
      cfopInterestadual: texto("cfopInterestadual"),
      csosn: campoProd("csosn").value,
      cstIcms: campoProd("cstIcms").value,
      aliquotaIcms: texto("aliquotaIcms"),
      reducaoBase: texto("reducaoBase"),
      percentualDiferido: texto("percentualDiferido"),
      cBenef: texto("cBenef"),
      cstIbsCbs: campoProd("cstIbsCbs").value,
      cClassTrib: texto("cClassTrib"),
      reducaoAliquotaIbsCbs: texto("reducaoAliquotaIbsCbs"),
      // Vai como foi digitado: o Rust normaliza e valida (spec 0018, R1).
      informacoesAdicionais: campoProd("informacoesAdicionais").value,
    },
  });
  toast(produtoEditado ? "Produto atualizado." : "Produto cadastrado.");
  const aoSalvar = aoSalvarProduto;
  return () => {
    aoSalvar?.(salvo);
    return carregarProdutos();
  };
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
