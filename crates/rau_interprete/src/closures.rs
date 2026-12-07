//! Motor de referencia: compila la HIR a *closures tipadas* y las ejecuta.
//! El motor principal es el JIT; este sirve para comprobar en las pruebas que
//! ambos dan siempre el mismo resultado.
//!
//! CPython guarda cada valor en una caja con su tipo y, en cada operación,
//! pregunta qué tipo tiene. Rau no: como los tipos ya se conocen al compilar,
//! cada expresión se traduce una sola vez a una función de Rust especializada
//! que devuelve directamente un `i64`, `f64`, `bool` o texto. Las variables
//! viven en una pila plana de `u64` sin etiquetas de tipo.

use crate::biblioteca;
use crate::{ErrorEjecucion, LIMITE_RECURSION};
use rau_semantica::hir::{Arit, Cmp, Expr, Lib, Mat, Op, Programa, Sent};
use rau_semantica::tipos::Tipo;
use std::io::{BufRead, Write};
use std::rc::Rc;

// El error va en una caja (un solo puntero) para que `Res<i64>` quepa en dos
// registros: cada closure devuelve su resultado sin pasar por memoria.
type Res<T> = Result<T, Box<String>>;
type F<T> = Box<dyn Fn(&mut Ctx<'_>) -> Res<T>>;

/// Este motor solo sirve de referencia para los números y los textos: listas, estructuras, enumeraciones y globales son solo del JIT.
fn sin_listas() -> ! {
    unimplemented!("el motor de referencia (closures) no soporta listas, diccionarios, estructuras, enumeraciones ni variables globales; usa el JIT")
}

fn fallo<T>(msg: impl Into<String>) -> Res<T> {
    Err(Box::new(msg.into()))
}

#[cold]
#[allow(clippy::box_collection)] // la caja es a propósito: ver `Res`
fn desbordamiento() -> Box<String> {
    Box::new("desbordamiento: el resultado no cabe en un entero de 64 bits".into())
}

#[derive(Clone, Copy)]
enum Flujo {
    Normal,
    Romper,
    Continuar,
    Devolver,
}

/// Estado de ejecución: dos pilas planas (números y textos) y el marco actual.
struct Ctx<'a> {
    num: Vec<u64>,
    txt: Vec<Rc<str>>,
    base_n: usize,
    base_t: usize,
    ret_n: u64,
    ret_t: Rc<str>,
    vacio: Rc<str>,
    profundidad: u32,
    funcs: &'a [FnComp],
    salida: &'a mut dyn Write,
    entrada: &'a mut dyn BufRead,
}

struct FnComp {
    nombre: String,
    n_num: usize,
    n_txt: usize,
    cuerpo: F<Flujo>,
}

/// Operando entero. Las hojas (constantes y variables) se leen sin llamar a
/// ninguna closure: `n - 1` o `i < limite` cuestan una sola llamada indirecta.
enum OpE {
    K(i64),
    L(usize),
    F(F<i64>),
}

impl OpE {
    #[inline(always)]
    fn ev(&self, c: &mut Ctx<'_>) -> Res<i64> {
        match self {
            OpE::K(k) => Ok(*k),
            OpE::L(i) => Ok(c.num[c.base_n + *i] as i64),
            OpE::F(f) => f(c),
        }
    }
}

enum Arg {
    E(OpE),
    D(F<f64>),
    B(F<bool>),
    T(F<Rc<str>>),
}

pub use rau_runtime::formatear_decimal;

fn bool_texto(b: bool) -> &'static str {
    if b { "verdadero" } else { "falso" }
}

fn comparar<T: PartialOrd + ?Sized>(c: Cmp, a: &T, b: &T) -> bool {
    match c {
        Cmp::Igual => a == b,
        Cmp::Distinto => a != b,
        Cmp::Menor => a < b,
        Cmp::MenorIg => a <= b,
        Cmp::Mayor => a > b,
        Cmp::MayorIg => a >= b,
    }
}

/// Semántica de Python: se redondea hacia abajo y el resto lleva el signo del divisor.
fn div_entera(a: i64, b: i64) -> Res<i64> {
    if b == 0 { return fallo("división entre cero"); }
    let q = a.checked_div(b).ok_or_else(desbordamiento)?;
    Ok(if a % b != 0 && ((a < 0) != (b < 0)) { q - 1 } else { q })
}

fn modulo(a: i64, b: i64) -> Res<i64> {
    if b == 0 { return fallo("división entre cero"); }
    let r = a.checked_rem(b).ok_or_else(desbordamiento)?;
    Ok(if r != 0 && ((r < 0) != (b < 0)) { r + b } else { r })
}

fn arit_decimal(op: Arit, a: f64, b: f64) -> Res<f64> {
    if matches!(op, Arit::Div | Arit::DivEntera | Arit::Modulo) && b == 0.0 {
        return fallo("división entre cero");
    }
    Ok(match op {
        Arit::Suma => a + b,
        Arit::Resta => a - b,
        Arit::Mult => a * b,
        Arit::Div => a / b,
        Arit::DivEntera => (a / b).floor(),
        Arit::Modulo => a - b * (a / b).floor(),
    })
}

/// Ejecuta un programa con closures (motor de referencia, sin JIT).
pub fn ejecutar(p: &Programa, salida: &mut dyn Write, entrada: &mut dyn BufRead) -> Result<(), ErrorEjecucion> {
    if !p.externas.is_empty() {
        return Err(ErrorEjecucion(crate::SOLO_WASM.into(), None));
    }
    let funcs: Vec<FnComp> = p.funciones.iter().map(|f| Compilador::nuevo(p, &f.tipos_locales).funcion(f)).collect();
    let vacio: Rc<str> = "".into();
    let principal = &funcs[p.principal];
    let mut c = Ctx {
        num: vec![0; principal.n_num],
        txt: vec![vacio.clone(); principal.n_txt],
        base_n: 0,
        base_t: 0,
        ret_n: 0,
        ret_t: vacio.clone(),
        vacio,
        profundidad: 0,
        funcs: &funcs,
        salida,
        entrada,
    };
    (principal.cuerpo)(&mut c).map(|_| ()).map_err(|e| ErrorEjecucion(*e, None))
}

/// Traduce la HIR de una función a closures.
struct Compilador<'h> {
    p: &'h Programa,
    tipos: &'h [Tipo],
    /// Para cada ranura local: (¿es texto?, índice dentro de su pila).
    ranuras: Vec<(bool, usize)>,
}

macro_rules! cmp_entero {
    ($c:expr, $a:ident, $b:ident) => {
        match $c {
            Cmp::Igual => Box::new(move |c| Ok($a.ev(c)? == $b.ev(c)?)),
            Cmp::Distinto => Box::new(move |c| Ok($a.ev(c)? != $b.ev(c)?)),
            Cmp::Menor => Box::new(move |c| Ok($a.ev(c)? < $b.ev(c)?)),
            Cmp::MenorIg => Box::new(move |c| Ok($a.ev(c)? <= $b.ev(c)?)),
            Cmp::Mayor => Box::new(move |c| Ok($a.ev(c)? > $b.ev(c)?)),
            Cmp::MayorIg => Box::new(move |c| Ok($a.ev(c)? >= $b.ev(c)?)),
        }
    };
}

/// Elige una versión monomorfizada según la comparación.
macro_rules! con_cmp {
    ($cmp:expr, $f:ident, $($arg:expr),*) => {
        match $cmp {
            Cmp::Igual => $f($($arg),*, |x: i64, y: i64| x == y),
            Cmp::Distinto => $f($($arg),*, |x: i64, y: i64| x != y),
            Cmp::Menor => $f($($arg),*, |x: i64, y: i64| x < y),
            Cmp::MenorIg => $f($($arg),*, |x: i64, y: i64| x <= y),
            Cmp::Mayor => $f($($arg),*, |x: i64, y: i64| x > y),
            Cmp::MayorIg => $f($($arg),*, |x: i64, y: i64| x >= y),
        }
    };
}

fn si_fusionado<P: Fn(i64, i64) -> bool + 'static>(a: OpE, b: OpE, si: F<Flujo>, no: F<Flujo>, p: P) -> F<Flujo> {
    Box::new(move |c| if p(a.ev(c)?, b.ev(c)?) { si(c) } else { no(c) })
}

fn mientras_fusionado<P: Fn(i64, i64) -> bool + 'static>(a: OpE, b: OpE, cuerpo: F<Flujo>, p: P) -> F<Flujo> {
    Box::new(move |c| {
        while p(a.ev(c)?, b.ev(c)?) {
            match cuerpo(c)? {
                Flujo::Romper => break,
                Flujo::Devolver => return Ok(Flujo::Devolver),
                _ => {}
            }
        }
        Ok(Flujo::Normal)
    })
}

impl<'h> Compilador<'h> {
    fn nuevo(p: &'h Programa, tipos: &'h [Tipo]) -> Self {
        let (mut n, mut t) = (0, 0);
        let ranuras = tipos.iter().map(|ty| {
            if *ty == Tipo::Texto { t += 1; (true, t - 1) } else { n += 1; (false, n - 1) }
        }).collect();
        Self { p, tipos, ranuras }
    }

    fn funcion(&self, f: &rau_semantica::hir::Funcion) -> FnComp {
        FnComp {
            nombre: f.nombre.clone(),
            n_num: self.ranuras.iter().filter(|r| !r.0).count(),
            n_txt: self.ranuras.iter().filter(|r| r.0).count(),
            cuerpo: self.bloque(&f.cuerpo),
        }
    }

    fn tipo_de(&self, e: &Expr) -> Tipo {
        match e {
            Expr::Entero(_) | Expr::AEntero(..) | Expr::NegEntero(..) => Tipo::Entero,
            Expr::Decimal(_) | Expr::ADecimal(..) | Expr::NegDecimal(_) => Tipo::Decimal,
            Expr::Texto(_) | Expr::ATexto(_) | Expr::Leer(..) => Tipo::Texto,
            Expr::Mat(m, ..) => m.resultado(),
            Expr::Lib(
                Lib::Dividir | Lib::Letras | Lib::Unir | Lib::Ordenar | Lib::Invertir | Lib::ContieneLista | Lib::Sacar | Lib::SacarEn | Lib::Insertar | Lib::Sublista | Lib::Suma | Lib::MinimoLista | Lib::MaximoLista | Lib::Claves | Lib::Valores | Lib::Tiene | Lib::Quitar
                | Lib::Bytes | Lib::TextoDeBytes | Lib::LeerBytes | Lib::LeerEntrada | Lib::EscribirBytes | Lib::Argumentos | Lib::EjecutarPrograma,
                ..,
            ) => sin_listas(),
            Expr::Lib(_, _, t, _) | Expr::Externa(_, _, t, _) => *t,
            Expr::Bool(_) | Expr::No(_) | Expr::Y(..) | Expr::O(..) => Tipo::Booleano,
            Expr::Local(r) => self.tipos[*r as usize],
            Expr::Llamar(f, _) => self.p.funciones[*f as usize].retorno,
            Expr::Imprimir(_) => Tipo::Nada,
            Expr::Lista(..) | Expr::Dic(..) | Expr::Indice(..) | Expr::Largo(_) | Expr::Agregar(..) | Expr::Extender(..) | Expr::Nueva(..) | Expr::Campo(..) | Expr::EnumATexto(..) | Expr::Global(..) => sin_listas(),
            Expr::Binaria(op, ..) => match op {
                Op::AritEntero(_) => Tipo::Entero,
                Op::AritDecimal(_) => Tipo::Decimal,
                Op::Concatenar => Tipo::Texto,
                Op::ConcatLista(_) => sin_listas(),
                _ => Tipo::Booleano,
            },
        }
    }

    fn indice(&self, r: u32) -> usize {
        self.ranuras[r as usize].1
    }

    // ---------- Sentencias ----------

    fn bloque(&self, b: &[Sent]) -> F<Flujo> {
        let mut fs: Vec<F<Flujo>> = b.iter().map(|s| self.sentencia(s)).collect();
        if fs.len() == 1 {
            return fs.pop().unwrap();
        }
        Box::new(move |c| {
            for f in &fs {
                match f(c)? {
                    Flujo::Normal => {}
                    otro => return Ok(otro),
                }
            }
            Ok(Flujo::Normal)
        })
    }

    fn sentencia(&self, s: &Sent) -> F<Flujo> {
        if let Some(f) = self.fusion(s) {
            return f;
        }
        match s {
            Sent::Bloque(b) => self.bloque(b),
            Sent::ParaLista { .. } | Sent::AsignarIndice { .. } | Sent::AsignarCampo { .. } | Sent::AsignarGlobal(..) | Sent::SoltarGlobal(..) => sin_listas(),
            Sent::Asignar(r, e) => {
                let i = self.indice(*r);
                match self.tipo_de(e) {
                    Tipo::Texto => {
                        let f = self.txt(e);
                        Box::new(move |c| { let v = f(c)?; let b = c.base_t; c.txt[b + i] = v; Ok(Flujo::Normal) })
                    }
                    Tipo::Entero => {
                        let o = self.ent(e);
                        Box::new(move |c| { let v = o.ev(c)?; let b = c.base_n; c.num[b + i] = v as u64; Ok(Flujo::Normal) })
                    }
                    Tipo::Decimal => {
                        let f = self.dec(e);
                        Box::new(move |c| { let v = f(c)?; let b = c.base_n; c.num[b + i] = v.to_bits(); Ok(Flujo::Normal) })
                    }
                    _ => {
                        let f = self.boo(e);
                        Box::new(move |c| { let v = f(c)?; let b = c.base_n; c.num[b + i] = v as u64; Ok(Flujo::Normal) })
                    }
                }
            }
            Sent::Expr(e) => {
                let f = self.descartar(e);
                Box::new(move |c| { f(c)?; Ok(Flujo::Normal) })
            }
            Sent::Si(cond, a, b) => {
                let (cond, a, b) = (self.boo(cond), self.bloque(a), self.bloque(b));
                Box::new(move |c| if cond(c)? { a(c) } else { b(c) })
            }
            Sent::Mientras(cond, cuerpo) => {
                let (cond, cuerpo) = (self.boo(cond), self.bloque(cuerpo));
                Box::new(move |c| {
                    while cond(c)? {
                        match cuerpo(c)? {
                            Flujo::Romper => break,
                            Flujo::Devolver => return Ok(Flujo::Devolver),
                            _ => {}
                        }
                    }
                    Ok(Flujo::Normal)
                })
            }
            // Un bucle paralelo da lo mismo en orden: aquí se ejecuta así.
            Sent::ParaRango { var, desde, hasta, cuerpo } | Sent::Paralelo { var, desde, hasta, cuerpo, .. } => {
                let i = self.indice(*var);
                let (desde, hasta, cuerpo) = (self.ent(desde), self.ent(hasta), self.bloque(cuerpo));
                Box::new(move |c| {
                    let (d, h) = (desde.ev(c)?, hasta.ev(c)?);
                    for k in d..h {
                        let b = c.base_n;
                        c.num[b + i] = k as u64;
                        match cuerpo(c)? {
                            Flujo::Romper => break,
                            Flujo::Devolver => return Ok(Flujo::Devolver),
                            _ => {}
                        }
                    }
                    Ok(Flujo::Normal)
                })
            }
            Sent::Devolver(None) => Box::new(|_| Ok(Flujo::Devolver)),
            Sent::Devolver(Some(e)) => match self.tipo_de(e) {
                Tipo::Texto => {
                    let f = self.txt(e);
                    Box::new(move |c| { c.ret_t = f(c)?; Ok(Flujo::Devolver) })
                }
                _ => {
                    let f = self.num_crudo(e);
                    Box::new(move |c| { c.ret_n = f(c)?; Ok(Flujo::Devolver) })
                }
            },
            Sent::Romper => Box::new(|_| Ok(Flujo::Romper)),
            Sent::Continuar => Box::new(|_| Ok(Flujo::Continuar)),
        }
    }

    /// Superinstrucciones: `si a < b`, `mientras a < b` y `x += k` en una sola closure,
    /// sin pasar por la closure intermedia que produce el booleano.
    fn fusion(&self, s: &Sent) -> Option<F<Flujo>> {
        match s {
            Sent::Si(Expr::Binaria(Op::CmpEntero(cmp), a, b, _), si, no) => {
                let (a, b, si, no) = (self.ent(a), self.ent(b), self.bloque(si), self.bloque(no));
                Some(con_cmp!(cmp, si_fusionado, a, b, si, no))
            }
            Sent::Mientras(Expr::Binaria(Op::CmpEntero(cmp), a, b, _), cuerpo) => {
                let (a, b, cuerpo) = (self.ent(a), self.ent(b), self.bloque(cuerpo));
                Some(con_cmp!(cmp, mientras_fusionado, a, b, cuerpo))
            }
            Sent::Asignar(r, Expr::Binaria(Op::AritEntero(op @ (Arit::Suma | Arit::Resta)), x, k, _)) => {
                let (Expr::Local(rx), Expr::Entero(k)) = (&**x, &**k) else { return None };
                if rx != r { return None; }
                let i = self.indice(*r);
                let k = if *op == Arit::Suma { *k } else { k.checked_neg()? };
                Some(Box::new(move |c| {
                    let b = c.base_n;
                    let v = (c.num[b + i] as i64).checked_add(k).ok_or_else(desbordamiento)?;
                    c.num[b + i] = v as u64;
                    Ok(Flujo::Normal)
                }))
            }
            _ => None,
        }
    }

    // ---------- Expresiones por tipo ----------

    /// Cualquier expresión no textual, como bits crudos para la pila numérica.
    fn num_crudo(&self, e: &Expr) -> F<u64> {
        match self.tipo_de(e) {
            Tipo::Entero => { let o = self.ent(e); Box::new(move |c| Ok(o.ev(c)? as u64)) }
            Tipo::Decimal => { let f = self.dec(e); Box::new(move |c| Ok(f(c)?.to_bits())) }
            _ => { let f = self.boo(e); Box::new(move |c| Ok(f(c)? as u64)) }
        }
    }

    fn llamada(&self, f: u32, args: &[Expr]) -> F<()> {
        let tipos = &self.p.funciones[f as usize].tipos_locales;
        let plan: Vec<Arg> = args.iter().zip(tipos).map(|(a, t)| match t {
            Tipo::Entero => Arg::E(self.ent(a)),
            Tipo::Decimal => Arg::D(self.dec(a)),
            Tipo::Texto => Arg::T(self.txt(a)),
            _ => Arg::B(self.boo(a)),
        }).collect();
        let idx = f as usize;
        Box::new(move |c| {
            let funcs = c.funcs;
            let fc = &funcs[idx];
            if c.profundidad >= LIMITE_RECURSION {
                return fallo(format!("demasiada recursión: más de {LIMITE_RECURSION} llamadas anidadas (en `{}`)", fc.nombre));
            }
            let (nb, tb) = (c.num.len(), c.txt.len());
            // Los argumentos se evalúan en el marco de quien llama y se apilan en orden.
            for a in &plan {
                match a {
                    Arg::E(o) => { let v = o.ev(c)?; c.num.push(v as u64) }
                    Arg::D(g) => { let v = g(c)?; c.num.push(v.to_bits()) }
                    Arg::B(g) => { let v = g(c)?; c.num.push(v as u64) }
                    Arg::T(g) => { let v = g(c)?; c.txt.push(v) }
                }
            }
            c.num.resize(nb + fc.n_num, 0);
            if fc.n_txt > 0 {
                let vacio = c.vacio.clone();
                c.txt.resize(tb + fc.n_txt, vacio);
            }
            let (vb_n, vb_t) = (c.base_n, c.base_t);
            c.base_n = nb;
            c.base_t = tb;
            c.profundidad += 1;
            let r = (fc.cuerpo)(c);
            c.profundidad -= 1;
            c.base_n = vb_n;
            c.base_t = vb_t;
            c.num.truncate(nb);
            if fc.n_txt > 0 {
                c.txt.truncate(tb);
            }
            r.map(|_| ())
        })
    }

    fn ent(&self, e: &Expr) -> OpE {
        let f: F<i64> = match e {
            Expr::Entero(k) => return OpE::K(*k),
            Expr::Local(r) => return OpE::L(self.indice(*r)),
            Expr::Llamar(f, args) => {
                let llamar = self.llamada(*f, args);
                Box::new(move |c| { llamar(c)?; Ok(c.ret_n as i64) })
            }
            Expr::Lib(Lib::Posicion, args, ..) => {
                let (a, b) = (self.txt(&args[0]), self.txt(&args[1]));
                Box::new(move |c| { let (t, sub) = (a(c)?, b(c)?); Ok(biblioteca::posicion(&t, &sub)) })
            }
            Expr::Lib(Lib::LargoTexto, args, ..) => {
                let a = self.txt(&args[0]);
                Box::new(move |c| Ok(biblioteca::largo_texto(&a(c)?)))
            }
            Expr::Lib(Lib::TcpEsperar, args, ..) => {
                let (h, ms) = (self.ent(&args[0]), self.ent(&args[1]));
                Box::new(move |c| {
                    let h = h.ev(c)?;
                    let ms = ms.ev(c)?;
                    biblioteca::tcp_esperar(h, ms, &mut *c.salida).map_err(Box::new)
                })
            }
            Expr::Lib(l @ (Lib::TcpEscuchar | Lib::TcpPuerto | Lib::TcpAceptar), args, ..) => {
                let (a, l) = (self.ent(&args[0]), *l);
                Box::new(move |c| {
                    let h = a.ev(c)?;
                    match l {
                        Lib::TcpEscuchar => biblioteca::tcp_escuchar(h),
                        Lib::TcpPuerto => biblioteca::tcp_puerto(h),
                        _ => biblioteca::tcp_aceptar(h, &mut *c.salida),
                    }.map_err(Box::new)
                })
            }
            Expr::Lib(l @ (Lib::TamanoArchivo | Lib::ModificadoArchivo), args, ..) => {
                let (a, l) = (self.txt(&args[0]), *l);
                Box::new(move |c| {
                    let ruta = a(c)?;
                    if l == Lib::TamanoArchivo { biblioteca::tamano_archivo(&ruta) } else { biblioteca::modificado_archivo(&ruta) }.map_err(Box::new)
                })
            }
            Expr::Lib(Lib::CrearFecha, args, ..) => {
                let a: Vec<OpE> = args.iter().map(|x| self.ent(x)).collect();
                Box::new(move |c| {
                    let mut v = [0i64; 6];
                    for (i, x) in a.iter().enumerate() {
                        v[i] = x.ev(c)?;
                    }
                    biblioteca::crear_fecha(v[0], v[1], v[2], v[3], v[4], v[5]).map_err(Box::new)
                })
            }
            Expr::Lib(Lib::AleatorioEntre, args, ..) => {
                let (a, b) = (self.ent(&args[0]), self.ent(&args[1]));
                Box::new(move |c| { let x = a.ev(c)?; biblioteca::aleatorio_entre(x, b.ev(c)?).map_err(Box::new) })
            }
            Expr::Mat(m, args, _) if m.resultado() == Tipo::Entero => {
                let m = *m;
                match m {
                    Mat::AbsEntero => {
                        let a = self.ent(&args[0]);
                        Box::new(move |c| biblioteca::abs_entero(a.ev(c)?).map_err(Box::new))
                    }
                    Mat::PotEntero | Mat::MinEntero | Mat::MaxEntero => {
                        let (a, b) = (self.ent(&args[0]), self.ent(&args[1]));
                        Box::new(move |c| {
                            let (x, y) = (a.ev(c)?, b.ev(c)?);
                            match m {
                                Mat::PotEntero => biblioteca::potencia_entero(x, y).map_err(Box::new),
                                Mat::MinEntero => Ok(x.min(y)),
                                _ => Ok(x.max(y)),
                            }
                        })
                    }
                    _ => {
                        let a = self.dec(&args[0]);
                        Box::new(move |c| {
                            let x = a(c)?;
                            match m {
                                Mat::Piso => biblioteca::piso(x),
                                Mat::Techo => biblioteca::techo(x),
                                _ => biblioteca::redondear(x),
                            }.map_err(Box::new)
                        })
                    }
                }
            }
            Expr::AEntero(x, t, _) => match t {
                Tipo::Entero | Tipo::Enumeracion(_) => return self.ent(x),
                Tipo::Decimal => {
                    let f = self.dec(x);
                    Box::new(move |c| {
                        let d = f(c)?;
                        if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&d) { Ok(d.trunc() as i64) } else { fallo(format!("no se puede convertir {d} a entero")) }
                    })
                }
                Tipo::Booleano => { let f = self.boo(x); Box::new(move |c| Ok(f(c)? as i64)) }
                _ => {
                    let f = self.txt(x);
                    Box::new(move |c| {
                        let s = f(c)?;
                        s.trim().parse().or_else(|_| fallo(format!("no se puede convertir el texto \"{s}\" a entero")))
                    })
                }
            },
            Expr::NegEntero(x, _) => {
                let o = self.ent(x);
                Box::new(move |c| o.ev(c)?.checked_neg().ok_or_else(desbordamiento))
            }
            Expr::Binaria(Op::AritEntero(op), a, b, _) => {
                let (a, b) = (self.ent(a), self.ent(b));
                match op {
                    Arit::Suma => Box::new(move |c| a.ev(c)?.checked_add(b.ev(c)?).ok_or_else(desbordamiento)),
                    Arit::Resta => Box::new(move |c| a.ev(c)?.checked_sub(b.ev(c)?).ok_or_else(desbordamiento)),
                    Arit::Mult => Box::new(move |c| a.ev(c)?.checked_mul(b.ev(c)?).ok_or_else(desbordamiento)),
                    Arit::DivEntera => Box::new(move |c| { let x = a.ev(c)?; div_entera(x, b.ev(c)?) }),
                    Arit::Modulo => Box::new(move |c| { let x = a.ev(c)?; modulo(x, b.ev(c)?) }),
                    Arit::Div => unreachable!("`/` entre enteros se compila como decimal"),
                }
            }
            otro => unreachable!("no es una expresión entera: {otro:?}"),
        };
        OpE::F(f)
    }

    fn dec(&self, e: &Expr) -> F<f64> {
        match e {
            Expr::Decimal(x) => { let x = *x; Box::new(move |_| Ok(x)) }
            Expr::Local(r) => { let i = self.indice(*r); Box::new(move |c| Ok(f64::from_bits(c.num[c.base_n + i]))) }
            Expr::Llamar(f, args) => {
                let llamar = self.llamada(*f, args);
                Box::new(move |c| { llamar(c)?; Ok(f64::from_bits(c.ret_n)) })
            }
            Expr::ADecimal(x, t, _) => match t {
                Tipo::Decimal => self.dec(x),
                Tipo::Entero => { let o = self.ent(x); Box::new(move |c| Ok(o.ev(c)? as f64)) }
                Tipo::Booleano => { let f = self.boo(x); Box::new(move |c| Ok(f(c)? as u8 as f64)) }
                _ => {
                    let f = self.txt(x);
                    Box::new(move |c| {
                        let s = f(c)?;
                        s.trim().parse().or_else(|_| {
                            let coma = if s.contains(',') { "; los decimales se escriben con punto, no con coma" } else { "" };
                            fallo(format!("no se puede convertir el texto \"{s}\" a decimal{coma}"))
                        })
                    })
                }
            },
            Expr::NegDecimal(x) => { let f = self.dec(x); Box::new(move |c| Ok(-f(c)?)) }
            Expr::Lib(Lib::Aleatorio, ..) => Box::new(|_| Ok(biblioteca::aleatorio())),
            Expr::Lib(Lib::Ahora, ..) => Box::new(|_| Ok(biblioteca::ahora())),
            Expr::Mat(m, args, _) => {
                let m = *m;
                let a = self.dec(&args[0]);
                match m {
                    Mat::AbsDecimal => Box::new(move |c| Ok(a(c)?.abs())),
                    Mat::Raiz => Box::new(move |c| biblioteca::raiz(a(c)?).map_err(Box::new)),
                    Mat::Sen | Mat::Cos | Mat::Tan | Mat::Asen | Mat::Acos | Mat::Atan => {
                        let f = match m {
                            Mat::Sen => biblioteca::sen,
                            Mat::Cos => biblioteca::cos,
                            Mat::Tan => biblioteca::tan,
                            Mat::Asen => biblioteca::asen,
                            Mat::Acos => biblioteca::acos,
                            _ => biblioteca::atan,
                        };
                        Box::new(move |c| Ok(f(a(c)?)))
                    }
                    _ => {
                        let b = self.dec(&args[1]);
                        Box::new(move |c| {
                            let (x, y) = (a(c)?, b(c)?);
                            match m {
                                Mat::PotDecimal => biblioteca::potencia_decimal(x, y).map_err(Box::new),
                                Mat::MinDecimal => Ok(biblioteca::minimo_decimal(x, y)),
                                Mat::Atan2 => Ok(biblioteca::atan2(x, y)),
                                _ => Ok(biblioteca::maximo_decimal(x, y)),
                            }
                        })
                    }
                }
            }
            Expr::Binaria(Op::AritDecimal(op), a, b, _) => {
                let (a, b, op) = (self.dec(a), self.dec(b), *op);
                Box::new(move |c| { let x = a(c)?; arit_decimal(op, x, b(c)?) })
            }
            otro => unreachable!("no es una expresión decimal: {otro:?}"),
        }
    }

    fn boo(&self, e: &Expr) -> F<bool> {
        match e {
            Expr::Bool(b) => { let b = *b; Box::new(move |_| Ok(b)) }
            Expr::Local(r) => { let i = self.indice(*r); Box::new(move |c| Ok(c.num[c.base_n + i] != 0)) }
            Expr::Llamar(f, args) => {
                let llamar = self.llamada(*f, args);
                Box::new(move |c| { llamar(c)?; Ok(c.ret_n != 0) })
            }
            Expr::Lib(l @ (Lib::ExisteArchivo | Lib::ContieneTexto), args, ..) => {
                let (a, l) = (self.txt(&args[0]), *l);
                if l == Lib::ExisteArchivo {
                    Box::new(move |c| Ok(biblioteca::existe_archivo(&a(c)?)))
                } else {
                    let b = self.txt(&args[1]);
                    Box::new(move |c| { let (t, sub) = (a(c)?, b(c)?); Ok(t.contains(&*sub)) })
                }
            }
            Expr::Lib(l @ (Lib::EmpiezaCon | Lib::TerminaCon), args, ..) => {
                let (a, b, l) = (self.txt(&args[0]), self.txt(&args[1]), *l);
                Box::new(move |c| { let (t, sub) = (a(c)?, b(c)?); Ok(if l == Lib::EmpiezaCon { t.starts_with(&*sub) } else { t.ends_with(&*sub) }) })
            }
            Expr::Lib(l @ (Lib::EsLetra | Lib::EsAlfanumerico), args, ..) => {
                let (a, l) = (self.ent(&args[0]), *l);
                Box::new(move |c| { let n = a.ev(c)?; Ok(if l == Lib::EsLetra { biblioteca::es_letra(n) } else { biblioteca::es_alfanumerico(n) }) })
            }
            Expr::No(x) => { let f = self.boo(x); Box::new(move |c| Ok(!f(c)?)) }
            Expr::Y(a, b) => { let (a, b) = (self.boo(a), self.boo(b)); Box::new(move |c| Ok(a(c)? && b(c)?)) }
            Expr::O(a, b) => { let (a, b) = (self.boo(a), self.boo(b)); Box::new(move |c| Ok(a(c)? || b(c)?)) }
            Expr::Binaria(op, a, b, _) => match op {
                Op::CmpEntero(cmp) => {
                    let (a, b) = (self.ent(a), self.ent(b));
                    cmp_entero!(cmp, a, b)
                }
                Op::CmpDecimal(cmp) => {
                    let (a, b, cmp) = (self.dec(a), self.dec(b), *cmp);
                    Box::new(move |c| { let x = a(c)?; Ok(comparar(cmp, &x, &b(c)?)) })
                }
                Op::CmpBooleano(cmp) => {
                    let (a, b, cmp) = (self.boo(a), self.boo(b), *cmp);
                    Box::new(move |c| { let x = a(c)?; Ok(comparar(cmp, &x, &b(c)?)) })
                }
                Op::CmpTexto(cmp) => {
                    let (a, b, cmp) = (self.txt(a), self.txt(b), *cmp);
                    Box::new(move |c| { let x = a(c)?; Ok(comparar(cmp, &*x, &*b(c)?)) })
                }
                Op::CmpProfundo(..) => sin_listas(),
                _ => unreachable!("no es una comparación"),
            },
            otro => unreachable!("no es una expresión booleana: {otro:?}"),
        }
    }

    fn txt(&self, e: &Expr) -> F<Rc<str>> {
        match e {
            Expr::Texto(s) => { let s = s.clone(); Box::new(move |_| Ok(s.clone())) }
            Expr::Local(r) => { let i = self.indice(*r); Box::new(move |c| Ok(c.txt[c.base_t + i].clone())) }
            Expr::Llamar(f, args) => {
                let llamar = self.llamada(*f, args);
                Box::new(move |c| { llamar(c)?; Ok(c.ret_t.clone()) })
            }
            Expr::ATexto(x) => { let f = self.formatear(x); Box::new(move |c| Ok(f(c)?.into())) }
            Expr::Lib(Lib::Repetir, args, ..) => {
                let (a, n) = (self.txt(&args[0]), self.ent(&args[1]));
                Box::new(move |c| { let (t, n) = (a(c)?, n.ev(c)?); Ok(t.repeat(n.max(0) as usize).into()) })
            }
            Expr::Lib(Lib::Subtexto, args, ..) => {
                let (a, d, h) = (self.txt(&args[0]), self.ent(&args[1]), self.ent(&args[2]));
                Box::new(move |c| { let (t, d, h) = (a(c)?, d.ev(c)?, h.ev(c)?); Ok(biblioteca::subtexto(&t, d, h).into()) })
            }
            Expr::Lib(l @ (Lib::LeerArchivo | Lib::Mayusculas | Lib::Minusculas | Lib::Recortar | Lib::Reemplazar), args, ..) => {
                let l = *l;
                let a: Vec<F<Rc<str>>> = args.iter().map(|x| self.txt(x)).collect();
                Box::new(move |c| {
                    let s = a[0](c)?;
                    match l {
                        Lib::LeerArchivo => biblioteca::leer_archivo(&s).map(Rc::from).map_err(Box::new),
                        Lib::Mayusculas => Ok(biblioteca::mayusculas(&s).into()),
                        Lib::Minusculas => Ok(biblioteca::minusculas(&s).into()),
                        Lib::Recortar => Ok(biblioteca::recortar(&s).into()),
                        _ => {
                            let (viejo, nuevo) = (a[1](c)?, a[2](c)?);
                            Ok(biblioteca::reemplazar(&s, &viejo, &nuevo).into())
                        }
                    }
                })
            }
            Expr::Lib(Lib::TcpLeer, args, ..) => {
                let a = self.ent(&args[0]);
                Box::new(move |c| biblioteca::tcp_leer(a.ev(c)?).map(Rc::from).map_err(Box::new))
            }
            Expr::Lib(Lib::FormatearFecha, args, ..) => {
                let (s, f) = (self.ent(&args[0]), self.txt(&args[1]));
                Box::new(move |c| { let s = s.ev(c)?; biblioteca::formatear_fecha(s, &f(c)?).map(Rc::from).map_err(Box::new) })
            }
            Expr::Lib(Lib::FormatearFechaEn, args, ..) => {
                let (s, f, d) = (self.ent(&args[0]), self.txt(&args[1]), self.ent(&args[2]));
                Box::new(move |c| {
                    let s = s.ev(c)?;
                    let f = f(c)?;
                    biblioteca::formatear_fecha_en(s, &f, d.ev(c)?).map(Rc::from).map_err(Box::new)
                })
            }
            Expr::Lib(Lib::HttpPedir, args, ..) => {
                let a: Vec<F<Rc<str>>> = args.iter().map(|x| self.txt(x)).collect();
                Box::new(move |c| {
                    let (m, u, b, h) = (a[0](c)?, a[1](c)?, a[2](c)?, a[3](c)?);
                    Ok(biblioteca::http_pedir(&m, &u, &b, &h).into())
                })
            }
            Expr::Lib(Lib::HttpObtener, args, ..) => {
                let a = self.txt(&args[0]);
                Box::new(move |c| Ok(biblioteca::http_obtener(&a(c)?).into()))
            }
            Expr::Lib(Lib::Entorno, args, ..) => {
                let a = self.txt(&args[0]);
                Box::new(move |c| Ok(biblioteca::entorno(&a(c)?).into()))
            }
            Expr::Leer(mensaje, _) => {
                let m = self.txt(mensaje);
                Box::new(move |c| {
                    let m = m(c)?;
                    biblioteca::leer_linea(&m, &mut *c.salida, &mut *c.entrada).map(Rc::from).map_err(Box::new)
                })
            }
            Expr::Binaria(Op::Concatenar, a, b, _) => {
                let (a, b) = (self.txt(a), self.txt(b));
                Box::new(move |c| {
                    let (x, y) = (a(c)?, b(c)?);
                    let mut s = String::with_capacity(x.len() + y.len());
                    s.push_str(&x);
                    s.push_str(&y);
                    Ok(s.into())
                })
            }
            otro => unreachable!("no es una expresión de texto: {otro:?}"),
        }
    }

    /// Convierte cualquier valor en el texto que verá el usuario.
    fn formatear(&self, e: &Expr) -> F<String> {
        match self.tipo_de(e) {
            Tipo::Entero => { let o = self.ent(e); Box::new(move |c| Ok(o.ev(c)?.to_string())) }
            Tipo::Decimal => { let f = self.dec(e); Box::new(move |c| Ok(formatear_decimal(f(c)?))) }
            Tipo::Booleano => { let f = self.boo(e); Box::new(move |c| Ok(bool_texto(f(c)?).to_string())) }
            Tipo::Texto => { let f = self.txt(e); Box::new(move |c| Ok(f(c)?.to_string())) }
            _ => { let f = self.descartar(e); Box::new(move |c| { f(c)?; Ok("nada".into()) }) }
        }
    }

    /// Evalúa una expresión solo por sus efectos (p. ej. `imprimir(...)` o una llamada).
    fn descartar(&self, e: &Expr) -> F<()> {
        match e {
            Expr::Imprimir(args) => {
                let partes: Vec<F<String>> = args.iter().map(|a| self.formatear(a)).collect();
                Box::new(move |c| {
                    let mut linea = String::new();
                    for (i, p) in partes.iter().enumerate() {
                        if i > 0 { linea.push(' '); }
                        linea.push_str(&p(c)?);
                    }
                    linea.push('\n');
                    c.salida.write_all(linea.as_bytes()).or_else(|e| fallo(format!("no se pudo escribir la salida: {e}")))
                })
            }
            Expr::Llamar(f, args) => self.llamada(*f, args),
            Expr::Lib(Lib::TcpEnviar, args, ..) => {
                let (h, t) = (self.ent(&args[0]), self.txt(&args[1]));
                Box::new(move |c| { let h = h.ev(c)?; biblioteca::tcp_enviar(h, &t(c)?).map_err(Box::new) })
            }
            Expr::Lib(l @ (Lib::TcpEnviarArchivo | Lib::TcpEnviarArchivoGzip), args, ..) => {
                let (h, t, l) = (self.ent(&args[0]), self.txt(&args[1]), *l);
                Box::new(move |c| {
                    let h = h.ev(c)?;
                    let ruta = t(c)?;
                    if l == Lib::TcpEnviarArchivo { biblioteca::tcp_enviar_archivo(h, &ruta) } else { biblioteca::tcp_enviar_archivo_gzip(h, &ruta) }.map_err(Box::new)
                })
            }
            Expr::Lib(Lib::TcpCerrar, args, ..) => {
                let a = self.ent(&args[0]);
                Box::new(move |c| biblioteca::tcp_cerrar(a.ev(c)?).map_err(Box::new))
            }
            Expr::Lib(Lib::Salir, args, ..) => {
                let a = self.ent(&args[0]);
                Box::new(move |c| { let n = a.ev(c)?; let _ = c.salida.flush(); biblioteca::salir(n) })
            }
            Expr::Lib(Lib::Semilla, args, ..) => {
                let a = self.ent(&args[0]);
                Box::new(move |c| { biblioteca::semilla(a.ev(c)?); Ok(()) })
            }
            Expr::Lib(Lib::Esperar, args, ..) => {
                let a = self.dec(&args[0]);
                Box::new(move |c| biblioteca::esperar(a(c)?).map_err(Box::new))
            }
            Expr::Lib(l @ (Lib::EscribirArchivo | Lib::AgregarArchivo), args, ..) => {
                let (ruta, contenido, l) = (self.txt(&args[0]), self.txt(&args[1]), *l);
                Box::new(move |c| {
                    let (r, t) = (ruta(c)?, contenido(c)?);
                    if l == Lib::EscribirArchivo { biblioteca::escribir_archivo(&r, &t) } else { biblioteca::agregar_archivo(&r, &t) }.map_err(Box::new)
                })
            }
            _ => match self.tipo_de(e) {
                Tipo::Texto => { let f = self.txt(e); Box::new(move |c| f(c).map(|_| ())) }
                _ => { let f = self.num_crudo(e); Box::new(move |c| f(c).map(|_| ())) }
            },
        }
    }
}
