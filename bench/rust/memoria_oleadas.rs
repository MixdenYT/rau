// Crear y destruir oleadas de objetos con textos y listas dentro.
#[allow(dead_code)]
struct Enemigo {
    x: f64,
    vida: i64,
    nombre: String,
    botin: Vec<i64>,
}

fn main() {
    let mut total: i64 = 0;
    for _ in 0..300 {
        let mut es: Vec<Enemigo> = Vec::new();
        for i in 0..2000i64 {
            es.push(Enemigo { x: i as f64 * 1.0, vida: 100, nombre: format!("orco {}", i % 7), botin: vec![i, i + 1] });
        }
        for e in &es {
            total += e.vida + e.botin[1];
        }
    }
    println!("{}", total);
}
