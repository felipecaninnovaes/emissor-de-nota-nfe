// Configurações (spec 0009, R9): a pasta raiz das notas. O caminho é escolhido no seletor do
// sistema pelo lado Rust; a interface nunca manda caminho.

import { $, chamar, mostrarErro, toast } from "./util.js";

function mostrar(p) {
  $("#config-pasta").textContent = p.atual;
  $("#config-pasta-padrao").textContent = p.padrao ? "(padrão)" : "";
  $("#config-padrao").disabled = p.padrao;
}

async function carregar() {
  $("#erro-config-pasta").hidden = true;
  mostrar(await chamar("obter_pasta_notas"));
}

document.addEventListener("tela", (ev) => {
  if (ev.detail === "configuracoes") carregar().catch((e) => mostrarErro($("#erro-config-pasta"), e));
});

$("#config-escolher").addEventListener("click", async () => {
  $("#erro-config-pasta").hidden = true;
  try {
    const p = await chamar("escolher_pasta_notas");
    if (!p) return;
    mostrar(p);
    toast("Pasta das notas trocada. Os arquivos já gravados ficam na pasta anterior.");
  } catch (e) {
    mostrarErro($("#erro-config-pasta"), e);
  }
});

$("#config-padrao").addEventListener("click", async () => {
  $("#erro-config-pasta").hidden = true;
  try {
    mostrar(await chamar("voltar_pasta_notas_padrao"));
    toast("A pasta das notas voltou ao padrão. Os arquivos já gravados ficam na pasta anterior.");
  } catch (e) {
    mostrarErro($("#erro-config-pasta"), e);
  }
});

$("#config-abrir").addEventListener("click", async () => {
  $("#erro-config-pasta").hidden = true;
  try {
    await chamar("abrir_pasta_notas");
  } catch (e) {
    mostrarErro($("#erro-config-pasta"), e);
  }
});
