// Una bandada como en un juego: una estructura con listas en sus campos y un método que las recorre.
struct Bandada {
    xs: Vec<f64>,
    ys: Vec<f64>,
    vx: Vec<f64>,
    vy: Vec<f64>,
}

impl Bandada {
    fn paso(&mut self) {
        let n = self.xs.len();
        for i in 0..n {
            let mut cx = 0.0;
            let mut cy = 0.0;
            let mut vecinos = 0i64;
            for j in 0..n {
                let dx = self.xs[j] - self.xs[i];
                let dy = self.ys[j] - self.ys[i];
                if dx * dx + dy * dy < 2500.0 {
                    cx += dx;
                    cy += dy;
                    vecinos += 1;
                }
            }
            if vecinos > 0 {
                self.vx[i] += cx / vecinos as f64 * 0.01;
                self.vy[i] += cy / vecinos as f64 * 0.01;
            }
            self.xs[i] += self.vx[i];
            self.ys[i] += self.vy[i];
        }
    }
}

fn main() {
    let mut b = Bandada { xs: vec![], ys: vec![], vx: vec![], vy: vec![] };
    let mut g: i64 = 12345;
    for _ in 0..400 {
        g = (g * 1103515245 + 12345) % 2147483648;
        b.xs.push((g % 800) as f64);
        g = (g * 1103515245 + 12345) % 2147483648;
        b.ys.push((g % 600) as f64);
        b.vx.push(0.0);
        b.vy.push(0.0);
    }
    for _ in 0..60 {
        b.paso();
    }
    let mut total = 0.0;
    for &x in &b.xs {
        total += x;
    }
    println!("{}", total.round() as i64);
}
