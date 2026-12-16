// Atualização do app pelas Releases do GitHub (spec 0017). Adaptado do atualizacao.js do Emissor
// de NFS-e. A trava contra operação na SEFAZ em andamento fica no backend (R9): aqui só se mostra a recusa.

import { $, $$, esc, invoke, toast } from "./util.js";
import { confirmar } from "./formularios.js";
import { quandoEntrar } from "./trava.js";

let atualizacao = null; // { versao, notas } da Release mais nova, se houver
let atualizando = false;

function mostrarSituacao(texto) {
  $("#situacao-atualizacao").textContent = texto;
  $("#instalar-atualizacao").hidden = !atualizacao;
}

/** Consulta a Release mais nova. `aoAbrir`: sem internet não é erro, e o build de desenvolvimento não procura. */
async function procurar(aoAbrir) {
  try {
    atualizacao = await invoke("procurar_atualizacao", { aoAbrir });
  } catch (e) {
    if (!aoAbrir) mostrarSituacao(`Não foi possível procurar: ${e}`);
    return;
  }
  if (aoAbrir && !atualizacao) return;
  mostrarSituacao(atualizacao ? `Versão ${atualizacao.versao} disponível.` : "O app está na versão mais nova.");
  if (atualizacao && !$("#aviso-atualizacao")) {
    $("#alertas").insertAdjacentHTML(
      "beforeend",
      `<div class="aviso ok" id="aviso-atualizacao" role="status"><span><strong>Versão ${esc(atualizacao.versao)} disponível.</strong>
        O app fecha, instala e abre de novo.</span>
        <button type="button" class="botao pequeno" data-instalar-atualizacao>Atualizar agora</button></div>`,
    );
  }
}

async function instalar() {
  if (!atualizacao || atualizando) return;
  if (!(await confirmar(`Atualizar para a versão ${atualizacao.versao}? O app fecha, instala e abre de novo.`, { ok: "Atualizar" }))) return;
  atualizando = true;
  const botoes = $$("#instalar-atualizacao, [data-instalar-atualizacao]");
  for (const b of botoes) b.disabled = true;
  mostrarSituacao("Baixando a atualização...");
  const parar = await window.__TAURI__.event.listen("progresso-atualizacao", ({ payload }) => {
    const mb = (n) => (n / 1048576).toFixed(1).replace(".", ",");
    mostrarSituacao(
      payload.total
        ? `Baixando a atualização... ${Math.floor((payload.baixado * 100) / payload.total)}% (${mb(payload.total)} MB)`
        : `Baixando a atualização... ${mb(payload.baixado)} MB`,
    );
  });
  try {
    await invoke("instalar_atualizacao");
    mostrarSituacao("Instalando...");
  } catch (e) {
    mostrarSituacao(String(e));
    toast(String(e), true);
    for (const b of botoes) b.disabled = false;
    atualizando = false;
  } finally {
    parar();
  }
}

quandoEntrar(() => {
  // Em segundo plano: a abertura não espera a rede.
  procurar(true);
});

$("#procurar-atualizacao").addEventListener("click", async (ev) => {
  ev.target.disabled = true;
  mostrarSituacao("Procurando...");
  await procurar(false);
  ev.target.disabled = false;
});
$("#instalar-atualizacao").addEventListener("click", instalar);
$("#alertas").addEventListener("click", (ev) => {
  if (ev.target.closest("[data-instalar-atualizacao]")) instalar();
});
