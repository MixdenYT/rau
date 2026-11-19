fn cuadrado(x: i64) -> i64 {
    x * x
}

fn es_par(n: i64) -> bool {
    n % 2 == 0
}

fn main() {
    let mut total: i64 = 0;
    for i in 0..100000000i64 {
        if es_par(i) {
            total += cuadrado(i % 1000);
        }
    }
    println!("{}", total);
}
