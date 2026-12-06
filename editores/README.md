# Editores

## Visual Studio Code

`vscode/` es una extensión mínima: errores en vivo, autocompletado y formato (por `rau lsp`, ver más abajo), resaltado de sintaxis (incluye la interpolación `"{x}"`), comentarios con `#`,
cierre automático de paréntesis y comillas y sangría automática tras `:`.

Para probarla sin publicarla, copia la carpeta `vscode` a `~/.vscode/extensions/rau-lang` (en Windows,
`%USERPROFILE%\.vscode\extensions\rau-lang`) y reinicia VS Code. También sirve `code --extensionDevelopmentPath editores/vscode`.

Para generar un `.vsix` instalable: `cd editores/vscode && npx @vscode/vsce package`.

## Errores en vivo y formato (LSP)

`rau lsp` es un servidor de lenguaje por la entrada y salida estándar. Publica los errores de compilación al abrir y al
editar el documento (sin guardar, también los de los módulos que importe, que se buscan junto al archivo) y da formato al
documento entero (`textDocument/formatting`, igual que `rau formato`). También sugiere palabras clave, tipos, funciones integradas y los nombres que define el documento (`textDocument/completion`). También hay «ir a la definición» (`textDocument/definition`) para funciones, estructuras, enumeraciones, constantes, globales, parámetros, variables, `Enum.variante` y campos o métodos. Solo busca en el documento abierto (no entra en los módulos importados) y para `objeto.campo` salta al primer campo o método con ese nombre, sin mirar el tipo de `objeto`.

Cualquier editor con cliente LSP puede usarlo; por ejemplo, en Neovim (0.11+):

```lua
vim.lsp.config('rau', { cmd = { 'rau', 'lsp' }, filetypes = { 'rau' }, root_markers = { '.git' } })
vim.lsp.enable('rau')
vim.filetype.add({ extension = { rau = 'rau' } })
```

o en Helix (`languages.toml`):

```toml
[language-server.rau]
command = "rau"
args = ["lsp"]

[[language]]
name = "rau"
scope = "source.rau"
file-types = ["rau"]
comment-token = "#"
indent = { tab-width = 4, unit = "    " }
language-servers = ["rau"]
```

En VS Code, la extensión de `vscode/` lanza el servidor sola (`extension.js`, con `vscode-languageclient`): ejecuta `npm install`
dentro de `editores/vscode` antes de probarla o empaquetarla, y asegúrate de que `rau` está en el `PATH` (o indica su ruta en el
ajuste `rau.servidor.ruta`). Esta parte no se ha podido probar dentro de un VS Code real; el servidor sí está probado de extremo a extremo.

## Neovim, Helix, Zed y otros: tree-sitter

`tree-sitter-rau/` es una gramática tree-sitter completa (con escáner de sangría y consultas de resaltado). Véase su
[README](tree-sitter-rau/README.md). Está probada con todos los programas de `ejemplos/` y `bench/`.

El archivo `vscode/syntaxes/rau.tmLanguage.json` es una gramática TextMate estándar: otros editores
(Sublime Text, TextMate, Zed, GitHub) pueden usarla tal cual.
