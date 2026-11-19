// Recorrer una lista de objetos con textos (como los enemigos o los objetos de un juego).
struct P {
    x: f64,
    nombre: String,
}

fn main() {
    let mut ps: Vec<P> = Vec::new();
    for i in 0..2000 {
        ps.push(P { x: i as f64 * 1.0, nombre: "p".to_string() });
    }
    let mut total = 0.0;
    let mut n: &str = "";
    for _ in 0..2000 {
        for p in &ps {
            total += p.x;
            n = &p.nombre;
        }
    }
    println!("{:?} {}", total, n);
}
