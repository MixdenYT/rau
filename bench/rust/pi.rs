// Serie de Leibniz: bucle con aritmética decimal.
fn pi(n: i64) -> f64 {
    let mut suma = 0.0;
    let mut signo = 1.0;
    for i in 0..n {
        suma += signo / (2 * i + 1) as f64;
        signo = -signo;
    }
    4.0 * suma
}

fn main() {
    println!("{:?}", pi(5000000));
}
