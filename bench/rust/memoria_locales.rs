// Vectores que solo viven dentro de un cálculo.
#[derive(Clone, Copy)]
struct V {
    x: f64,
    y: f64,
}

fn restar(a: V, b: V) -> V {
    V { x: a.x - b.x, y: a.y - b.y }
}

fn main() {
    let objetivo = V { x: 100.0, y: 50.0 };
    let mut pos = V { x: 0.0, y: 0.0 };
    let mut total = 0.0;
    for _ in 0..5000000 {
        let d = restar(objetivo, pos);
        let paso = V { x: d.x * 0.001, y: d.y * 0.001 };
        pos.x += paso.x;
        pos.y += paso.y;
        total += d.x * d.x + d.y * d.y;
    }
    println!("{} {} {}", pos.x.round() as i64, pos.y.round() as i64, (total / 1000000.0).round() as i64);
}
