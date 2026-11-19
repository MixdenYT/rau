# tree-sitter-ara

Gramática [tree-sitter](https://tree-sitter.github.io) del lenguaje Ara, para resaltado y navegación en Neovim, Helix, Zed y Emacs.

- `grammar.js`: la gramática. Acepta un poco más que Ara (por ejemplo, cualquier expresión como destino de una asignación o comparaciones encadenadas): los errores de verdad los da el compilador.
- `src/scanner.c`: escáner externo que convierte la sangría en tokens, con la misma regla que el lexer de Ara (pila de niveles, tabulación al múltiplo de 4, líneas vacías y de comentario sin efecto).
- `queries/highlights.scm`: capturas de resaltado con los nombres estándar (`@keyword`, `@function.call`, `@string`...).
- `test/corpus/`: pruebas de la forma de los árboles.
- `src/parser.c` y los demás archivos de `src/` están generados (`npx tree-sitter generate`) y se guardan en el repositorio, como es costumbre.

```bash
npm install
npx tree-sitter generate
npx tree-sitter test
npx tree-sitter parse ../../ejemplos/estructuras.ara
```

La integración continua comprueba que todos los programas de `ejemplos/` y `bench/` se analizan sin errores y que el parser generado está al día.
Los nodos de la gramática llevan nombre en español (`funcion`, `bloque`, `si`, `llamada`...).

Todavía no hay enlaces para Node ni para Rust (`bindings/`): se generan con `tree-sitter init` cuando se publique el paquete.
