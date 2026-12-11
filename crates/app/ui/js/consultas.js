// Consulta de CNPJ (BrasilAPI) e de CEP (ViaCEP) nos diálogos de emitente e de destinatário
// (spec 0010, R9 a R12) e busca de CEP pelo nome da rua (spec 0011, R7, R8). Adaptado do
// consultas.js do Emissor de NFS-e. Só o CNPJ, o CEP ou a UF, a cidade e a rua saem do computador;
// o CPF nunca é consultado.

import { $, chamar, mostrarErro, toast } from "./util.js";
import { aplicarMascara, documentoLimpo, erroNoCampo, limparErro, limparErros, soDigitos } from "./formularios.js";
import { ligarCampoMunicipio } from "./componentes.js";

/** Copia para o campo só o que veio na consulta: valor vazio nunca apaga o que já foi digitado. */
export function copiarSeVeio(campo, valor) {
  if (valor !== null && valor !== undefined && String(valor).trim() !== "") {
    campo.value = valor;
    // Sem disparar "change": no CEP, isso faria outra consulta.
    aplicarMascara(campo);
    limparErro(campo);
  }
}

/** Botão em "Consultando…", travado; devolve como voltar ao normal. */
function ocupar(botao) {
  const texto = botao.dataset.texto ?? (botao.dataset.texto = botao.textContent);
  botao.disabled = true;
  botao.textContent = "Consultando…";
  return () => {
    botao.disabled = false;
    botao.textContent = texto;
  };
}

/**
 * CNPJ (R9, R10): ao sair do campo com 14 caracteres e `nome` vazio, consulta sozinho; Enter no
 * campo e o botão consultam sempre. Só a resposta da última consulta vale, e fechar o diálogo
 * descarta a que estiver em curso. A situação diferente de "Ativa" aparece em `faixa`. Devolve a
 * função que reinicia o estado ao abrir o diálogo. A automática não repete o último CNPJ consultado.
 */
export function ligarConsultaCnpj({ dlg, campo, botao, nome, faixa, erro, preencher }) {
  let sequencia = 0;
  let liberar = null;
  let ultimo = "";
  const reiniciar = () => {
    sequencia++;
    ultimo = "";
    liberar?.();
    liberar = null;
    faixa.hidden = true;
  };
  dlg.addEventListener("close", reiniciar);

  async function consultar(automatica) {
    const cnpj = documentoLimpo(campo.value);
    if (cnpj.length !== 14) {
      if (!automatica) {
        const cpf = soDigitos(campo.value).length === 11 && !/[A-Za-z]/.test(campo.value);
        mostrarErro(
          erro,
          cpf
            ? "A consulta é só para CNPJ; com CPF, preencha os dados à mão."
            : "Digite o CNPJ com 14 caracteres para consultar.",
        );
      }
      return;
    }
    if (automatica && cnpj === ultimo) return;
    ultimo = cnpj;
    const minha = ++sequencia;
    liberar?.();
    liberar = ocupar(botao);
    erro.hidden = true;
    try {
      const d = await chamar("consultar_cnpj", { cnpj });
      // Resposta antiga (o CNPJ mudou ou o diálogo fechou): descartada.
      if (minha !== sequencia || documentoLimpo(campo.value) !== cnpj) return;
      preencher(d);
      const situacao = (d.situacao ?? "").trim();
      if (situacao && situacao.toUpperCase() !== "ATIVA") {
        faixa.textContent = `Situação cadastral na Receita: ${situacao.toUpperCase()}`;
        faixa.hidden = false;
      } else {
        faixa.hidden = true;
      }
      toast("Dados da Receita preenchidos; confira antes de salvar.");
    } catch (e) {
      if (minha !== sequencia) return;
      // A automática só avisa, sem bloquear o cadastro nem marcar campo.
      if (automatica) toast("Não foi possível consultar o CNPJ; preencha à mão.");
      else mostrarErro(erro, `Não foi possível consultar o CNPJ (${e}). Preencha os dados à mão.`);
    } finally {
      if (minha === sequencia) {
        liberar?.();
        liberar = null;
      }
    }
  }

  botao.addEventListener("click", () => consultar(false));
  campo.addEventListener("consultar", () => consultar(false));
  campo.addEventListener("change", () => {
    if (!campo.readOnly && !nome.value.trim()) consultar(true);
  });
  return reiniciar;
}

/**
 * CEP (R12): ao sair do campo com 8 dígitos, Enter no campo ou o botão consultam e preenchem o que
 * vier; o foco vai ao Número, ou ao Logradouro quando o CEP é geral da cidade. A automática não
 * repete o último CEP consultado: depois do Enter, o foco que vai ao Número tira o foco do CEP e
 * dispararia outra consulta, que preencheria de novo o que a pessoa já mudou.
 */
export function ligarConsultaCep({ dlg, campo, botao, erro, preencher, numero, logradouro }) {
  let sequencia = 0;
  let liberar = null;
  let ultimo = "";
  dlg.addEventListener("close", () => {
    sequencia++;
    ultimo = "";
    liberar?.();
    liberar = null;
  });

  async function consultar(automatica) {
    const cep = soDigitos(campo.value);
    if (cep.length !== 8) {
      if (!automatica) mostrarErro(erro, "Digite o CEP com 8 dígitos para buscar.");
      return;
    }
    if (automatica && cep === ultimo) return;
    ultimo = cep;
    const minha = ++sequencia;
    liberar?.();
    liberar = ocupar(botao);
    erro.hidden = true;
    try {
      const d = await chamar("consultar_cep", { cep });
      if (minha !== sequencia || soDigitos(campo.value) !== cep) return;
      preencher(d);
      if (d.logradouro) {
        numero.focus();
      } else {
        toast("CEP geral da cidade: preencha logradouro e bairro.");
        logradouro.focus();
      }
    } catch (e) {
      if (minha !== sequencia) return;
      if (automatica) toast("Não foi possível consultar o CEP; preencha o endereço à mão.");
      else mostrarErro(erro, `Não foi possível buscar o CEP (${e}). Preencha o endereço à mão.`);
    } finally {
      if (minha === sequencia) {
        liberar?.();
        liberar = null;
      }
    }
  }

  botao.addEventListener("click", () => consultar(false));
  campo.addEventListener("consultar", () => consultar(false));
  campo.addEventListener("change", () => consultar(true));
}

// ---------------------------------------------------------------- "Não sei o CEP" (spec 0011)

const dlgBuscaCep = $("#dlg-buscar-cep");
const formBuscaCep = $("#form-buscar-cep");
const erroBuscaCep = $("#erro-buscar-cep");
const resultadoBuscaCep = $("#resultado-buscar-cep");
const botaoBuscarCep = $("#buscar-cep-buscar");
const campoBuscaCep = (nome) => formBuscaCep.elements.namedItem(nome);
/** Nome do campo nos erros do Rust → campo do diálogo (R8). */
const CAMPOS_BUSCA_CEP = { UF: "uf", cidade: "municipio", "nome da rua": "rua" };
/** Campo de CEP do diálogo de cadastro que abriu a busca. */
let cepAlvo = null;
/** Só a resposta da última busca vale; fechar o diálogo descarta a que estiver em curso. */
let sequenciaBuscaCep = 0;

const descreverCidade = ligarCampoMunicipio(campoBuscaCep("municipio"), $("#buscar-cep-cidade-nome"), {
  uf: () => campoBuscaCep("uf").value,
});

function liberarBuscaCep() {
  botaoBuscarCep.disabled = false;
  botaoBuscarCep.textContent = "Buscar";
}

dlgBuscaCep.addEventListener("close", () => {
  sequenciaBuscaCep++;
  liberarBuscaCep();
});
$("#fechar-buscar-cep").addEventListener("click", () => dlgBuscaCep.close());

/** A rua escolhida: fecha o diálogo, põe o CEP no cadastro e consulta o CEP, que preenche o endereço. */
function escolherRua(r) {
  dlgBuscaCep.close();
  cepAlvo.value = r.cep;
  aplicarMascara(cepAlvo);
  limparErro(cepAlvo);
  cepAlvo.focus();
  // "consultar" consulta mesmo que seja o último CEP consultado (a automática não repetiria).
  cepAlvo.dispatchEvent(new CustomEvent("consultar"));
}

/** Lista as ruas encontradas (R7, R8). */
function mostrarRuas(ruas) {
  resultadoBuscaCep.replaceChildren();
  if (!ruas.length) {
    const p = document.createElement("p");
    p.className = "vazio";
    p.textContent = "Nenhum CEP encontrado. Confira a cidade e tente menos palavras do nome da rua.";
    resultadoBuscaCep.append(p);
    return;
  }
  if (ruas.length >= 50) {
    const p = document.createElement("p");
    p.className = "ajuda";
    p.textContent = "Mostrando os 50 primeiros: escreva mais do nome da rua para reduzir a lista.";
    resultadoBuscaCep.append(p);
  }
  for (const r of ruas) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "botao item-cep";
    const rua = document.createElement("strong");
    rua.textContent = r.logradouro || "CEP geral da cidade";
    const detalhe = document.createElement("small");
    detalhe.textContent = [
      r.bairro,
      `${r.municipio_nome ?? ""}/${r.uf ?? ""}`,
      `CEP ${r.cep.slice(0, 5)}-${r.cep.slice(5)}`,
    ]
      .filter(Boolean)
      .join(" · ");
    b.append(rua, detalhe);
    b.addEventListener("click", () => escolherRua(r));
    resultadoBuscaCep.append(b);
  }
}

formBuscaCep.addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const minha = ++sequenciaBuscaCep;
  erroBuscaCep.hidden = true;
  limparErros(formBuscaCep);
  botaoBuscarCep.disabled = true;
  botaoBuscarCep.textContent = "Buscando…";
  try {
    const ruas = await chamar("buscar_cep_por_endereco", {
      uf: campoBuscaCep("uf").value,
      municipio: soDigitos(campoBuscaCep("municipio").value),
      logradouro: campoBuscaCep("rua").value,
    });
    if (minha === sequenciaBuscaCep) mostrarRuas(ruas);
  } catch (e) {
    if (minha !== sequenciaBuscaCep) return;
    resultadoBuscaCep.replaceChildren();
    // Pedido recusado pelo Rust: junto do campo; falha da consulta: no aviso, com o diálogo aberto.
    if (!erroNoCampo(e, CAMPOS_BUSCA_CEP, formBuscaCep)) {
      mostrarErro(erroBuscaCep, `Não foi possível buscar o CEP (${e}). Tente de novo.`);
    }
  } finally {
    if (minha === sequenciaBuscaCep) liberarBuscaCep();
  }
});

/**
 * Liga o botão "Não sei o CEP" de um diálogo de cadastro (R7): abre a busca com a UF e o município
 * do formulário; a rua escolhida vai para `cep`.
 */
export function ligarBuscaCep(botao, { cep, municipio, uf }) {
  botao.addEventListener("click", () => {
    cepAlvo = cep;
    formBuscaCep.reset();
    limparErros(formBuscaCep);
    erroBuscaCep.hidden = true;
    resultadoBuscaCep.replaceChildren();
    liberarBuscaCep();
    campoBuscaCep("uf").value = uf.value;
    campoBuscaCep("municipio").value = soDigitos(municipio.value).length === 7 ? soDigitos(municipio.value) : "";
    descreverCidade();
    dlgBuscaCep.showModal();
    campoBuscaCep(campoBuscaCep("municipio").value ? "rua" : "municipio").focus();
  });
}
