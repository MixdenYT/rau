//! Optimizaciones propias sobre la HIR, antes de pasar al motor de ejecución:
//!
//! - **Plegado de constantes:** `2 * 3 + 1` pasa a `7`, `"a" + "b"` a `"ab"`, `no falso` a `verdadero`...
//! - **Código muerto:** `si verdadero` se queda con su rama, `mientras falso` desaparece y lo que
//!   sigue a un `devolver`, `romper` o `continuar` en el mismo bloque se descarta.
//!
//! - **Inlining:** una llamada a una función muy pequeña (sin llamadas, con un único `devolver` de una
//!   expresión corta) se sustituye por el cuerpo de la función, siempre que los argumentos sean variables o
//!   literales: así no hay nada que evaluar de más, de menos ni en otro orden.
//!
//! Solo se pliega lo que no puede fallar: una división entre cero o un desbordamiento se dejan sin
//! tocar para que sigan dando su error en ejecución, con su posición en el código.

use crate::hir::{Arit, Cmp, Expr, Op, Programa, Sent};
use crate::tipos::Tipo;

pub fn optimizar(p: &mut Programa) {
    plegar_funciones(p);
    // Tras sustituir llamadas hay nuevas constantes que plegar (`cuadrado(3)` pasa a `3 * 3` y a `9`).
    if expandir_llamadas(p) {
        plegar_funciones(p);
    }
}

fn plegar_funciones(p: &mut Programa) {
    for f in &mut p.funciones {
        f.cuerpo = bloque(std::mem::take(&mut f.cuerpo));
    }
}

fn bloque(sentencias: Vec<Sent>) -> Vec<Sent> {
    let mut salida = Vec::with_capacity(sentencias.len());
    for s in sentencias {
        match sentencia(s) {
            // Un bloque ya optimizado se mezcla con el de fuera (las variables son de la función entera).
            Sent::Bloque(interior) => salida.extend(interior),
            s => salida.push(s),
        }
        // Nada de lo que viene después puede ejecutarse.
        if matches!(salida.last(), Some(Sent::Devolver(_) | Sent::Romper | Sent::Continuar)) {
            break;
        }
    }
    salida
}

fn sentencia(s: Sent) -> Sent {
    match s {
        Sent::Asignar(r, mut e) => { expr(&mut e); Sent::Asignar(r, e) }
        Sent::AsignarGlobal(i, t, mut e, inicial) => { expr(&mut e); Sent::AsignarGlobal(i, t, e, inicial) }
        Sent::SoltarGlobal(..) | Sent::Romper | Sent::Continuar => s,
        Sent::Expr(mut e) => { expr(&mut e); Sent::Expr(e) }
        Sent::Si(mut c, a, b) => {
            expr(&mut c);
            let (a, b) = (bloque(a), bloque(b));
            match c {
                Expr::Bool(true) => Sent::Bloque(a),
                Expr::Bool(false) => Sent::Bloque(b),
                c => Sent::Si(c, a, b),
            }
        }
        Sent::Mientras(mut c, cuerpo) => {
            expr(&mut c);
            if matches!(c, Expr::Bool(false)) { Sent::Bloque(Vec::new()) } else { Sent::Mientras(c, bloque(cuerpo)) }
        }
        Sent::ParaRango { var, mut desde, mut hasta, cuerpo } => {
            expr(&mut desde);
            expr(&mut hasta);
            Sent::ParaRango { var, desde, hasta, cuerpo: bloque(cuerpo) }
        }
        Sent::ParaLista { var, oculta, cuerpo } => Sent::ParaLista { var, oculta, cuerpo: bloque(cuerpo) },
        Sent::AsignarCampo { mut objeto, indice, tipo, mut valor, pos } => {
            expr(&mut objeto);
            expr(&mut valor);
            Sent::AsignarCampo { objeto, indice, tipo, valor, pos }
        }
        Sent::AsignarIndice { mut lista, mut indice, mut valor, pos } => {
            expr(&mut lista);
            expr(&mut indice);
            expr(&mut valor);
            Sent::AsignarIndice { lista, indice, valor, pos }
        }
        Sent::Bloque(b) => Sent::Bloque(bloque(b)),
        Sent::Devolver(e) => Sent::Devolver(e.map(|mut e| { expr(&mut e); e })),
    }
}

/// Aplica `f` a cada hijo directo de `e`, en el orden de evaluación.
fn hijos(e: &mut Expr, f: &mut impl FnMut(&mut Expr)) {
    match e {
        Expr::Entero(_) | Expr::Decimal(_) | Expr::Texto(_) | Expr::Bool(_) | Expr::Local(_) | Expr::Global(..) => {}
        Expr::Llamar(_, xs) | Expr::Imprimir(xs) | Expr::Lista(xs, _) | Expr::Nueva(_, xs, _) | Expr::Mat(_, xs, _) | Expr::Lib(_, xs, _, _) | Expr::Externa(_, xs, _, _) => {
            xs.iter_mut().for_each(f);
        }
        Expr::Dic(pares, _) => {
            for (k, v) in pares {
                f(k);
                f(v);
            }
        }
        Expr::Indice(a, b, ..) | Expr::Agregar(a, b) | Expr::Extender(a, b) | Expr::Binaria(_, a, b, _) | Expr::Y(a, b) | Expr::O(a, b) => {
            f(a);
            f(b);
        }
        Expr::Largo(a) | Expr::Campo(a, ..) | Expr::ATexto(a) | Expr::Leer(a, _) | Expr::EnumATexto(a, _) | Expr::AEntero(a, ..)
        | Expr::ADecimal(a, ..) | Expr::NegEntero(a, _) | Expr::NegDecimal(a) | Expr::No(a) => f(a),
    }
}

/// Optimiza primero los hijos y después el propio nodo.
fn expr(e: &mut Expr) {
    hijos(e, &mut expr);
    if let Some(nuevo) = plegar(e) {
        *e = nuevo;
    }
}

// ---------- Inlining ----------

/// Nodos máximos del cuerpo de una función para copiarlo en cada llamada.
const MAX_NODOS_INLINING: usize = 12;

/// Las expresiones de la sentencia `s` (y de las que contiene), para recorrerlas con `f`.
fn exprs_de(s: &mut Sent, f: &mut impl FnMut(&mut Expr)) {
    fn bloque(b: &mut [Sent], f: &mut impl FnMut(&mut Expr)) {
        b.iter_mut().for_each(|s| exprs_de(s, f));
    }
    match s {
        Sent::Asignar(_, e) | Sent::AsignarGlobal(_, _, e, _) | Sent::Expr(e) => f(e),
        Sent::Devolver(e) => e.iter_mut().for_each(f),
        Sent::Si(c, a, b) => {
            f(c);
            bloque(a, f);
            bloque(b, f);
        }
        Sent::Mientras(c, cuerpo) => {
            f(c);
            bloque(cuerpo, f);
        }
        Sent::ParaRango { desde, hasta, cuerpo, .. } => {
            f(desde);
            f(hasta);
            bloque(cuerpo, f);
        }
        Sent::ParaLista { cuerpo, .. } | Sent::Bloque(cuerpo) => bloque(cuerpo, f),
        Sent::AsignarCampo { objeto, valor, .. } => {
            f(objeto);
            f(valor);
        }
        Sent::AsignarIndice { lista, indice, valor, .. } => {
            f(lista);
            f(indice);
            f(valor);
        }
        Sent::SoltarGlobal(..) | Sent::Romper | Sent::Continuar => {}
    }
}

/// Número de nodos de `e` si se puede copiar en el sitio de una llamada: solo lee sus `n_params`
/// parámetros y globales, sin llamar a nada ni tener efectos (lo único que puede hacer es fallar,
/// y entonces falla en su propia posición, igual que dentro de la función).
fn nodos_copiables(e: &Expr, n_params: usize) -> Option<usize> {
    let hijos_ok = |xs: &[&Expr]| xs.iter().try_fold(1, |n, x| Some(n + nodos_copiables(x, n_params)?));
    match e {
        Expr::Entero(_) | Expr::Decimal(_) | Expr::Texto(_) | Expr::Bool(_) | Expr::Global(..) => Some(1),
        Expr::Local(i) => ((*i as usize) < n_params).then_some(1),
        Expr::Binaria(_, a, b, _) | Expr::Indice(a, b, ..) | Expr::Y(a, b) | Expr::O(a, b) => hijos_ok(&[a, b]),
        Expr::Mat(_, xs, _) => hijos_ok(&xs.iter().collect::<Vec<_>>()),
        Expr::Largo(a) | Expr::Campo(a, ..) | Expr::AEntero(a, ..) | Expr::ADecimal(a, ..) | Expr::NegEntero(a, _) | Expr::NegDecimal(a) | Expr::No(a) => hijos_ok(&[a]),
        _ => None,
    }
}

/// Un argumento que se puede repetir o mover sin cambiar nada: un literal o una variable local.
fn es_trivial(e: &Expr) -> bool {
    matches!(e, Expr::Entero(_) | Expr::Decimal(_) | Expr::Bool(_) | Expr::Texto(_) | Expr::Local(_))
}

/// Copia de `e` con cada parámetro `i` sustituido por `args[i]`.
fn sustituir(e: &Expr, args: &[Expr]) -> Expr {
    let mut copia = e.clone();
    fn paso(e: &mut Expr, args: &[Expr]) {
        if let Expr::Local(i) = e {
            *e = args[*i as usize].clone();
        } else {
            hijos(e, &mut |h| paso(h, args));
        }
    }
    paso(&mut copia, args);
    copia
}

/// Sustituye las llamadas a funciones pequeñas. Devuelve si cambió algo.
fn expandir_llamadas(p: &mut Programa) -> bool {
    let candidatas: Vec<Option<Expr>> = p
        .funciones
        .iter()
        .enumerate()
        .map(|(i, f)| match f.cuerpo.as_slice() {
            [Sent::Devolver(Some(e))] if i != p.principal && nodos_copiables(e, f.n_params).is_some_and(|n| n <= MAX_NODOS_INLINING) => Some(e.clone()),
            _ => None,
        })
        .collect();
    if candidatas.iter().all(Option::is_none) {
        return false;
    }
    let mut cambio = false;
    fn paso(e: &mut Expr, candidatas: &[Option<Expr>], cambio: &mut bool) {
        hijos(e, &mut |h| paso(h, candidatas, cambio));
        if let Expr::Llamar(i, args) = e {
            if let Some(Some(cuerpo)) = candidatas.get(*i as usize) {
                if args.iter().all(es_trivial) {
                    *e = sustituir(cuerpo, args);
                    *cambio = true;
                }
            }
        }
    }
    for f in &mut p.funciones {
        f.cuerpo.iter_mut().for_each(|s| exprs_de(s, &mut |e| paso(e, &candidatas, &mut cambio)));
    }
    cambio
}

/// El valor de `e` si se puede calcular ya sin que pueda fallar.
fn plegar(e: &Expr) -> Option<Expr> {
    Some(match e {
        Expr::Binaria(op, a, b, _) => match (op, &**a, &**b) {
            (Op::AritEntero(o), Expr::Entero(x), Expr::Entero(y)) => Expr::Entero(arit_entero(*o, *x, *y)?),
            (Op::AritDecimal(o), Expr::Decimal(x), Expr::Decimal(y)) => Expr::Decimal(arit_decimal(*o, *x, *y)?),
            (Op::CmpEntero(c), Expr::Entero(x), Expr::Entero(y)) => Expr::Bool(comparar(*c, x, y)),
            // Con NaN las comparaciones son delicadas: se dejan para ejecución.
            (Op::CmpDecimal(c), Expr::Decimal(x), Expr::Decimal(y)) if !x.is_nan() && !y.is_nan() => Expr::Bool(comparar(*c, x, y)),
            (Op::CmpBooleano(c @ (Cmp::Igual | Cmp::Distinto)), Expr::Bool(x), Expr::Bool(y)) => Expr::Bool(comparar(*c, x, y)),
            (Op::Concatenar, Expr::Texto(x), Expr::Texto(y)) => Expr::Texto(format!("{x}{y}").into()),
            _ => return None,
        },
        Expr::NegEntero(a, _) => match **a {
            Expr::Entero(n) => Expr::Entero(n.checked_neg()?),
            _ => return None,
        },
        Expr::NegDecimal(a) => match **a {
            Expr::Decimal(x) => Expr::Decimal(-x),
            _ => return None,
        },
        Expr::No(a) => match **a {
            Expr::Bool(b) => Expr::Bool(!b),
            _ => return None,
        },
        // Si el lado izquierdo ya decide el resultado, el derecho no se evalúa (igual que en ejecución).
        Expr::Y(a, b) => match **a {
            Expr::Bool(false) => Expr::Bool(false),
            Expr::Bool(true) => (**b).clone(),
            _ => return None,
        },
        Expr::O(a, b) => match **a {
            Expr::Bool(true) => Expr::Bool(true),
            Expr::Bool(false) => (**b).clone(),
            _ => return None,
        },
        Expr::ADecimal(a, Tipo::Entero, _) => match **a {
            Expr::Entero(n) => Expr::Decimal(n as f64),
            _ => return None,
        },
        Expr::ATexto(a) => match &**a {
            Expr::Entero(n) => Expr::Texto(n.to_string().into()),
            Expr::Bool(b) => Expr::Texto(if *b { "verdadero" } else { "falso" }.into()),
            Expr::Texto(_) => (**a).clone(),
            _ => return None,
        },
        _ => return None,
    })
}

fn comparar<T: PartialOrd>(c: Cmp, x: &T, y: &T) -> bool {
    match c {
        Cmp::Igual => x == y,
        Cmp::Distinto => x != y,
        Cmp::Menor => x < y,
        Cmp::MenorIg => x <= y,
        Cmp::Mayor => x > y,
        Cmp::MayorIg => x >= y,
    }
}

/// `None` si la operación falla (desbordamiento o división entre cero): se deja para ejecución.
fn arit_entero(o: Arit, x: i64, y: i64) -> Option<i64> {
    match o {
        Arit::Suma => x.checked_add(y),
        Arit::Resta => x.checked_sub(y),
        Arit::Mult => x.checked_mul(y),
        // Como en Python, el resultado se redondea hacia abajo y el resto lleva el signo del divisor.
        Arit::DivEntera => {
            let q = x.checked_div(y)?;
            Some(if x % y != 0 && ((x < 0) != (y < 0)) { q - 1 } else { q })
        }
        Arit::Modulo => {
            let r = x.checked_rem(y)?;
            Some(if r != 0 && ((r < 0) != (y < 0)) { r + y } else { r })
        }
        Arit::Div => None,
    }
}

fn arit_decimal(o: Arit, x: f64, y: f64) -> Option<f64> {
    match o {
        Arit::Suma => Some(x + y),
        Arit::Resta => Some(x - y),
        Arit::Mult => Some(x * y),
        Arit::Div if y != 0.0 => Some(x / y),
        _ => None,
    }
}
