//! Fachada sintáctica de Ara: texto → tokens → árbol de sintaxis (AST).

pub mod ast;
pub mod diagnostico;
pub mod formato;
pub mod lexer;
pub mod modulos;
pub mod parser;

pub use diagnostico::Diagnostico;

/// Atajo: tokeniza y parsea un archivo completo.
pub fn analizar(fuente: &str) -> Result<ast::Programa, Diagnostico> {
    analizar_desde(fuente, 0)
}

/// Como `analizar`, pero con todas las posiciones desplazadas `base` bytes (un archivo dentro de un programa de varios).
pub fn analizar_desde(fuente: &str, base: usize) -> Result<ast::Programa, Diagnostico> {
    let desplazar = |mut d: Diagnostico| { d.span = d.span.start + base..d.span.end + base; d };
    let mut toks = lexer::tokenizar(fuente).map_err(desplazar)?;
    lexer::desplazar_tokens(&mut toks, base);
    parser::parsear(toks)
}
