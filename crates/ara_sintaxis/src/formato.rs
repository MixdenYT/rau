//! El formateador de `ara formato`: deja el código con el estilo de siempre sin cambiar lo que hace.
//!
//! Trabaja sobre las líneas del texto (así conserva los comentarios, que el AST no guarda) y se apoya
//! en los tokens para saber qué es una cadena, qué es una coma y qué líneas continúan dentro de unos
//! paréntesis. Lo que arregla:
//!
//! - la sangría pasa a 4 espacios por nivel (las tabulaciones se convierten);
//! - se quitan los espacios al final de las líneas y las comas quedan como `a, b`;
//! - los comentarios al final de una línea van separados por dos espacios;
//! - nunca hay más de dos líneas en blanco seguidas, ni al principio ni al final del archivo;
//! - el archivo acaba en un solo salto de línea.
//!
//! Formatear dos veces da lo mismo que formatear una (es idempotente).

use crate::lexer::{tokenizar, Tok};
use crate::Diagnostico;
use std::collections::HashSet;
use std::ops::Range;

const SANGRIA: usize = 4;

enum Linea {
    Blanca,
    /// Un comentario solo en su línea; toma la sangría de la línea de código que le sigue.
    Comentario(String),
    /// Una línea de código (no una continuación): su ancho original, su texto y su comentario final.
    Codigo { ancho: usize, cuerpo: String, comentario: Option<String> },
    /// Sigue dentro de unos paréntesis: conserva su desplazamiento respecto a la línea que la abrió.
    Continuacion { ancho: usize, texto: String },
}

/// Devuelve el código formateado, o el primer error si el programa no es válido.
pub fn formatear(fuente: &str) -> Result<String, Diagnostico> {
    crate::analizar(fuente)?;
    let toks = tokenizar(fuente)?;
    let comas: HashSet<usize> = toks.iter().filter(|t| t.tok == Tok::Coma).map(|t| t.span.start).collect();
    let textos: Vec<Range<usize>> = toks.iter().filter(|t| matches!(t.tok, Tok::Texto(_) | Tok::Interpolado(_))).map(|t| t.span.clone()).collect();
    let abre = |t: &Tok| matches!(t, Tok::ParenIzq | Tok::CorcheteIzq | Tok::LlaveIzq);
    let cierra = |t: &Tok| matches!(t, Tok::ParenDer | Tok::CorcheteDer | Tok::LlaveDer);
    let mut brackets = toks.iter().filter(|t| abre(&t.tok) || cierra(&t.tok)).peekable();

    let mut lineas = Vec::new();
    let (mut inicio, mut profundidad) = (0usize, 0usize);
    for cruda in fuente.split('\n') {
        let fin = inicio + cruda.len();
        // Profundidad de paréntesis al empezar la línea.
        while let Some(t) = brackets.next_if(|t| t.span.start < inicio) {
            profundidad = if abre(&t.tok) { profundidad + 1 } else { profundidad.saturating_sub(1) };
        }
        let sin_cr = cruda.strip_suffix('\r').unwrap_or(cruda);
        let contenido = sin_cr.trim_start_matches([' ', '\t']);
        let desplazamiento = sin_cr.len() - contenido.len();
        let ancho = sin_cr[..desplazamiento].chars().fold(0, |a, c| a + if c == '\t' { 4 - a % 4 } else { 1 });
        // El primer `#` que no está dentro de un texto empieza el comentario.
        let comentario_en = contenido.char_indices().find(|&(i, c)| {
            let abs = inicio + desplazamiento + i;
            c == '#' && !textos.iter().any(|r| r.contains(&abs))
        });
        let (codigo, comentario) = match comentario_en {
            Some((i, _)) => (&contenido[..i], Some(contenido[i..].trim_end().to_string())),
            None => (contenido, None),
        };
        let base = inicio + desplazamiento;
        lineas.push(if contenido.trim().is_empty() {
            Linea::Blanca
        } else if profundidad > 0 {
            let texto = [(!codigo.trim().is_empty()).then(|| espaciar_comas(codigo, base, &comas)), comentario.map(|c| c.to_string())]
                .into_iter().flatten().collect::<Vec<_>>().join("  ");
            Linea::Continuacion { ancho, texto }
        } else if codigo.trim().is_empty() {
            Linea::Comentario(comentario.unwrap_or_default())
        } else {
            Linea::Codigo { ancho, cuerpo: espaciar_comas(codigo, base, &comas), comentario }
        });
        inicio = fin + 1;
    }

    // Nivel de cada línea de código, según los anchos originales.
    let mut pila = vec![0usize];
    let mut niveles = vec![0usize; lineas.len()];
    for (i, l) in lineas.iter().enumerate() {
        if let Linea::Codigo { ancho, .. } = l {
            if *ancho > *pila.last().expect("la pila nunca está vacía") {
                pila.push(*ancho);
            } else {
                while pila.len() > 1 && *ancho < *pila.last().expect("la pila nunca está vacía") {
                    pila.pop();
                }
            }
            niveles[i] = pila.len() - 1;
        }
    }
    // Los comentarios sueltos toman el nivel de la siguiente línea de código.
    let mut siguiente = 0;
    for i in (0..lineas.len()).rev() {
        match &lineas[i] {
            Linea::Codigo { .. } => siguiente = niveles[i],
            Linea::Comentario(_) => niveles[i] = siguiente,
            _ => {}
        }
    }

    let mut salida: Vec<String> = Vec::new();
    let (mut nivel_previo, mut ancho_previo, mut blancas) = (0usize, 0usize, 0usize);
    for (i, l) in lineas.iter().enumerate() {
        let linea = match l {
            Linea::Blanca => {
                blancas += 1;
                if blancas <= 2 && !salida.is_empty() { salida.push(String::new()); }
                continue;
            }
            Linea::Comentario(c) => format!("{}{c}", " ".repeat(SANGRIA * niveles[i])),
            Linea::Codigo { ancho, cuerpo, comentario } => {
                (nivel_previo, ancho_previo) = (niveles[i], *ancho);
                let sangria = " ".repeat(SANGRIA * niveles[i]);
                match comentario {
                    Some(c) => format!("{sangria}{cuerpo}  {c}"),
                    None => format!("{sangria}{cuerpo}"),
                }
            }
            Linea::Continuacion { ancho, texto } => {
                format!("{}{texto}", " ".repeat(SANGRIA * nivel_previo + ancho.saturating_sub(ancho_previo)))
            }
        };
        blancas = 0;
        salida.push(linea);
    }
    while salida.last().is_some_and(String::is_empty) {
        salida.pop();
    }
    Ok(if salida.is_empty() { String::new() } else { salida.join("\n") + "\n" })
}

/// Quita los espacios antes de cada coma y deja uno detrás (`f(a,b )` → `f(a, b )`). `base` es la posición del texto en el archivo.
fn espaciar_comas(codigo: &str, base: usize, comas: &HashSet<usize>) -> String {
    let mut salida = String::new();
    let mut it = codigo.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if comas.contains(&(base + i)) {
            salida.truncate(salida.trim_end_matches([' ', '\t']).len());
            salida.push(',');
            while it.next_if(|&(_, c)| c == ' ' || c == '\t').is_some() {}
            if it.peek().is_some() {
                salida.push(' ');
            }
        } else {
            salida.push(c);
        }
    }
    salida.trim_end().to_string()
}

#[cfg(test)]
mod pruebas {
    use super::formatear;

    fn f(s: &str) -> String {
        formatear(s).unwrap()
    }

    #[test]
    fn arregla_sangria_espacios_y_comas() {
        let src = "func suma(a: entero,b: entero) -> entero:\n  devolver a+b   \n\n\n\n\nsi verdadero:\n\timprimir( suma(1 ,2) )   # sumar\n    imprimir(\"a,b ,c\")\n";
        assert_eq!(
            f(src),
            "func suma(a: entero, b: entero) -> entero:\n    devolver a+b\n\n\nsi verdadero:\n    imprimir( suma(1, 2) )  # sumar\n    imprimir(\"a,b ,c\")\n"
        );
    }

    #[test]
    fn los_comentarios_toman_la_sangria_de_la_linea_siguiente() {
        let src = "func f():\n        # antes\n        pasar\n# suelto\nf()\n      # al final\n";
        assert_eq!(f(src), "func f():\n    # antes\n    pasar\n# suelto\nf()\n# al final\n");
    }

    #[test]
    fn conserva_las_continuaciones_y_las_cadenas() {
        let src = "x = [1,\n       2,\n       3]\ns = \"  a ,  b  # no es comentario  \"\n";
        assert_eq!(f(src), "x = [1,\n       2,\n       3]\ns = \"  a ,  b  # no es comentario  \"\n");
        // Una continuación alineada con el primer elemento sigue alineada tras cambiar la sangría.
        let hundida = "si verdadero:\n  x = [1,\n       2]\n";
        assert_eq!(f(hundida), "si verdadero:\n    x = [1,\n         2]\n");
    }

    #[test]
    fn es_idempotente_y_ajusta_los_bordes() {
        let src = "\n\n  \nimprimir(1)\r\n\n\n\n\nimprimir(2)   \n\n\n";
        let una = f(src);
        assert_eq!(una, "imprimir(1)\n\n\nimprimir(2)\n");
        assert_eq!(f(&una), una);
        assert_eq!(f(""), "");
        assert_eq!(f("# solo un comentario"), "# solo un comentario\n");
    }

    #[test]
    fn rechaza_programas_con_errores() {
        assert!(formatear("x = (1\n").is_err());
        assert!(formatear("si 1 +:\n    pasar\n").is_err());
    }
}
