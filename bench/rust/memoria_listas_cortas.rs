// Listas pequeñas que viven un instante.
fn main() {
    let mut total: i64 = 0;
    for i in 0..2000000i64 {
        let l = vec![i, i + 1, i + 2];
        total += l[1];
    }
    println!("{}", total);
}
