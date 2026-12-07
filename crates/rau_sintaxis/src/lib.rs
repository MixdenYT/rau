//! Fachada sintáctica de Rau: texto → tokens → árbol de sintaxis (AST).

pub mod ast;
pub mod diagnostico;
pub mod formato;
pub mod lexer;
pub mod modulos;
pub mod parser;
pub mod pistas;

pub use diagnostico::Diagnostico;

/// Atajo: tokeniza y parsea un archivo completo.
pub fn analizar(fuente: &str) -> Result<ast::Programa, Diagnostico> {
    analizar_desde(fuente, 0)
}

/// Como `analizar`, pero con todas las posiciones desplazadas `base` bytes (un archivo dentro de un programa de varios).
pub fn analizar_desde(fuente: &str, base: usize) -> Result<ast::Programa, Diagnostico> {
    // Un error sin nota se lleva la pista que le corresponda (una palabra de otro lenguaje, un `=` por `==`…).
    let con_pista = |mut d: Diagnostico, base_del_error: usize| {
        if d.nota.is_none() {
            d.nota = pistas::pista_de_sintaxis(fuente, d.span.start.saturating_sub(base_del_error), d.span.end.saturating_sub(base_del_error), &d.mensaje);
        }
        d
    };
    let desplazar = |mut d: Diagnostico| { d.span = d.span.start + base..d.span.end + base; d };
    let mut toks = lexer::tokenizar(fuente).map_err(|d| desplazar(con_pista(d, 0)))?;
    lexer::desplazar_tokens(&mut toks, base);
    parser::parsear(toks).map_err(|d| con_pista(d, base))
}
