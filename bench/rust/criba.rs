// Criba de Eratóstenes sobre una lista de booleanos, y suma de una lista de enteros.
fn main() {
    let limite: i64 = 5000000;
    let mut es_primo: Vec<bool> = Vec::new();
    for _ in 0..limite + 1 {
        es_primo.push(true);
    }
    es_primo[0] = false;
    es_primo[1] = false;
    let mut i = 2;
    while i * i <= limite {
        if es_primo[i as usize] {
            let mut j = i * i;
            while j <= limite {
                es_primo[j as usize] = false;
                j += i;
            }
        }
        i += 1;
    }
    let mut cuenta = 0;
    for &p in &es_primo {
        if p {
            cuenta += 1;
        }
    }
    println!("{}", cuenta);

    let mut numeros: Vec<i64> = Vec::new();
    for k in 0..1000000 {
        numeros.push(k % 1000);
    }
    let mut suma = 0;
    for &v in &numeros {
        suma += v;
    }
    println!("{}", suma);
}
