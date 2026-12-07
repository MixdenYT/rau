// Gramática tree-sitter de Rau. La sangría la resuelve el escáner externo (src/scanner.c).
const sep = (regla, separador) => seq(regla, repeat(seq(separador, regla)));
const lista = (regla) => optional(seq(sep(regla, ','), optional(',')));

module.exports = grammar({
  name: "rau",

  externals: ($) => [$._salto, $._sangria, $._desangria],

  extras: ($) => [$.comentario, /[ \t\r\f]/, /\n/],

  word: ($) => $.identificador,

  rules: {
    programa: ($) => repeat($._elemento),

    _elemento: ($) =>
      choice($.importar, $.constante, $.global, $.enumeracion, $.estructura, $.funcion, $.externa, $.clase, $._sentencia),

    comentario: () => token(/#[^\n]*/),

    // ---------- Nivel superior ----------

    importar: ($) => seq("importar", $.ruta_de_modulo, $._salto),
    ruta_de_modulo: ($) => sep($.identificador, "."),

    constante: ($) => seq("const", field("nombre", $.identificador), optional(seq(":", $.tipo)), "=", $._expresion, $._salto),
    global: ($) => seq("global", field("nombre", $.identificador), optional(seq(":", $.tipo)), "=", $._expresion, $._salto),

    enumeracion: ($) =>
      seq("enumeracion", field("nombre", $.identificador), ":", $._salto, $._sangria, repeat1(seq($.variante, $._salto)), $._desangria),
    variante: ($) => seq($.identificador, optional(seq("(", lista($.parametro), ")"))),

    estructura: ($) =>
      seq("estructura", field("nombre", $.identificador), ":", $._salto, $._sangria, repeat1(choice($.campo, $.funcion)), $._desangria),
    campo: ($) => seq(field("nombre", $.identificador), ":", $.tipo, $._salto),

    // Lo que da el anfitrión de un programa de WebAssembly (docs/JUEGOS.md), o una biblioteca del sistema
    // (`externa "user32.dll" func ...`, docs/NATIVO.md). `externa func f(...):` con cuerpo la implementa el programa.
    externa: ($) =>
      seq(
        "externa",
        choice(
          seq("tipo", field("nombre", $.identificador), optional(seq("extiende", field("base", $.identificador))), $._salto),
          seq(
            optional(field("biblioteca", $.texto)),
            "func", field("nombre", $.nombre_externo), "(", lista($.parametro), ")", optional(seq("->", field("retorno", $.tipo))),
            choice($._salto, $.bloque),
          ),
          seq("propiedad", field("nombre", $.nombre_externo), ":", $.tipo, $._salto),
          seq("evento", field("nombre", $.identificador), "(", lista($.parametro), ")", $._salto),
        ),
      ),
    nombre_externo: ($) => seq($.identificador, optional(seq(".", $.identificador))),

    clase: ($) =>
      seq(
        "clase", field("nombre", $.identificador), optional(seq("extiende", field("base", $.identificador))), ":", $._salto, $._sangria,
        repeat1(choice($.campo_de_clase, $.cuando, $.funcion)), $._desangria,
      ),
    campo_de_clase: ($) => seq(optional("exportar"), field("nombre", $.identificador), optional(seq(":", $.tipo)), "=", $._expresion, $._salto),
    cuando: ($) => seq("cuando", field("evento", $.identificador), "(", lista($._expresion), ")", $.bloque),

    funcion: ($) =>
      seq("func", field("nombre", $.identificador), "(", lista($.parametro), ")", optional(seq("->", field("retorno", $.tipo))), $.bloque),
    parametro: ($) => seq(field("nombre", $.identificador), optional(seq(":", $.tipo))),

    tipo: ($) =>
      choice(
        seq("lista", "[", $.tipo, "]"),
        seq("diccionario", "[", $.tipo, ",", $.tipo, "]"),
        seq($.identificador, optional(seq(".", $.identificador))),
      ),

    // ---------- Sentencias ----------

    bloque: ($) => seq(":", $._salto, $._sangria, repeat1($._sentencia), $._desangria),

    _sentencia: ($) => choice($.si, $.mientras, $.para, $.segun, $._simple),

    _simple: ($) => seq(choice($.declaracion, $.asignacion, $.devolver, $.romper, $.continuar, $.pasar, $.expresion), $._salto),

    declaracion: ($) => seq(field("nombre", $.identificador), ":", $.tipo, "=", $._expresion),
    asignacion: ($) => seq(field("destino", $._expresion), field("operador", choice("=", "+=", "-=", "*=", "/=")), $._expresion),
    devolver: ($) => seq("devolver", optional($._expresion)),
    romper: () => "romper",
    continuar: () => "continuar",
    pasar: () => "pasar",
    expresion: ($) => $._expresion,

    si: ($) => seq("si", $._expresion, $.bloque, repeat($.sino_si), optional($.sino)),
    sino_si: ($) => seq("sino", "si", $._expresion, $.bloque),
    sino: ($) => seq("sino", $.bloque),
    mientras: ($) => seq("mientras", $._expresion, $.bloque),
    para: ($) => seq("para", field("variable", $.identificador), "en", $._expresion, $.bloque),

    segun: ($) => seq("segun", $._expresion, ":", $._salto, $._sangria, repeat1($.caso), optional($.sino), $._desangria),
    caso: ($) => seq("caso", sep($._expresion, ","), $.bloque),

    // ---------- Expresiones ----------

    _expresion: ($) =>
      choice($.binaria, $.unaria, $.llamada, $.acceso, $.indice, $.parentesis, $.lista, $.diccionario, $.texto, $.decimal, $.entero, $.booleano, $.identificador),

    binaria: ($) =>
      choice(
        prec.left(1, seq($._expresion, "o", $._expresion)),
        prec.left(2, seq($._expresion, "y", $._expresion)),
        prec.left(4, seq($._expresion, choice("==", "!=", "<", "<=", ">", ">="), $._expresion)),
        prec.left(4, seq($._expresion, choice("en", seq("no", "en")), $._expresion)),
        prec.left(5, seq($._expresion, choice("+", "-"), $._expresion)),
        prec.left(6, seq($._expresion, choice("*", "/", "//", "%"), $._expresion)),
      ),
    unaria: ($) => choice(prec(3, seq("no", $._expresion)), prec(7, seq("-", $._expresion))),

    llamada: ($) =>
      prec.left(8, seq(field("funcion", choice($.identificador, $.acceso)), "(", lista($._expresion), ")")),
    acceso: ($) => prec.left(8, seq($._expresion, ".", field("campo", $.identificador))),
    indice: ($) => prec.left(8, seq($._expresion, "[", $._expresion, "]")),
    parentesis: ($) => seq("(", $._expresion, ")"),
    lista: ($) => seq("[", lista($._expresion), "]"),
    diccionario: ($) => seq("{", lista(seq($._expresion, ":", $._expresion)), "}"),

    // ---------- Literales ----------

    identificador: () => /[\p{L}_][\p{L}\p{N}_]*/,
    entero: () => /\d[\d_]*/,
    decimal: () => token(choice(/\d[\d_]*\.\d[\d_]*([eE][+-]?\d+)?/, /\d[\d_]*[eE][+-]?\d+/)),
    booleano: () => choice("verdadero", "falso"),

    texto: ($) =>
      choice(
        seq('"', repeat(choice($.escape, $.llave_literal, $.interpolacion, alias(token.immediate(prec(1, /[^"\\{}\n]+/)), $.contenido))), token.immediate('"')),
        seq("'", repeat(choice($.escape, $.llave_literal, $.interpolacion, alias(token.immediate(prec(1, /[^'\\{}\n]+/)), $.contenido))), token.immediate("'")),
      ),
    escape: () => token.immediate(/\\[ntr\\"'0]/),
    llave_literal: () => token.immediate(choice("{{", "}}")),
    interpolacion: ($) => seq(token.immediate("{"), $._expresion, "}"),
  },
});
