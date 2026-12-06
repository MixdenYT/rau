// Contar divisores de muchos números (en un solo hilo, como el ejecutable de Rau hoy).
fn divisores(n: i64) -> i64 {
    let mut total = 0;
    let mut d = 1;
    while d * d <= n {
        if n % d == 0 {
            total += 1;
            if d * d != n {
                total += 1;
            }
        }
        d += 1;
    }
    total
}

fn main() {
    let n = 300000usize;
    let mut cuenta: Vec<i64> = Vec::new();
    for _ in 0..n {
        cuenta.push(0);
    }
    for i in 0..n {
        cuenta[i] = divisores(i as i64 + 1);
    }
    let mut mejor = 0;
    for i in 0..n {
        if cuenta[i] > cuenta[mejor] {
            mejor = i;
        }
    }
    println!("{} {}", mejor + 1, cuenta[mejor]);
}
