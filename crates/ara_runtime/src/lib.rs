//! Runtime de Ara: lo que el código generado llama para trabajar con textos, listas, diccionarios y objetos
//! (con conteo de referencias), imprimir y usar la biblioteca estándar.
//!
//! Lo usan los dos backends: el JIT de Cranelift (`ara_interprete`), que llama a estas funciones por su
//! dirección, y los programas compilados a WebAssembly (`ara_wasm`), que las importan de este mismo crate
//! compilado para `wasm32` (ver `wasm.rs`).

pub mod biblioteca;
mod decimal;
pub mod soporte;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub use decimal::formatear_decimal;

/// Límite fijo de llamadas anidadas; subirlo cuando haya optimización de llamadas finales.
pub const LIMITE_RECURSION: u32 = 10_000;
