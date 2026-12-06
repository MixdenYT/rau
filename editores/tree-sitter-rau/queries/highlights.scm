(comentario) @comment

[
  "const" "global" "importar" "func" "estructura" "enumeracion" "externa" "clase" "extiende" "cuando" "exportar"
  "segun" "caso" "devolver" "si" "sino" "mientras" "para" "en"
  "y" "o" "no"
] @keyword

(romper) @keyword
(continuar) @keyword
(pasar) @keyword

(booleano) @constant.builtin
(entero) @number
(decimal) @number

(texto) @string
(contenido) @string
(escape) @string.escape
(llave_literal) @string.escape
(interpolacion ["}"] @punctuation.special)
(interpolacion "{" @punctuation.special)

(funcion nombre: (identificador) @function)
(llamada funcion: (identificador) @function.call)
(llamada funcion: (acceso campo: (identificador) @function.method.call))
(acceso campo: (identificador) @property)

(estructura nombre: (identificador) @type)
(enumeracion nombre: (identificador) @type)
(clase nombre: (identificador) @type)
(clase base: (identificador) @type)
(externa nombre: (identificador) @type)
(cuando evento: (identificador) @function)
(variante) @constant
(campo nombre: (identificador) @property)
(tipo (identificador) @type)
(tipo ["lista" "diccionario"] @type.builtin)

(constante nombre: (identificador) @constant)
(global nombre: (identificador) @variable)
(parametro nombre: (identificador) @variable.parameter)
(ruta_de_modulo (identificador) @module)

["==" "!=" "<" "<=" ">" ">=" "+" "-" "*" "/" "//" "%" "=" "+=" "-=" "*=" "/=" "->"] @operator
["(" ")" "[" "]" "{" "}"] @punctuation.bracket
["," ":" "."] @punctuation.delimiter
