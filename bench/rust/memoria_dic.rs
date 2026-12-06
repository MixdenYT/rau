// Diccionario de textos a enteros: insertar, leer y quitar.
use std::collections::HashMap;

fn main() {
    let mut d: HashMap<String, i64> = HashMap::new();
    let mut total: i64 = 0;
    for _ in 0..20 {
        for i in 0..20000i64 {
            d.insert(format!("clave{}", i), i);
        }
        for i in 0..20000i64 {
            total += d[&format!("clave{}", i)];
        }
        for i in 0..20000i64 {
            d.remove(&format!("clave{}", i));
        }
    }
    println!("{} {}", total, d.len());
}
