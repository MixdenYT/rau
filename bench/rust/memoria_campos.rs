// Un bucle de juego que lee campos (textos, listas) de los objetos de una lista, prestados.
struct Enemigo {
    nombre: String,
    vida: i64,
    pos: Vec<i64>,
}

fn main() {
    let mut enemigos = Vec::new();
    for i in 0..500i64 {
        enemigos.push(Enemigo { nombre: format!("e{}", i % 7), vida: i % 50, pos: vec![i, i * 2] });
    }
    let mut total: i64 = 0;
    let mut largos: i64 = 0;
    for _ in 0..4000 {
        for i in 0..enemigos.len() {
            let e = &enemigos[i];
            let n = &e.nombre;
            let p = &e.pos;
            if e.vida > 10 {
                total += p[0] + p[1];
            }
            largos += n.chars().count() as i64;
        }
    }
    println!("{} {}", total, largos);
}
