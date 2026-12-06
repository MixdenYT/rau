// Objetos pequeños que viven un instante (matemáticas de vectores).
#[derive(Clone, Copy)]
struct V {
    x: f64,
    y: f64,
}

fn sumar(a: V, b: V) -> V {
    V { x: a.x + b.x, y: a.y + b.y }
}

fn escalar(a: V, k: f64) -> V {
    V { x: a.x * k, y: a.y * k }
}

fn main() {
    let mut pos = V { x: 0.0, y: 0.0 };
    let vel = V { x: 1.0, y: 0.5 };
    for _ in 0..5000000 {
        pos = sumar(pos, escalar(vel, 0.016));
    }
    println!("{} {}", pos.x.round() as i64, pos.y.round() as i64);
}
