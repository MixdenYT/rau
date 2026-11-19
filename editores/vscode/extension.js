// Cliente del servidor de lenguaje de Ara: lanza `ara lsp` y conecta el editor con él.
const { workspace, window } = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let cliente;

function activate() {
  const ruta = workspace.getConfiguration("ara").get("servidor.ruta") || "ara";
  const servidor = { command: ruta, args: ["lsp"] };
  cliente = new LanguageClient(
    "ara",
    "Ara",
    { run: servidor, debug: servidor },
    { documentSelector: [{ scheme: "file", language: "ara" }, { scheme: "untitled", language: "ara" }] },
  );
  cliente.start().catch((e) => {
    window.showErrorMessage(
      `No se pudo iniciar \`${ruta} lsp\`: ${e.message}. Instala Ara o indica su ruta en el ajuste «ara.servidor.ruta».`,
    );
  });
}

function deactivate() {
  return cliente ? cliente.stop() : undefined;
}

module.exports = { activate, deactivate };
