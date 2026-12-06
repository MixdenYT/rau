// Escáner externo de Rau: convierte la sangría en tokens _salto, _sangria y _desangria,
// con la misma regla que el lexer del lenguaje (pila de niveles; una tabulación avanza al múltiplo de 4).

#include "tree_sitter/parser.h"
#include <stdlib.h>
#include <string.h>

#define MAX_NIVELES 100

enum Token { SALTO, SANGRIA, DESANGRIA };

typedef struct {
  uint16_t niveles[MAX_NIVELES];
  uint8_t cuantos; // niveles abiertos además del 0
} Escaner;

void *tree_sitter_rau_external_scanner_create(void) {
  Escaner *e = calloc(1, sizeof(Escaner));
  return e;
}

void tree_sitter_rau_external_scanner_destroy(void *p) { free(p); }

unsigned tree_sitter_rau_external_scanner_serialize(void *p, char *buffer) {
  Escaner *e = p;
  buffer[0] = (char)e->cuantos;
  memcpy(buffer + 1, e->niveles, e->cuantos * sizeof(uint16_t));
  return 1 + e->cuantos * sizeof(uint16_t);
}

void tree_sitter_rau_external_scanner_deserialize(void *p, const char *buffer, unsigned largo) {
  Escaner *e = p;
  e->cuantos = 0;
  if (largo == 0) return;
  e->cuantos = (uint8_t)buffer[0];
  memcpy(e->niveles, buffer + 1, e->cuantos * sizeof(uint16_t));
}

static uint16_t tope(const Escaner *e) { return e->cuantos ? e->niveles[e->cuantos - 1] : 0; }

static bool cerrar_bloque(Escaner *e, TSLexer *lexer) {
  e->cuantos--; // si aún queda más por cerrar, la siguiente llamada vuelve a medir
  lexer->result_symbol = DESANGRIA;
  return true;
}

bool tree_sitter_rau_external_scanner_scan(void *p, TSLexer *lexer, const bool *validos) {
  Escaner *e = p;

  // En mitad de una línea: solo interesa el salto de línea que termina la sentencia.
  if (lexer->get_column(lexer) != 0) {
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t' || lexer->lookahead == '\r') lexer->advance(lexer, true);
    if (lexer->lookahead == '\n') {
      if (validos[SALTO]) {
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        lexer->result_symbol = SALTO;
        return true;
      }
      // Dentro de paréntesis o tras un comentario: el salto no cuenta, pero hay que medir la línea siguiente.
      lexer->advance(lexer, true);
    } else if (!lexer->eof(lexer)) {
      return false;
    } else if (validos[SALTO]) {
      lexer->result_symbol = SALTO; // el archivo termina sin salto de línea
      return true;
    }
  }

  // Al principio de una línea: compara su sangría con la de los bloques abiertos.
  // Las líneas vacías no cuentan; las de solo comentario las toma el analizador como comentarios.
  uint16_t ancho;
  for (;;) {
    lexer->mark_end(lexer); // los tokens de sangría no ocupan espacio
    ancho = 0;
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t' || lexer->lookahead == '\r') {
      if (lexer->lookahead == ' ') ancho++;
      else if (lexer->lookahead == '\t') ancho += 4 - ancho % 4;
      lexer->advance(lexer, true);
    }
    if (lexer->lookahead != '\n') break;
    lexer->advance(lexer, true);
  }
  if (lexer->lookahead == '#') return false;
  if (lexer->eof(lexer)) ancho = 0;

  if (ancho > tope(e) && validos[SANGRIA] && e->cuantos < MAX_NIVELES) {
    e->niveles[e->cuantos++] = ancho;
    lexer->result_symbol = SANGRIA;
    return true;
  }
  if (ancho < tope(e) && validos[DESANGRIA]) return cerrar_bloque(e, lexer);
  if (lexer->eof(lexer) && validos[SALTO]) {
    lexer->result_symbol = SALTO;
    return true;
  }
  return false;
}
