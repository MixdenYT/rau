//! Cómo se escriben los decimales, igual que `repr` en Python.

/// Como `repr` de Python: `2.0` en vez de `2`, y notación científica (`1e+16`, `1.5e-05`) fuera de [1e-4, 1e16).
pub fn formatear_decimal(x: f64) -> String {
    #[cfg(all(target_arch = "wasm32", feature = "ligero"))]
    return crate::wasm::ligero::decimal_a_texto(x);
    #[cfg(not(all(target_arch = "wasm32", feature = "ligero")))]
    formatear_decimal_rust(x)
}

#[cfg(not(all(target_arch = "wasm32", feature = "ligero")))]
fn formatear_decimal_rust(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.into();
    }
    let a = x.abs();
    if a != 0.0 && !(1e-4..1e16).contains(&a) {
        let cientifico = format!("{x:e}");
        let (mantisa, exp) = cientifico.split_once('e').expect("`{:e}` siempre lleva exponente");
        let exp: i32 = exp.parse().expect("exponente entero");
        return format!("{mantisa}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    if x.fract() == 0.0 { format!("{x:.1}") } else { format!("{x}") }
}
