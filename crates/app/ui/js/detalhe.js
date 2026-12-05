// Detalhe do emitente: certificado ativo, histórico, importação (R7, R8), Status da SEFAZ (R10) e
// série e numeração da NF-e (spec 0003, R2).

import { $, chamar, data, esc, invoke, mostrarErro, toast } from "./util.js";
import { abrirFormulario, carregarEmpresas, celulaCertificado } from "./empresas.js";

/** Detalhe aberto (resposta de `detalhe_empresa`). */
let atual = null;
/** Arquivo escolhido no diálogo do sistema: só o índice e o nome; o caminho fica no Rust. */
let arquivo = null;

document.addEventListener("abrir-empresa", (ev) => abrirDetalhe(ev.detail).catch((e) => toast(String(e), true)));

async function abrirDetalhe(id) {
  atual = await invoke("detalhe_empresa", { id });
  renderizar();
  $("#status-resultado").innerHTML = "";
  await carregarNumeracao();
  if (!$("#dlg-detalhe").open) $("#dlg-detalhe").showModal();
}

function renderizar() {
  const e = atual;
  $("#titulo-detalhe").textContent = e.razao_social;
  $("#detalhe-cnpj").textContent = `CNPJ ${e.cnpj} · IE ${e.ie} · CRT ${e.crt} · ${e.endereco.municipio}/${e.endereco.uf}`;
  const c = e.certificado;
  $("#detalhe-certificado").innerHTML = c
    ? `Ativo: <strong>${esc(c.titular)}</strong>, válido até ${celulaCertificado(c)}`
    : "Nenhum certificado ativo. Importe o certificado A1 (.pfx) da empresa.";
  $("#detalhe-aviso").innerHTML =
    c && c.aviso_vencimento
      ? `<div class="aviso atencao"><span>${
          c.vencido
            ? "O certificado ativo venceu. Importe o certificado novo."
            : `O certificado ativo vence em ${c.dias_para_vencer} dia(s). Providencie a renovação.`
        }</span></div>`
      : "";
  $("#detalhe-historico").innerHTML = e.certificados.length
    ? e.certificados
        .map(
          (h) => `<tr>
            <td>${esc(h.titular)}</td>
            <td>${esc(h.emissor)}</td>
            <td class="dado">${esc(data(h.valido_de))} a ${esc(data(h.valido_ate))}</td>
            <td>${
              h.ativo
                ? `<span class="selo autorizada">Ativo</span>`
                : `<button type="button" class="botao pequeno" data-ativar="${h.id}">Ativar</button>`
            }</td>
          </tr>`,
        )
        .join("")
    : `<tr><td colspan="4" class="vazio">Nenhum certificado importado.</td></tr>`;
  // Sem certificado ativo válido, o status fica indisponível e diz por quê (R10).
  $("#consultar-status").disabled = !podeConsultar();
  $("#status-ajuda").textContent = !c
    ? "Indisponível: importe e ative um certificado A1 para consultar a SEFAZ."
    : c.vencido
      ? "Indisponível: o certificado ativo está vencido. Importe o certificado novo."
      : "Consulta o serviço da SEFAZ-SP (homologação) com o certificado ativo.";
}

function podeConsultar() {
  return !!atual?.certificado && !atual.certificado.vencido;
}

$("#detalhe-historico").addEventListener("click", async (ev) => {
  const b = ev.target.closest("button[data-ativar]");
  if (!b) return;
  try {
    await chamar("ativar_certificado", { empresaId: atual.id, certificadoId: Number(b.dataset.ativar) });
    toast("Certificado ativado.");
    await abrirDetalhe(atual.id);
    await carregarEmpresas();
  } catch (e) {
    toast(String(e), true);
  }
});

$("#detalhe-editar").addEventListener("click", () => {
  $("#dlg-detalhe").close();
  abrirFormulario(atual);
});

$("#detalhe-desativar").addEventListener("click", async () => {
  if (!confirm(`Desativar ${atual.razao_social}? O cadastro continua guardado e pode ser reativado.`)) return;
  try {
    await chamar("desativar_empresa", { id: atual.id });
    $("#dlg-detalhe").close();
    toast("Emitente desativado.");
    await carregarEmpresas();
  } catch (e) {
    toast(String(e), true);
  }
});

// ---------------------------------------------------------------- importar certificado

$("#detalhe-importar").addEventListener("click", () => {
  arquivo = null;
  $("#form-certificado").reset();
  $("#erro-certificado").hidden = true;
  $("#cert-empresa").textContent = `${atual.razao_social} — CNPJ ${atual.cnpj}`;
  $("#dlg-certificado").showModal();
});

$("#escolher-certificado").addEventListener("click", async () => {
  try {
    const escolhido = await invoke("escolher_certificado");
    if (!escolhido) return;
    arquivo = escolhido;
    $("#certificado-arquivo").value = escolhido.nome;
    $("#certificado-senha").focus();
  } catch (e) {
    mostrarErro($("#erro-certificado"), e);
  }
});

$("#form-certificado").addEventListener("submit", async (ev) => {
  if (ev.submitter?.value !== "importar") return;
  ev.preventDefault();
  const erro = $("#erro-certificado");
  erro.hidden = true;
  if (!arquivo) return mostrarErro(erro, "Escolha o arquivo do certificado.");
  const senha = $("#certificado-senha").value;
  try {
    const c = await chamar("importar_certificado", { empresaId: atual.id, arquivo: arquivo.id, senha });
    $("#certificado-senha").value = "";
    $("#dlg-certificado").close();
    toast(`Certificado de ${c.titular} importado (válido até ${data(c.valido_ate)}).`);
    await abrirDetalhe(atual.id);
    await carregarEmpresas();
  } catch (e) {
    mostrarErro(erro, e);
  }
});

// ---------------------------------------------------------------- status da SEFAZ (R10)

$("#consultar-status").addEventListener("click", async () => {
  const botao = $("#consultar-status");
  const saida = $("#status-resultado");
  // Uma consulta por vez: o botão fica travado até a resposta (o Rust também recusa a segunda).
  botao.disabled = true;
  botao.textContent = "Consultando…";
  saida.innerHTML = "";
  try {
    const r = await chamar("status_sefaz", { empresaId: atual.id });
    const classe = r.c_stat === 107 ? "ok" : "atencao";
    saida.innerHTML = `<div class="aviso ${classe}"><span><strong>cStat ${r.c_stat}</strong> — ${esc(r.x_motivo)}${
      r.t_med ? ` · tempo médio ${esc(r.t_med)} s` : ""
    }${r.orientacao ? `<br>${esc(r.orientacao)}` : ""}</span></div>`;
  } catch (e) {
    saida.innerHTML = `<div class="aviso erro" role="alert"><span>${esc(e)}</span></div>`;
  } finally {
    botao.textContent = "Status da SEFAZ";
    botao.disabled = !podeConsultar();
  }
});

// ---------------------------------------------------------------- numeração (spec 0003, R2)

async function carregarNumeracao() {
  $("#erro-numeracao").hidden = true;
  const n = await invoke("numeracao", { empresaId: atual.id });
  $("#numeracao-serie").value = n.serie;
  $("#numeracao-proximo").value = n.proximoNumero;
}

$("#salvar-numeracao").addEventListener("click", async () => {
  const erro = $("#erro-numeracao");
  erro.hidden = true;
  const serie = Number($("#numeracao-serie").value.trim());
  const proximoNumero = Number($("#numeracao-proximo").value.trim());
  if (!Number.isInteger(serie) || !Number.isInteger(proximoNumero)) {
    return mostrarErro(erro, "Série e próximo número são números inteiros.");
  }
  try {
    await chamar("alterar_numeracao", { empresaId: atual.id, serie, proximoNumero });
    toast("Numeração salva.");
    await carregarNumeracao();
  } catch (e) {
    mostrarErro(erro, e);
  }
});
