//! «Ir a la definición»: dado un nombre en el código, dónde se define. Trabaja con los tokens del documento
//! (así funciona aunque el programa tenga errores de tipos) y sabe de funciones, estructuras, enumeraciones,
//! constantes, globales, parámetros, variables locales y bucles `para`, y de `Enum.variante`, campos y métodos.
//!
//! Límites: solo busca en el propio documento (no en los módulos que importa), y para `objeto.campo` no conoce
//! el tipo de `objeto`, así que salta al primer campo o método con ese nombre de cualquier estructura.

use rau_sintaxis::lexer::{tokenizar, Parte, Tok, Token};
use std::ops::Range;

/// Los tokens del documento, con las expresiones de los textos interpolados (`"{x}"`) incluidas.
fn aplanar(toks: Vec<Token>) -> Vec<Token> {
    let mut salida = Vec::new();
    for t in toks {
        match t.tok {
            Tok::Interpolado(partes) => {
                for p in partes {
                    if let Parte::Expr(interior) = p {
                        let interior = aplanar(interior);
                        salida.extend(interior.into_iter().filter(|t| !matches!(t.tok, Tok::NuevaLinea | Tok::Fin)));
                    }
                }
            }
            _ => salida.push(t),
        }
    }
    salida
}

/// Un bloque con nombre: `func`, `estructura` o `enumeracion`.
struct Bloque {
    /// Índice del token del nombre.
    nombre: usize,
    /// Tokens del cuerpo: desde la sangría hasta su cierre.
    cuerpo: Range<usize>,
    es_funcion: bool,
    es_enumeracion: bool,
    profundidad: usize,
}

fn bloques(toks: &[Token]) -> (Vec<Bloque>, Vec<usize>) {
    let mut profundidad = 0usize;
    let mut niveles = Vec::with_capacity(toks.len());
    let mut pendiente: Option<usize> = None;
    let mut abiertos: Vec<(usize, usize, usize)> = Vec::new(); // (cabecera, inicio del cuerpo, profundidad del cuerpo)
    let mut hechos = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        match t.tok {
            Tok::Func | Tok::Estructura | Tok::Enumeracion => pendiente = Some(i),
            Tok::Sangria => {
                profundidad += 1;
                if let Some(c) = pendiente.take() {
                    abiertos.push((c, i, profundidad));
                }
            }
            _ => {}
        }
        niveles.push(profundidad);
        if t.tok == Tok::Desangria {
            if let Some(&(c, ini, p)) = abiertos.last() {
                if p == profundidad {
                    abiertos.pop();
                    hechos.push(Bloque {
                        nombre: c + 1,
                        cuerpo: ini..i + 1,
                        es_funcion: toks[c].tok == Tok::Func,
                        es_enumeracion: toks[c].tok == Tok::Enumeracion,
                        profundidad: niveles[c],
                    });
                }
            }
            profundidad = profundidad.saturating_sub(1);
        }
    }
    (hechos, niveles)
}

fn es_asignacion(t: Option<&Tok>) -> bool {
    matches!(t, Some(Tok::Igual | Tok::MasIgual | Tok::MenosIgual | Tok::PorIgual | Tok::EntreIgual | Tok::DosPuntos))
}

fn nombre(t: &Token) -> Option<&str> {
    match &t.tok {
        Tok::Ident(n) => Some(n),
        _ => None,
    }
}

/// Dónde se define el nombre que hay en la posición `desplazamiento` (en bytes) del texto.
pub fn buscar(texto: &str, desplazamiento: usize) -> Option<Range<usize>> {
    let toks = aplanar(tokenizar(texto).ok()?);
    let i = toks.iter().position(|t| nombre(t).is_some() && t.span.start <= desplazamiento && desplazamiento <= t.span.end)?;
    let buscado = nombre(&toks[i])?;
    let (bloques, niveles) = bloques(&toks);
    let previo = |j: usize| j.checked_sub(1).map(|k| &toks[k].tok);
    let sigue = |j: usize| toks.get(j + 1).map(|t| &t.tok);

    // Parámetros de las funciones: los nombres de la cabecera tras `(` o `,`.
    let es_parametro = |j: usize| {
        if !matches!(previo(j), Some(Tok::ParenIzq | Tok::Coma)) {
            return false;
        }
        // Retrocede hasta el `(` que abre la lista: debe ser el de un `func nombre(`.
        let mut k = j;
        while k > 0 && !matches!(toks[k].tok, Tok::ParenIzq) {
            k -= 1;
        }
        k >= 2 && toks[k - 2].tok == Tok::Func
    };
    // ¿Es `j` el nombre que se está definiendo en esa posición?
    let define = |j: usize| {
        nombre(&toks[j]).is_some()
            && (matches!(previo(j), Some(Tok::Func | Tok::Estructura | Tok::Enumeracion | Tok::Const | Tok::Global | Tok::Para))
                || es_parametro(j)
                || (!matches!(previo(j), Some(Tok::Punto)) && es_asignacion(sigue(j))))
    };
    let dentro_de = |b: &Bloque, j: usize| b.cuerpo.contains(&j);

    // `algo.nombre`: variante de una enumeración, o campo o método de alguna estructura.
    if matches!(previo(i), Some(Tok::Punto)) {
        if let Some(izq) = i.checked_sub(2).and_then(|k| nombre(&toks[k])) {
            if let Some(e) = bloques.iter().find(|b| b.es_enumeracion && nombre(&toks[b.nombre]) == Some(izq)) {
                if let Some(v) = e.cuerpo.clone().find(|&j| niveles[j] == e.profundidad + 1 && nombre(&toks[j]) == Some(buscado)) {
                    return Some(toks[v].span.clone());
                }
            }
        }
        let miembro = bloques.iter().filter(|b| !b.es_funcion && !b.es_enumeracion).find_map(|e| {
            e.cuerpo.clone().find(|&j| {
                nombre(&toks[j]) == Some(buscado)
                    && ((matches!(previo(j), Some(Tok::Func)) && niveles[j] == e.profundidad + 1)
                        || (matches!(sigue(j), Some(Tok::DosPuntos)) && niveles[j] == e.profundidad + 1 && !matches!(previo(j), Some(Tok::Punto))))
            })
        });
        return miembro.map(|j| toks[j].span.clone());
    }

    // Dentro de una función: sus parámetros y variables primero.
    let funcion = bloques.iter().find(|b| b.es_funcion && dentro_de(b, i)).or_else(|| {
        // En la cabecera (entre `func` y la sangría) también cuentan los parámetros.
        bloques.iter().find(|b| b.es_funcion && (b.nombre..b.cuerpo.start).contains(&i))
    });
    if let Some(f) = funcion {
        let cabecera_y_cuerpo = f.nombre..f.cuerpo.end;
        if let Some(j) = cabecera_y_cuerpo.into_iter().find(|&j| nombre(&toks[j]) == Some(buscado) && j != f.nombre && define(j)) {
            return Some(toks[j].span.clone());
        }
    }

    // Declaraciones de todo el programa (se pueden usar antes de definirse); al nivel superior, también las variables del programa.
    let en_funcion = |j: usize| bloques.iter().any(|b| b.es_funcion && (b.nombre + 1..b.cuerpo.end).contains(&j));
    let desde_el_nivel_superior = funcion.is_none();
    (0..toks.len())
        .find(|&j| {
            nombre(&toks[j]) == Some(buscado)
                && niveles[j] == 0
                && !en_funcion(j)
                && define(j)
                && (desde_el_nivel_superior || matches!(previo(j), Some(Tok::Func | Tok::Estructura | Tok::Enumeracion | Tok::Const | Tok::Global)))
        })
        .map(|j| toks[j].span.clone())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Texto con una marca `|` en el nombre que se consulta; devuelve el trozo al que se salta.
    fn salto(con_marca: &str) -> Option<String> {
        let pos = con_marca.find('|').expect("falta la marca");
        let texto = con_marca.replacen('|', "", 1);
        buscar(&texto, pos).map(|r| format!("{}@{}", &texto[r.clone()], texto[..r.start].matches('\n').count()))
    }

    #[test]
    fn funciones_estructuras_enumeraciones_y_constantes() {
        let base = "const MAX = 3\nglobal total = 0\nenumeracion Color:\n    rojo\n    verde\nestructura Punto:\n    px: entero\n    func mover(este, dx: entero):\n        este.px += dx\nfunc doble(n: entero) -> entero:\n    devolver n * 2\n";
        for (uso, esperado) in [
            ("imprimir(do|ble(2))\n", "doble@9"),
            ("p = Pun|to(1)\n", "Punto@5"),
            ("c = Col|or.rojo\n", "Color@2"),
            ("imprimir(M|AX)\n", "MAX@0"),
            ("tot|al += 1\n", "total@1"),
        ] {
            assert_eq!(salto(&format!("{base}{uso}")).as_deref(), Some(esperado), "{uso}");
        }
    }

    #[test]
    fn se_puede_usar_antes_de_definir() {
        assert_eq!(salto("imprimir(do|ble(2))\nfunc doble(n: entero) -> entero:\n    devolver n\n").as_deref(), Some("doble@1"));
    }

    #[test]
    fn parametros_y_variables_locales_tapan_a_lo_de_fuera() {
        let src = "x = 1\nfunc f(x: entero) -> entero:\n    y2 = x + 1\n    devolver |y2 + x\nfunc g() -> entero:\n    devolver 0\n";
        assert_eq!(salto(src).as_deref(), Some("y2@2"));
        let src = "x = 1\nfunc f(x: entero) -> entero:\n    devolver |x\n";
        assert_eq!(salto(src).as_deref(), Some("x@1"), "el parámetro, no la variable de fuera");
        let src = "x = 1\nx2 = 5\nimprimir(|x)\nfunc f(x: entero):\n    pasar\n";
        assert_eq!(salto(src).as_deref(), Some("x@0"));
    }

    #[test]
    fn el_primer_parametro_de_un_metodo_y_los_bucles() {
        let src = "estructura P:\n    a: entero\n    func f(este, k: entero) -> entero:\n        para i en rango(k):\n            pasar\n        devolver e|ste.a + i\n";
        assert_eq!(salto(src).as_deref(), Some("este@2"));
        let src = "func f(k: entero) -> entero:\n    para i en rango(k):\n        pasar\n    devolver |i\n";
        assert_eq!(salto(src).as_deref(), Some("i@1"));
    }

    #[test]
    fn variantes_campos_y_metodos() {
        let base = "enumeracion Color:\n    rojo\n    verde\nestructura Punto:\n    px: entero\n    func mover(este):\n        pasar\n";
        assert_eq!(salto(&format!("{base}c = Color.ver|de\n")).as_deref(), Some("verde@2"));
        assert_eq!(salto(&format!("{base}p = Punto(1)\nimprimir(p.p|x)\n")).as_deref(), Some("px@4"));
        assert_eq!(salto(&format!("{base}p = Punto(1)\np.mov|er()\n")).as_deref(), Some("mover@5"));
        assert_eq!(salto(&format!("{base}p = Punto(1)\np.nada|\n")), None);
    }

    #[test]
    fn dentro_de_textos_interpolados_y_con_acentos() {
        assert_eq!(salto("añadir = 3\nimprimir(\"valor {añ|adir}\")\n").as_deref(), Some("añadir@0"));
        assert_eq!(salto("n = 3\nimprimir(\"a{n}b{|n + 1}\")\n").as_deref(), Some("n@0"));
    }

    #[test]
    fn sin_definicion_o_fuera_de_un_nombre() {
        assert_eq!(salto("imprimir(des|conocida)\n"), None);
        assert_eq!(salto("imprimir(|1 + 2)\n"), None);
        // Un texto sin cerrar no se puede tokenizar: no hay respuesta, pero tampoco error.
        assert_eq!(salto("x = 1\nimprimir(\"sin cerrar |x\n"), None);
        // Las variables del programa no se ven desde una función.
        assert_eq!(salto("v = 1\nfunc f() -> entero:\n    devolver |v\n"), None);
    }
}
