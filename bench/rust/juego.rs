// Un bucle de juego: métodos pequeños (mover, distancia) llamados en cada vuelta.
struct Bola {
    x: i64,
    y: i64,
    vx: i64,
    vy: i64,
}

fn mover(b: &mut Bola) {
    b.x += b.vx;
    b.y += b.vy;
    if b.x < 0 || b.x > 1000 {
        b.vx = -b.vx;
    }
    if b.y < 0 || b.y > 1000 {
        b.vy = -b.vy;
    }
}

fn dist(a: i64, b: i64) -> i64 {
    if a > b {
        return a - b;
    }
    b - a
}

fn main() {
    let mut bolas: Vec<Bola> = Vec::new();
    for i in 0..100 {
        bolas.push(Bola { x: i * 7 % 1000, y: i * 13 % 1000, vx: i % 5 + 1, vy: i % 3 + 1 });
    }
    let mut total: i64 = 0;
    for _ in 0..20000 {
        for b in bolas.iter_mut() {
            mover(b);
            total += dist(b.x, b.y);
        }
    }
    println!("{}", total);
}
