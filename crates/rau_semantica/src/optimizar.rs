//! Optimizaciones propias sobre la HIR, antes de pasar al motor de ejecución:
//!
//! - **Plegado de constantes:** `2 * 3 + 1` pasa a `7`, `"a" + "b"` a `"ab"`, `no falso` a `verdadero`...
//! - **Código muerto:** `si verdadero` se queda con su rama, `mientras falso` desaparece y lo que
//!   sigue a un `devolver`, `romper` o `continuar` en el mismo bloque se descarta.
//!
//! - **Inlining:** una llamada a una función muy pequeña (sin llamadas, con un único `devolver` de una
//!   expresión corta) se sustituye por el cuerpo de la función, siempre que los argumentos sean variables o
//!   literales: así no hay nada que evaluar de más, de menos ni en otro orden. Si la llamada es todo el valor de
//!   una sentencia (`v = f(a, g())`), los demás argumentos se guardan antes en variables, en su orden.
//!
//! - **Objetos que no salen de su función:** una variable que se crea con `Estructura(…)` y solo se usa como
//!   `variable.campo` no necesita un objeto: cada campo pasa a ser una variable más y no se reserva memoria.
//!
//! Solo se pliega lo que no puede fallar: una división entre cero o un desbordamiento se dejan sin
//! tocar para que sigan dando su error en ejecución, con su posición en el código.

use crate::hir::{Arit, Cmp, Estructura, Expr, Op, Programa, Sent};
use crate::tipos::Tipo;

pub fn optimizar(p: &mut Programa) {
    plegar_funciones(p);
    // Tras sustituir llamadas hay nuevas constantes que plegar (`cuadrado(3)` pasa a `3 * 3` y a `9`), y
    // `d = restar(a, b)` ya es `d = Vector(…)`, que quizá no necesite un objeto.
    if expandir_llamadas(p) {
        plegar_funciones(p);
    }
    if desarmar_objetos(p) {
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
        Sent::Paralelo { var, mut desde, mut hasta, cuerpo, escritas, leidas } => {
            expr(&mut desde);
            expr(&mut hasta);
            Sent::Paralelo { var, desde, hasta, cuerpo: bloque(cuerpo), escritas, leidas }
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

/// Nodos máximos del cuerpo de una función para copiarlo en cada llamada (cabe la suma de dos vectores de 3 campos).
const MAX_NODOS_INLINING: usize = 16;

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
        Sent::ParaRango { desde, hasta, cuerpo, .. } | Sent::Paralelo { desde, hasta, cuerpo, .. } => {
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
        Expr::Mat(_, xs, _) | Expr::Nueva(_, xs, _) => hijos_ok(&xs.iter().collect::<Vec<_>>()),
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
    let params: Vec<Vec<Tipo>> = p.funciones.iter().map(|f| f.tipos_locales[..f.n_params].to_vec()).collect();
    for f in &mut p.funciones {
        f.cuerpo.iter_mut().for_each(|s| exprs_de(s, &mut |e| paso(e, &candidatas, &mut cambio)));
        llamadas_raiz(&mut f.cuerpo, &candidatas, &params, &mut f.tipos_locales, &mut cambio);
    }
    cambio
}

/// Una llamada que es todo el valor de una sentencia (o lo primero que se evalúa de él: `llamada_raiz`) evalúa
/// sus argumentos, en orden, antes que nada más de la sentencia. Así que los que no son triviales se pueden
/// guardar antes en variables nuevas (se añaden a `tipos`) y sustituir la llamada como las demás. En
/// `objeto.campo = f(…)` solo si `objeto` es una variable local: los argumentos no pueden cambiarla.
fn llamadas_raiz(b: &mut [Sent], candidatas: &[Option<Expr>], params: &[Vec<Tipo>], tipos: &mut Vec<Tipo>, cambio: &mut bool) {
    for s in b {
        let valor = match s {
            Sent::Asignar(_, e) | Sent::Devolver(Some(e)) | Sent::AsignarCampo { objeto: Expr::Local(_), valor: e, .. } => Some(e),
            _ => None,
        };
        let mut previas = Vec::new();
        if let Some(e) = valor.and_then(llamada_raiz) {
            if let Expr::Llamar(i, args) = e {
                if let Some(Some(cuerpo)) = candidatas.get(*i as usize) {
                    for (a, t) in args.iter_mut().zip(&params[*i as usize]) {
                        if !es_trivial(a) {
                            let var = tipos.len() as u32;
                            tipos.push(*t);
                            previas.push(Sent::Asignar(var, std::mem::replace(a, Expr::Local(var))));
                        }
                    }
                    let nuevo = sustituir(cuerpo, args);
                    *e = nuevo;
                    *cambio = true;
                }
            }
        }
        if !previas.is_empty() {
            previas.push(std::mem::replace(s, Sent::Romper));
            *s = Sent::Bloque(previas);
        }
        // También las llamadas que han quedado en las variables de los argumentos (`f(a, g(h()))`).
        anidados(s).for_each(|x| llamadas_raiz(x, candidatas, params, tipos, cambio));
    }
}

/// La llamada que se evalúa antes que nada más del valor `e` de una sentencia: `e` mismo, o dentro de una operación
/// binaria, la de su lado izquierdo; o la del derecho si el izquierdo es trivial (leerlo antes o después da igual).
fn llamada_raiz(e: &mut Expr) -> Option<&mut Expr> {
    if matches!(e, Expr::Llamar(..)) {
        return Some(e);
    }
    match e {
        Expr::Binaria(_, a, b, _) => {
            if es_trivial(a) {
                llamada_raiz(b)
            } else {
                llamada_raiz(a)
            }
        }
        _ => None,
    }
}

// ---------- Objetos que no salen de su función ----------

/// Cómo aparece una variable local: creada con `Estructura(…)`, como `variable.campo` o de cualquier otra forma
/// (pasada a una función, guardada, devuelta, comparada, impresa, asignada con otra cosa...).
enum Uso {
    Crear,
    Campo,
    Otro,
    /// Una lista literal `[a, b…]` de tantos elementos.
    CrearLista(usize),
    /// `variable[k]` (leer o asignar) con k constante: como un campo.
    Indice(i64),
}

impl Expr {
    fn es_lista_vacia(&self) -> bool {
        matches!(self, Expr::Lista(xs, _) if xs.is_empty())
    }
}

/// ¿Es `e` `variable[k]` con k constante? Devuelve la variable y k.
fn indice_fijo(e: &Expr) -> Option<(u32, i64)> {
    match e {
        Expr::Indice(x, i, ..) => match (&**x, &**i) {
            (Expr::Local(r), Expr::Entero(k)) => Some((*r, *k)),
            _ => None,
        },
        _ => None,
    }
}

/// La posición del elemento `k` de una lista de `n` (k negativo cuenta desde el final).
fn posicion_fija(k: i64, n: usize) -> u32 {
    if k < 0 { (k + n as i64) as u32 } else { k as u32 }
}

fn usos_expr(e: &mut Expr, f: &mut impl FnMut(u32, Uso)) {
    match e {
        Expr::Local(r) => f(*r, Uso::Otro),
        Expr::Campo(x, ..) if matches!(**x, Expr::Local(_)) => {
            if let Expr::Local(r) = **x {
                f(r, Uso::Campo);
            }
        }
        _ if indice_fijo(e).is_some() => {
            let (r, k) = indice_fijo(e).unwrap_or_default();
            f(r, Uso::Indice(k));
        }
        _ => hijos(e, &mut |h| usos_expr(h, f)),
    }
}

/// Avisa a `f` de cada uso de una variable local en las sentencias de `b` y en lo que contienen.
fn usos(b: &mut [Sent], f: &mut impl FnMut(u32, Uso)) {
    for s in b {
        match s {
            Sent::Asignar(r, e) => {
                f(
                    *r,
                    match e {
                        Expr::Nueva(..) => Uso::Crear,
                        Expr::Lista(xs, _) if !xs.is_empty() => Uso::CrearLista(xs.len()),
                        _ => Uso::Otro,
                    },
                );
                usos_expr(e, f);
            }
            Sent::AsignarCampo { objeto, valor, .. } => {
                match objeto {
                    Expr::Local(r) => f(*r, Uso::Campo),
                    o => usos_expr(o, f),
                }
                usos_expr(valor, f);
            }
            Sent::ParaRango { var, desde, hasta, cuerpo } | Sent::Paralelo { var, desde, hasta, cuerpo, .. } => {
                f(*var, Uso::Otro);
                usos_expr(desde, f);
                usos_expr(hasta, f);
                usos(cuerpo, f);
            }
            Sent::ParaLista { var, oculta, cuerpo } => {
                f(*var, Uso::Otro);
                f(*oculta, Uso::Otro);
                usos(cuerpo, f);
            }
            Sent::Si(c, a, b) => {
                usos_expr(c, f);
                usos(a, f);
                usos(b, f);
            }
            Sent::Mientras(c, cuerpo) => {
                usos_expr(c, f);
                usos(cuerpo, f);
            }
            Sent::Bloque(b) => usos(b, f),
            Sent::AsignarGlobal(_, _, e, _) | Sent::Expr(e) => usos_expr(e, f),
            Sent::Devolver(e) => e.iter_mut().for_each(|e| usos_expr(e, f)),
            Sent::AsignarIndice { lista: Expr::Local(r), indice: Expr::Entero(k), valor, .. } => {
                f(*r, Uso::Indice(*k));
                usos_expr(valor, f);
            }
            Sent::AsignarIndice { lista, indice, valor, .. } => {
                usos_expr(lista, f);
                usos_expr(indice, f);
                usos_expr(valor, f);
            }
            Sent::SoltarGlobal(..) | Sent::Romper | Sent::Continuar => {}
        }
    }
}

/// Los bloques de sentencias que `s` contiene directamente.
fn anidados(s: &mut Sent) -> impl Iterator<Item = &mut Vec<Sent>> {
    let (a, b) = match s {
        Sent::Si(_, a, b) => (Some(a), Some(b)),
        Sent::Mientras(_, a) | Sent::ParaRango { cuerpo: a, .. } | Sent::Paralelo { cuerpo: a, .. } | Sent::ParaLista { cuerpo: a, .. } | Sent::Bloque(a) => {
            (Some(a), None)
        }
        _ => (None, None),
    };
    a.into_iter().chain(b)
}

/// Por cada variable, busca la primera vez que se crea (`variable = Estructura(…)`) y cuenta en `tras` sus usos en
/// lo que queda de ese bloque (`None` mientras no se haya visto crear).
fn usos_tras_crear(b: &mut [Sent], tras: &mut [Option<usize>]) {
    for k in 0..b.len() {
        let (hasta, resto) = b.split_at_mut(k + 1);
        if let Sent::Asignar(r, Expr::Nueva(..)) | Sent::Asignar(r, Expr::Lista(..)) = hasta[k] {
            if matches!(&hasta[k], Sent::Asignar(_, Expr::Lista(xs, _)) if xs.is_empty()) {
                anidados(&mut hasta[k]).for_each(|x| usos_tras_crear(x, tras));
                continue;
            }
            if tras[r as usize].is_none() {
                let mut n = 0;
                usos(resto, &mut |x, _| n += (x == r) as usize);
                tras[r as usize] = Some(n);
            }
        }
        anidados(&mut hasta[k]).for_each(|x| usos_tras_crear(x, tras));
    }
}

/// ¿Lee `e` algún campo (o elemento, si la lista tiene `n`) de la variable `r` anterior al campo `limite`?
fn lee_campo_anterior(e: &mut Expr, r: u32, limite: u32, n: usize) -> bool {
    if let Expr::Campo(x, indice, ..) = e {
        if matches!(**x, Expr::Local(l) if l == r) {
            return *indice < limite;
        }
    }
    if let Some((l, k)) = indice_fijo(e) {
        if l == r {
            return posicion_fija(k, n) < limite;
        }
    }
    let mut lee = false;
    hijos(e, &mut |h| lee |= lee_campo_anterior(h, r, limite, n));
    lee
}

/// Cambia `v = Estructura(a, b)` por `v0 = a; v1 = b` y `v.campo = x` por `vN = x`, para las variables de `base`
/// (la primera de las variables nuevas de cada una, que se añaden a `tipos`).
fn repartir_en_variables(b: &mut [Sent], base: &mut [Option<u32>], apta: &[bool], tipos: &mut Vec<Tipo>, estructuras: &[Estructura], largos: &[usize]) {
    for s in b {
        match s {
            Sent::Asignar(r, e @ (Expr::Nueva(..) | Expr::Lista(..))) if apta[*r as usize] && !e.es_lista_vacia() => {
                let r = *r;
                let (de_campos, valores): (Vec<Tipo>, &mut Vec<Expr>) = match e {
                    Expr::Nueva(indice, valores, _) => (estructuras[*indice as usize].campos.iter().map(|(_, t)| *t).collect(), valores),
                    Expr::Lista(valores, tipo) => (vec![tipo.elemento().expect("una lista"); valores.len()], valores),
                    _ => unreachable!(),
                };
                let n = largos[r as usize];
                let nuevas = |tipos: &mut Vec<Tipo>| {
                    tipos.extend(&de_campos);
                    (tipos.len() - de_campos.len()) as u32
                };
                let primera = *base[r as usize].get_or_insert_with(|| nuevas(tipos));
                // `v = V(v.y, v.x)`: un valor lee un campo que ya se habría cambiado. Entonces se calculan todos
                // antes, en variables aparte.
                let cruzado = valores.iter_mut().enumerate().any(|(i, v)| lee_campo_anterior(v, r, i as u32, n));
                let destino = if cruzado { nuevas(tipos) } else { primera };
                let mut partes: Vec<Sent> = std::mem::take(valores).into_iter().enumerate().map(|(i, v)| Sent::Asignar(destino + i as u32, v)).collect();
                if cruzado {
                    partes.extend((0..de_campos.len() as u32).map(|i| Sent::Asignar(primera + i, Expr::Local(destino + i))));
                }
                *s = Sent::Bloque(partes);
            }
            Sent::AsignarCampo { objeto: Expr::Local(r), indice, valor, .. } if base[*r as usize].is_some() => {
                let destino = base[*r as usize].unwrap_or_default() + *indice;
                *s = Sent::Asignar(destino, std::mem::replace(valor, Expr::Bool(false)));
            }
            Sent::AsignarIndice { lista: Expr::Local(r), indice: Expr::Entero(k), valor, .. } if base[*r as usize].is_some() => {
                let destino = base[*r as usize].unwrap_or_default() + posicion_fija(*k, largos[*r as usize]);
                *s = Sent::Asignar(destino, std::mem::replace(valor, Expr::Bool(false)));
            }
            _ => anidados(s).for_each(|x| repartir_en_variables(x, base, apta, tipos, estructuras, largos)),
        }
    }
}

fn campos_a_variables(e: &mut Expr, base: &[Option<u32>], largos: &[usize]) {
    if let Expr::Campo(x, indice, ..) = e {
        if let Expr::Local(r) = **x {
            if let Some(primera) = base[r as usize] {
                *e = Expr::Local(primera + *indice);
                return;
            }
        }
    }
    if let Some((r, k)) = indice_fijo(e) {
        if let Some(primera) = base[r as usize] {
            *e = Expr::Local(primera + posicion_fija(k, largos[r as usize]));
            return;
        }
    }
    hijos(e, &mut |h| campos_a_variables(h, base, largos));
}

/// Quita los objetos que no salen de su función. Una variable sirve si:
///
/// - solo recibe objetos recién creados con `Estructura(…)` (tampoco es un parámetro);
/// - todos sus demás usos son `variable.campo` (leer o asignar): nadie más puede tener el objeto;
/// - todo eso está después de la primera vez que se crea, en su mismo bloque (o dentro de él): así siempre tiene
///   valor cuando se usa y no se pierde el error de «esta variable todavía no tiene valor».
///
/// Devuelve si cambió algo.
fn desarmar_objetos(p: &mut Programa) -> bool {
    let mut cambio = false;
    for f in &mut p.funciones {
        let n = f.tipos_locales.len();
        let (mut creada, mut campos, mut otro) = (vec![0usize; n], vec![0usize; n], vec![false; n]);
        // De las listas: su largo (el de todas las veces que se crea; `None` si ninguna, 0 si no es siempre el
        // mismo) y el menor y el mayor de los k de `variable[k]`.
        let (mut largo, mut k_menor, mut k_mayor) = (vec![None::<usize>; n], vec![0i64; n], vec![0i64; n]);
        usos(&mut f.cuerpo, &mut |r, uso| {
            let r = r as usize;
            match uso {
                Uso::Crear => creada[r] += 1,
                Uso::Campo => campos[r] += 1,
                Uso::Otro => otro[r] = true,
                Uso::CrearLista(m) => {
                    creada[r] += 1;
                    largo[r] = Some(if largo[r].is_none_or(|x| x == m) { m } else { 0 });
                }
                Uso::Indice(k) => {
                    campos[r] += 1;
                    k_menor[r] = k_menor[r].min(k);
                    k_mayor[r] = k_mayor[r].max(k);
                }
            }
        });
        // Una lista, siempre del mismo largo, y sus k dentro (si no, el error de índice tiene que seguir ahí).
        let lista_vale = |r: usize| largo[r].is_none_or(|m| m > 0 && k_menor[r] >= -(m as i64) && k_mayor[r] < m as i64);
        let candidata = |r: usize| r >= f.n_params && creada[r] >= 1 && !otro[r] && lista_vale(r);
        if !(0..n).any(candidata) {
            continue;
        }
        let mut tras = vec![None; n];
        usos_tras_crear(&mut f.cuerpo, &mut tras);
        let apta: Vec<bool> = (0..n).map(|r| candidata(r) && tras[r] == Some(campos[r] + creada[r] - 1)).collect();
        if !apta.contains(&true) {
            continue;
        }
        let mut base = vec![None; n];
        let largos: Vec<usize> = largo.iter().map(|m| m.unwrap_or(0)).collect();
        repartir_en_variables(&mut f.cuerpo, &mut base, &apta, &mut f.tipos_locales, &p.estructuras, &largos);
        f.cuerpo.iter_mut().for_each(|s| exprs_de(s, &mut |e| campos_a_variables(e, &base, &largos)));
        cambio = true;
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
