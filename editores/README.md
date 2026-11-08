# Editores

## Visual Studio Code

`vscode/` es una extensión mínima: errores en vivo, autocompletado y formato (por `ara lsp`, ver más abajo), resaltado de sintaxis (incluye la interpolación `"{x}"`), comentarios con `#`,
cierre automático de paréntesis y comillas y sangría automática tras `:`.

Para probarla sin publicarla, copia la carpeta `vscode` a `~/.vscode/extensions/ara-lang` (en Windows,
`%USERPROFILE%\.vscode\extensions\ara-lang`) y reinicia VS Code. También sirve `code --extensionDevelopmentPath editores/vscode`.

Para generar un `.vsix` instalable: `cd editores/vscode && npx @vscode/vsce package`.

## Errores en vivo y formato (LSP)

`ara lsp` es un servidor de lenguaje por la entrada y salida estándar. Publica los errores de compilación al abrir y al
editar el documento (sin guardar, también los de los módulos que importe, que se buscan junto al archivo) y da formato al
documento entero (`textDocument/formatting`, igual que `ara formato`). También sugiere palabras clave, tipos, funciones integradas y los nombres que define el documento (`textDocument/completion`). También hay «ir a la definición» (`textDocument/definition`) para funciones, estructuras, enumeraciones, constantes, globales, parámetros, variables, `Enum.variante` y campos o métodos. Solo busca en el documento abierto (no entra en los módulos importados) y para `objeto.campo` salta al primer campo o método con ese nombre, sin mirar el tipo de `objeto`.

Cualquier editor con cliente LSP puede usarlo; por ejemplo, en Neovim (0.11+):

```lua
vim.lsp.config('ara', { cmd = { 'ara', 'lsp' }, filetypes = { 'ara' }, root_markers = { '.git' } })
vim.lsp.enable('ara')
vim.filetype.add({ extension = { ara = 'ara' } })
```

o en Helix (`languages.toml`):

```toml
[language-server.ara]
command = "ara"
args = ["lsp"]

[[language]]
name = "ara"
scope = "source.ara"
file-types = ["ara"]
comment-token = "#"
indent = { tab-width = 4, unit = "    " }
language-servers = ["ara"]
```

En VS Code, la extensión de `vscode/` lanza el servidor sola (`extension.js`, con `vscode-languageclient`): ejecuta `npm install`
dentro de `editores/vscode` antes de probarla o empaquetarla, y asegúrate de que `ara` está en el `PATH` (o indica su ruta en el
ajuste `ara.servidor.ruta`). Esta parte no se ha podido probar dentro de un VS Code real; el servidor sí está probado de extremo a extremo.

## Neovim, Helix, Zed y otros: tree-sitter

`tree-sitter-ara/` es una gramática tree-sitter completa (con escáner de sangría y consultas de resaltado). Véase su
[README](tree-sitter-ara/README.md). Está probada con todos los programas de `ejemplos/` y `bench/`.

El archivo `vscode/syntaxes/ara.tmLanguage.json` es una gramática TextMate estándar: otros editores
(Sublime Text, TextMate, Zed, GitHub) pueden usarla tal cual.
