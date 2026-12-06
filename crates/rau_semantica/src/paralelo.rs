//! Lo que se le exige al cuerpo de un `paralelo para` para que sus vueltas se puedan repartir entre hilos y den
//! siempre lo mismo que en orden (ver `hir::Sent::Paralelo`):
//!
//! - solo hace cuentas con números y booleanos, y llama a funciones que también se quedan en eso;
//! - del exterior lee números, booleanos y elementos de listas de números, sin cambiar ninguna variable de fuera;
//! - solo escribe en sus propias variables y en `lista[i]`, la posición de su vuelta; una lista en la que escribe
//!   tampoco la lee en otras posiciones;
//! - cada variable suya recibe su valor en cada vuelta antes de usarse: no hereda nada de la vuelta anterior.
//!
//! Con las mismas reglas (sin listas) se decide qué funciones se pueden llamar desde el cuerpo: nada de lo que se
//! ejecuta en un hilo cuenta referencias, reserva memoria, imprime ni toca variables globales.

use crate::hir::{Expr, Funcion, Op, Sent};
use crate::tipos::Tipo;

pub(crate) struct Control<'a> {
    /// Las variables con ranura menor son de fuera del bucle. En una función, 0.
    pub fuera: u32,
    /// La variable del bucle (`u32::MAX` al mirar una función).
    pub var: u32,
    /// `true` al mirar el cuerpo de una función: vale `devolver` y no se sigue qué variables tienen valor.
    pub funcion: bool,
    pub nombre: &'a dyn Fn(u32) -> String,
    pub escritas: Vec<u32>,
    /// Cada lectura `lista[…]`: la lista y si el índice es justo la variable del bucle.
    pub lecturas: Vec<(u32, bool)>,
    pub llamadas: Vec<u32>,
    /// Las variables del cuerpo que ya tienen valor en este punto de la vuelta.
    pub con_valor: Vec<bool>,
}

fn numero(t: Tipo) -> bool {
    matches!(t, Tipo::Entero | Tipo::Decimal | Tipo::Booleano)
}

const SOLO_NUMEROS: &str = "aquí solo se pueden hacer cuentas con números y booleanos";

impl Control<'_> {
    pub fn nuevo<'a>(fuera: u32, var: u32, funcion: bool, nombre: &'a dyn Fn(u32) -> String) -> Control<'a> {
        Control { fuera, var, funcion, nombre, escritas: Vec::new(), lecturas: Vec::new(), llamadas: Vec::new(), con_valor: Vec::new() }
    }

    /// Una lista de números de fuera del bucle, que es lo único que se puede indexar.
    fn lista_de_fuera(&self, e: &Expr, tipos: &[Tipo]) -> Result<u32, String> {
        match e {
            Expr::Local(r) if *r < self.fuera && matches!(tipos[*r as usize], Tipo::ListaEntero | Tipo::ListaDecimal | Tipo::ListaBooleano) => Ok(*r),
            _ => Err("aquí solo se pueden usar listas de números o de booleanos que estén en una variable de fuera del bucle".into()),
        }
    }

    fn expr(&mut self, e: &Expr, tipos: &[Tipo]) -> Result<(), String> {
        match e {
            Expr::Entero(_) | Expr::Decimal(_) | Expr::Bool(_) => Ok(()),
            Expr::Local(r) => {
                let nombre = (self.nombre)(*r);
                if !numero(tipos[*r as usize]) {
                    Err(format!("`{nombre}` no es un número ni un booleano: {SOLO_NUMEROS} (y leer `lista[posición]`)"))
                } else if !self.funcion && *r >= self.fuera && *r != self.var && !self.con_valor.get(*r as usize).copied().unwrap_or(false) {
                    Err(format!("`{nombre}` puede no tener valor en esta vuelta: dáselo antes de usarla (una vuelta no hereda nada de la anterior)"))
                } else {
                    Ok(())
                }
            }
            Expr::Binaria(Op::AritEntero(_) | Op::AritDecimal(_) | Op::CmpEntero(_) | Op::CmpDecimal(_) | Op::CmpBooleano(_), a, b, _) | Expr::Y(a, b) | Expr::O(a, b) => {
                self.expr(a, tipos)?;
                self.expr(b, tipos)
            }
            Expr::NegEntero(a, _) | Expr::NegDecimal(a) | Expr::No(a) => self.expr(a, tipos),
            Expr::AEntero(a, t, _) | Expr::ADecimal(a, t, _) if numero(*t) => self.expr(a, tipos),
            Expr::Mat(_, xs, _) => xs.iter().try_for_each(|x| self.expr(x, tipos)),
            Expr::Llamar(f, xs) => {
                self.llamadas.push(*f);
                xs.iter().try_for_each(|x| self.expr(x, tipos))
            }
            Expr::Indice(l, i, ..) => {
                let lista = self.lista_de_fuera(l, tipos)?;
                self.lecturas.push((lista, matches!(**i, Expr::Local(r) if r == self.var)));
                self.expr(i, tipos)
            }
            Expr::Largo(l) => self.lista_de_fuera(l, tipos).map(|_| ()),
            Expr::Imprimir(_) => Err("no se puede imprimir: las vueltas no van en orden".into()),
            Expr::Global(..) => Err("no se pueden usar variables globales: cópialas antes a una variable".into()),
            _ => Err(SOLO_NUMEROS.into()),
        }
    }

    fn bloque(&mut self, b: &[Sent], tipos: &[Tipo], bucles: u32) -> Result<(), String> {
        b.iter().try_for_each(|s| self.sentencia(s, tipos, bucles))
    }

    /// Comprueba una sentencia; `bucles` cuenta los bucles normales que la rodean dentro del cuerpo.
    pub fn sentencia(&mut self, s: &Sent, tipos: &[Tipo], bucles: u32) -> Result<(), String> {
        self.con_valor.resize(tipos.len(), false);
        match s {
            Sent::Asignar(r, e) => {
                self.expr(e, tipos)?;
                let nombre = (self.nombre)(*r);
                if *r == self.var {
                    return Err(format!("no se puede cambiar `{nombre}`, la variable del bucle paralelo"));
                }
                if *r < self.fuera {
                    return Err(format!("cambia `{nombre}`, que es de fuera del bucle: cada vuelta solo puede cambiar sus propias variables y `lista[{}]`", (self.nombre)(self.var)));
                }
                if !numero(tipos[*r as usize]) {
                    return Err(format!("`{nombre}` no es un número ni un booleano: {SOLO_NUMEROS}"));
                }
                self.con_valor[*r as usize] = true;
                Ok(())
            }
            Sent::Si(c, a, b) => {
                self.expr(c, tipos)?;
                let antes = self.con_valor.clone();
                self.bloque(a, tipos, bucles)?;
                let tras_a = std::mem::replace(&mut self.con_valor, antes);
                self.bloque(b, tipos, bucles)?;
                // Solo tiene valor seguro lo que lo recibe en las dos ramas.
                self.con_valor.iter_mut().zip(tras_a).for_each(|(x, y)| *x &= y);
                Ok(())
            }
            Sent::Mientras(c, cuerpo) => {
                self.expr(c, tipos)?;
                // El cuerpo puede no ejecutarse: lo que reciba valor dentro no cuenta después.
                let antes = self.con_valor.clone();
                self.bloque(cuerpo, tipos, bucles + 1)?;
                self.con_valor = antes;
                Ok(())
            }
            Sent::ParaRango { var, desde, hasta, cuerpo } => {
                self.expr(desde, tipos)?;
                self.expr(hasta, tipos)?;
                if *var < self.fuera || *var == self.var {
                    return Err(format!("la variable `{}` de este bucle ya existe fuera: usa otro nombre", (self.nombre)(*var)));
                }
                let antes = self.con_valor.clone();
                self.con_valor[*var as usize] = true;
                self.bloque(cuerpo, tipos, bucles + 1)?;
                self.con_valor = antes;
                Ok(())
            }
            Sent::AsignarIndice { lista, indice, valor, .. } if !self.funcion => {
                let l = self.lista_de_fuera(lista, tipos)?;
                if !matches!(indice, Expr::Local(r) if *r == self.var) {
                    let var = (self.nombre)(self.var);
                    return Err(format!("solo se puede escribir en `{}[{var}]`, la posición de esta vuelta: así dos vueltas nunca escriben en el mismo sitio", (self.nombre)(l)));
                }
                self.expr(valor, tipos)?;
                if !self.escritas.contains(&l) {
                    self.escritas.push(l);
                }
                Ok(())
            }
            Sent::Bloque(b) => self.bloque(b, tipos, bucles),
            Sent::Expr(e) => self.expr(e, tipos),
            Sent::Continuar => Ok(()),
            Sent::Romper if bucles > 0 || self.funcion => Ok(()),
            Sent::Romper => Err("`romper` no se puede usar: las vueltas no van en orden".into()),
            Sent::Devolver(e) if self.funcion => e.iter().try_for_each(|e| self.expr(e, tipos)),
            Sent::Devolver(_) => Err("`devolver` no se puede usar: las vueltas no van en orden".into()),
            Sent::Paralelo { .. } => Err("un bucle paralelo no puede ir dentro de otro".into()),
            _ => Err(SOLO_NUMEROS.into()),
        }
    }
}

/// Qué funciones se pueden llamar desde un bucle paralelo: las que solo reciben, calculan y devuelven números y
/// booleanos, y solo llaman a funciones así (también a sí mismas).
pub(crate) fn funciones_puras(funciones: &[Funcion]) -> Vec<bool> {
    let nombre = |_: u32| String::new();
    let mut llamadas = Vec::new();
    let mut puras: Vec<bool> = funciones
        .iter()
        .map(|f| {
            let mut c = Control::nuevo(0, u32::MAX, true, &nombre);
            let ok = (numero(f.retorno) || f.retorno == Tipo::Nada) && f.tipos_locales.iter().all(|t| numero(*t)) && c.bloque(&f.cuerpo, &f.tipos_locales, 0).is_ok();
            llamadas.push(c.llamadas);
            ok
        })
        .collect();
    // Una función que llama a otra que no vale, tampoco vale; se repite hasta que no cambia nada.
    loop {
        let antes = puras.clone();
        for (i, ll) in llamadas.iter().enumerate() {
            puras[i] &= ll.iter().all(|g| antes[*g as usize]);
        }
        if puras == antes {
            return puras;
        }
    }
}
