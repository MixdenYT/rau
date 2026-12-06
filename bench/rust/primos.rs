fn es_primo(n: i64) -> bool {
    if n < 2 {
        return false;
    }
    let mut d = 2;
    while d * d <= n {
        if n % d == 0 {
            return false;
        }
        d += 1;
    }
    true
}

fn main() {
    let mut total = 0;
    for n in 0..200000 {
        if es_primo(n) {
            total += 1;
        }
    }
    println!("{}", total);
}
