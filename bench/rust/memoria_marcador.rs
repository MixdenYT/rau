// Textos que se rehacen cada fotograma (un marcador).
fn main() {
    let mut total: i64 = 0;
    for i in 0..1000000i64 {
        let s = format!("Puntos: {} vidas: {}", i, i % 3);
        total += s.chars().count() as i64;
    }
    println!("{}", total);
}
