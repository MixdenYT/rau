//! Runtime de Rau: lo que el código generado llama para trabajar con textos, listas, diccionarios y objetos
//! (con conteo de referencias), imprimir y usar la biblioteca estándar.
//!
//! Lo usan los dos backends: el JIT de Cranelift (`rau_interprete`), que llama a estas funciones por su
//! dirección, y los programas compilados a WebAssembly (`rau_wasm`), que las importan de este mismo crate
//! compilado para `wasm32` (ver `wasm.rs`).

pub mod biblioteca;
mod decimal;
mod reserva;
pub mod soporte;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub use decimal::formatear_decimal;

/// Todo lo que enlaza el runtime (el JIT, `rau` y los programas en WebAssembly) reserva memoria con él.
#[global_allocator]
static RESERVADOR: reserva::Reservador = reserva::Reservador;

/// Límite fijo de llamadas anidadas; subirlo cuando haya optimización de llamadas finales.
pub const LIMITE_RECURSION: u32 = 10_000;
