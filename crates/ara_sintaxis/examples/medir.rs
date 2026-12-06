fn main() {
    let fuente = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let veces = 300;
    let t0 = std::time::Instant::now();
    let mut n = 0;
    for _ in 0..veces {
        n += ara_sintaxis::analizar(&fuente).unwrap().funciones.len();
    }
    println!("{} ms por vez ({n})", t0.elapsed().as_secs_f64() / veces as f64 * 1000.0);
}
