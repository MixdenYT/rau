//! Genera `runtime/unicode_tablas.ara`: las tablas de Unicode que usa el runtime escrito en Ara para `mayusculas`,
//! `minusculas`, `es_letra` y `es_alfanumerico`. Salen de la biblioteca estándar de Rust, así que coinciden con las
//! del runtime de Rust si se genera con el mismo compilador con el que se construye este.
//!
//!     rustc -O herramientas/tablas_unicode.rs -o /tmp/tablas_unicode && /tmp/tablas_unicode > runtime/unicode_tablas.ara
//!
//! Cada número va en 4 letras (6 bits cada una, desde el `0`, saltando la barra invertida), para que las tablas
//! sean textos normales de Ara y se pueda buscar en ellas sin convertirlas antes.

fn numero(n: u32, s: &mut String) {
    for k in (0..4).rev() {
        let v = (n >> (6 * k)) & 63;
        s.push(char::from_u32(if v < 44 { 48 + v } else { 49 + v }).unwrap());
    }
}

fn caracteres() -> impl Iterator<Item = char> {
    (0..=0x10FFFFu32).filter_map(char::from_u32)
}

/// Los tramos `[desde, hasta]` de caracteres que cumplen `f`.
fn tramos(f: impl Fn(char) -> bool) -> String {
    let mut s = String::new();
    let mut abierto: Option<(u32, u32)> = None;
    for c in caracteres().filter(|&c| f(c)) {
        let c = c as u32;
        abierto = match abierto {
            Some((a, b)) if b + 1 == c => Some((a, c)),
            Some((a, b)) => {
                numero(a, &mut s);
                numero(b, &mut s);
                Some((c, c))
            }
            None => Some((c, c)),
        };
    }
    if let Some((a, b)) = abierto {
        numero(a, &mut s);
        numero(b, &mut s);
    }
    s
}

/// Los cambios de caja: las series `desde, hasta, a dónde va el primero, de cuánto en cuánto` (los que van a un
/// solo carácter) y los especiales `carácter, y los hasta tres en que se convierte` (0 si no hay más).
fn cajas(f: impl Fn(char) -> Vec<char>) -> (String, String) {
    let (mut series, mut especiales) = (String::new(), String::new());
    // (desde, hasta, destino del primero, paso; 0 si aún no se sabe)
    let mut abierta: Option<(u32, u32, u32, u32)> = None;
    let cerrar = |a: Option<(u32, u32, u32, u32)>, s: &mut String| {
        if let Some((desde, hasta, destino, paso)) = a {
            for n in [desde, hasta, destino, paso.max(1)] {
                numero(n, s);
            }
        }
    };
    for c in caracteres() {
        let m = f(c);
        if m == [c] {
            continue;
        }
        let c = c as u32;
        if m.len() > 1 {
            numero(c, &mut especiales);
            for k in 0..3 {
                numero(m.get(k).map_or(0, |&x| x as u32), &mut especiales);
            }
            continue;
        }
        let d = m[0] as u32;
        abierta = match abierta {
            Some((desde, hasta, destino, paso))
                if d.wrapping_sub(c) == destino.wrapping_sub(desde) && (paso == 0 && c - hasta <= 2 || paso != 0 && c - hasta == paso) =>
            {
                Some((desde, c, destino, c - hasta))
            }
            otra => {
                cerrar(otra, &mut series);
                Some((c, c, d, 0))
            }
        };
    }
    cerrar(abierta, &mut series);
    (series, especiales)
}

fn main() {
    let acaba_en_sigma_final = |antes: char, c: char| format!("{antes}{c}Σ").to_lowercase().ends_with('ς');
    let con_caja = |c: char| acaba_en_sigma_final('1', c);
    let (mayusculas, mayusculas_especiales) = cajas(|c| c.to_uppercase().collect());
    let (minusculas, minusculas_especiales) = cajas(|c| c.to_lowercase().collect());
    println!("# Generado por `herramientas/tablas_unicode.rs` (no tocar a mano): las tablas de Unicode de la biblioteca de Rust.");
    println!("# Cada número va en 4 letras; `unicode.ara` dice cómo se leen.");
    let tablas = [
        ("tabla_letras", "Tramos de caracteres que son letras", tramos(char::is_alphabetic)),
        ("tabla_alfanumericos", "Tramos de letras y números", tramos(char::is_alphanumeric)),
        ("tabla_con_caja", "Tramos de caracteres con mayúscula o minúscula (y que no se ignoran)", tramos(con_caja)),
        ("tabla_ignorables", "Tramos de caracteres que se ignoran al mirar si una sigma acaba una palabra", tramos(|c| acaba_en_sigma_final('a', c) && !con_caja(c))),
        ("tabla_mayusculas", "Series de caracteres que pasan a mayúscula sumándoles lo mismo", mayusculas),
        ("tabla_mayusculas_especiales", "Los que pasan a mayúscula como varios caracteres", mayusculas_especiales),
        ("tabla_minusculas", "Series de caracteres que pasan a minúscula sumándoles lo mismo", minusculas),
        ("tabla_minusculas_especiales", "Los que pasan a minúscula como varios caracteres", minusculas_especiales),
    ];
    for (nombre, que, datos) in tablas {
        println!("\n# {que}.\nfunc {nombre}() -> entero:\n    devolver dato(\"{datos}\")");
    }
}
