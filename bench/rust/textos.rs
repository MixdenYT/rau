// Conversión y concatenación de textos.
fn main() {
    let mut s = String::new();
    let mut total: i64 = 0;
    for i in 0..300000i64 {
        s = format!("n{}", i);
        total += i.to_string().parse::<i64>().unwrap();
    }
    println!("{} {}", s, total);
}
