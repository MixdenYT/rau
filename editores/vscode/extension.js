// Cliente del servidor de lenguaje de Rau: lanza `rau lsp` y conecta el editor con él.
const { workspace, window } = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let cliente;

function activate() {
  const ruta = workspace.getConfiguration("rau").get("servidor.ruta") || "rau";
  const servidor = { command: ruta, args: ["lsp"] };
  cliente = new LanguageClient(
    "rau",
    "Rau",
    { run: servidor, debug: servidor },
    { documentSelector: [{ scheme: "file", language: "rau" }, { scheme: "untitled", language: "rau" }] },
  );
  cliente.start().catch((e) => {
    window.showErrorMessage(
      `No se pudo iniciar \`${ruta} lsp\`: ${e.message}. Instala Rau o indica su ruta en el ajuste «rau.servidor.ruta».`,
    );
  });
}

function deactivate() {
  return cliente ? cliente.stop() : undefined;
}

module.exports = { activate, deactivate };
