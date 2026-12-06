//! Analizador léxico. Convierte el texto en tokens y, como Python, transforma la
//! sangría en tokens `Sangria`/`Desangria` usando una pila de niveles.

use crate::diagnostico::Diagnostico;
use std::fmt;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Entero(i64),
    Decimal(f64),
    Texto(String),
    /// Texto con `{expresiones}` dentro: `"Hola {nombre}"`.
    Interpolado(Vec<Parte>),
    Ident(String),
    // Palabras clave
    Importar, Const, Global, Func, Estructura, Enumeracion, Externa, Clase, Extiende, Cuando, Exportar, Segun, Caso, Devolver, Si, Sino, Mientras, Para, En, Romper, Continuar, Pasar,
    Verdadero, Falso, Y, O, No,
    // Símbolos
    ParenIzq, ParenDer, CorcheteIzq, CorcheteDer, LlaveIzq, LlaveDer, Coma, Punto, DosPuntos, Flecha,
    Mas, Menos, Por, Entre, EntreEntero, Modulo,
    Igual, MasIgual, MenosIgual, PorIgual, EntreIgual,
    IgualIgual, Distinto, Menor, MenorIgual, Mayor, MayorIgual,
    // Estructura
    NuevaLinea, Sangria, Desangria, Fin,
}

impl Tok {
    pub fn es_palabra_clave(&self) -> bool {
        use Tok::*;
        matches!(self, Importar | Const | Global | Func | Estructura | Enumeracion | Externa | Clase | Extiende | Cuando | Exportar | Segun | Caso | Devolver | Si | Sino | Mientras | Para | En | Romper | Continuar | Pasar
            | Verdadero | Falso | Y | O | No)
    }
}

impl fmt::Display for Tok {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use Tok::*;
        let s = match self {
            Entero(n) => return write!(f, "`{n}`"),
            Decimal(x) => return write!(f, "`{x}`"),
            Texto(_) | Interpolado(_) => "un texto",
            Ident(s) => return write!(f, "`{s}`"),
            Importar => "`importar`", Const => "`const`", Global => "`global`", Func => "`func`", Estructura => "`estructura`", Enumeracion => "`enumeracion`", Externa => "`externa`", Clase => "`clase`", Extiende => "`extiende`", Cuando => "`cuando`", Exportar => "`exportar`", Segun => "`segun`", Caso => "`caso`", Devolver => "`devolver`", Si => "`si`", Sino => "`sino`",
            Mientras => "`mientras`", Para => "`para`", En => "`en`", Romper => "`romper`",
            Continuar => "`continuar`", Pasar => "`pasar`", Verdadero => "`verdadero`",
            Falso => "`falso`", Y => "`y`", O => "`o`", No => "`no`",
            ParenIzq => "`(`", ParenDer => "`)`", CorcheteIzq => "`[`", CorcheteDer => "`]`", LlaveIzq => "`{`", LlaveDer => "`}`", Punto => "`.`", Coma => "`,`", DosPuntos => "`:`", Flecha => "`->`",
            Mas => "`+`", Menos => "`-`", Por => "`*`", Entre => "`/`", EntreEntero => "`//`",
            Modulo => "`%`", Igual => "`=`", MasIgual => "`+=`", MenosIgual => "`-=`",
            PorIgual => "`*=`", EntreIgual => "`/=`", IgualIgual => "`==`", Distinto => "`!=`",
            Menor => "`<`", MenorIgual => "`<=`", Mayor => "`>`", MayorIgual => "`>=`",
            NuevaLinea => "un salto de línea", Sangria => "una sangría",
            Desangria => "el fin del bloque", Fin => "el final del archivo",
        };
        f.write_str(s)
    }
}

/// Trozo de un texto interpolado: texto literal o los tokens de una expresión `{…}`.
#[derive(Debug, Clone, PartialEq)]
pub enum Parte {
    Lit(String),
    Expr(Vec<Token>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub span: Range<usize>,
}

fn palabra_clave(p: &str) -> Option<Tok> {
    use Tok::*;
    Some(match p {
        "importar" => Importar, "const" => Const, "global" => Global, "func" => Func, "estructura" => Estructura, "enumeracion" => Enumeracion, "externa" => Externa, "clase" => Clase, "extiende" => Extiende, "cuando" => Cuando, "exportar" => Exportar, "segun" => Segun, "caso" => Caso, "devolver" => Devolver, "si" => Si, "sino" => Sino,
        "mientras" => Mientras, "para" => Para, "en" => En, "romper" => Romper,
        "continuar" => Continuar, "pasar" => Pasar, "verdadero" => Verdadero,
        "falso" => Falso, "y" => Y, "o" => O, "no" => No,
        _ => return None,
    })
}

/// Tokeniza el código de dentro de `{…}` de un texto. `base` es la posición de `trozo` en el archivo,
/// para que los errores señalen el sitio exacto.
fn tokenizar_interpolacion(trozo: &str, base: usize, llaves: Range<usize>) -> Result<Vec<Token>, Diagnostico> {
    let sin_espacios = trozo.trim_start();
    let base = base + (trozo.len() - sin_espacios.len());
    if sin_espacios.trim().is_empty() {
        return Err(Diagnostico::new("expresión vacía dentro del texto", llaves, "aquí falta una expresión")
            .con_nota("para escribir una llave literal usa `{{` o `}}`"));
    }
    let desplazar = |r: Range<usize>| r.start + base..r.end + base;
    let mut toks = tokenizar(sin_espacios).map_err(|mut d| { d.span = desplazar(d.span.clone()); d })?;
    // También los tokens de los textos interpolados que haya dentro: si no, un error en `"{ "{x}" }"` señalaría otro sitio.
    desplazar_tokens(&mut toks, base);
    Ok(toks)
}

/// Mueve todas las posiciones `base` bytes hacia delante (para que cada archivo de un programa tenga las suyas).
pub fn desplazar_tokens(toks: &mut [Token], base: usize) {
    for t in toks {
        t.span = t.span.start + base..t.span.end + base;
        if let Tok::Interpolado(partes) = &mut t.tok {
            for p in partes {
                if let Parte::Expr(ts) = p {
                    desplazar_tokens(ts, base);
                }
            }
        }
    }
}

pub fn tokenizar(src: &str) -> Result<Vec<Token>, Diagnostico> {
    let cs: Vec<(usize, char)> = src.char_indices().collect();
    let n = cs.len();
    let pos = |i: usize| if i < n { cs[i].0 } else { src.len() };
    let mut toks: Vec<Token> = Vec::new();
    let mut pila = vec![0usize]; // niveles de sangría abiertos
    let mut parens = 0usize; // dentro de () y [] los saltos de línea no cuentan
    let mut inicio_linea = true;
    let mut i = 0;

    let ultima_es_fin_de_linea = |toks: &Vec<Token>| matches!(toks.last().map(|t| &t.tok), None | Some(Tok::NuevaLinea));

    while i < n {
        if inicio_linea && parens == 0 {
            let ini = i;
            let mut ancho = 0;
            while i < n && (cs[i].1 == ' ' || cs[i].1 == '\t') {
                ancho += if cs[i].1 == '\t' { 4 - ancho % 4 } else { 1 };
                i += 1;
            }
            if i >= n {
                break;
            }
            match cs[i].1 {
                // Líneas vacías o solo con comentario: no afectan a la sangría.
                '#' => {
                    while i < n && cs[i].1 != '\n' { i += 1; }
                    i += 1;
                    continue;
                }
                '\n' | '\r' => { i += 1; continue; }
                _ => {}
            }
            let span = pos(ini)..pos(i);
            if ancho > *pila.last().unwrap() {
                pila.push(ancho);
                toks.push(Token { tok: Tok::Sangria, span });
            } else {
                while ancho < *pila.last().unwrap() {
                    pila.pop();
                    toks.push(Token { tok: Tok::Desangria, span: span.clone() });
                }
                if ancho != *pila.last().unwrap() {
                    return Err(Diagnostico::new("sangría inconsistente", span, "este nivel de sangría no coincide con ningún bloque anterior")
                        .con_nota("usa siempre la misma cantidad de espacios por nivel (se recomiendan 4)"));
                }
            }
            inicio_linea = false;
        }

        let c = cs[i].1;
        let ini = i;
        match c {
            ' ' | '\t' | '\r' => i += 1,
            '#' => while i < n && cs[i].1 != '\n' { i += 1; },
            '\n' => {
                if parens == 0 {
                    if !ultima_es_fin_de_linea(&toks) {
                        toks.push(Token { tok: Tok::NuevaLinea, span: pos(i)..pos(i) + 1 });
                    }
                    inicio_linea = true;
                }
                i += 1;
            }
            '0'..='9' => {
                while i < n && (cs[i].1.is_ascii_digit() || cs[i].1 == '_') { i += 1; }
                let mut es_decimal = false;
                if i + 1 < n && cs[i].1 == '.' && cs[i + 1].1.is_ascii_digit() {
                    es_decimal = true;
                    i += 1;
                    while i < n && (cs[i].1.is_ascii_digit() || cs[i].1 == '_') { i += 1; }
                }
                // Exponente: `1e18`, `2.5E-3`. Sin dígitos detrás, la `e` no forma parte del número.
                if i < n && matches!(cs[i].1, 'e' | 'E') {
                    let mut j = i + 1;
                    if j < n && matches!(cs[j].1, '+' | '-') { j += 1; }
                    if j < n && cs[j].1.is_ascii_digit() {
                        while j < n && cs[j].1.is_ascii_digit() { j += 1; }
                        (i, es_decimal) = (j, true);
                    }
                }
                let span = pos(ini)..pos(i);
                let txt = src[span.clone()].replace('_', "");
                let tok = if es_decimal {
                    let x: f64 = txt.parse().expect("decimal validado por el lexer");
                    if !x.is_finite() {
                        return Err(Diagnostico::new("número demasiado grande", span, "no cabe en un decimal de 64 bits"));
                    }
                    Tok::Decimal(x)
                } else {
                    Tok::Entero(txt.parse().map_err(|_| {
                        Diagnostico::new("número demasiado grande", span.clone(), "no cabe en un entero de 64 bits")
                    })?)
                };
                toks.push(Token { tok, span });
            }
            '"' | '\'' => {
                let comilla = c;
                i += 1;
                let mut s = String::new();
                let mut partes: Vec<Parte> = Vec::new();
                loop {
                    if i >= n || cs[i].1 == '\n' {
                        return Err(Diagnostico::new("texto sin cerrar", pos(ini)..pos(i), format!("falta la comilla de cierre {comilla}")));
                    }
                    let ch = cs[i].1;
                    if ch == comilla {
                        i += 1;
                        break;
                    }
                    let sig = if i + 1 < n { cs[i + 1].1 } else { '\0' };
                    // `{{` y `}}` son llaves literales; `{expresión}` se interpola.
                    if (ch == '{' || ch == '}') && sig == ch {
                        s.push(ch);
                        i += 2;
                        continue;
                    }
                    if ch == '}' {
                        return Err(Diagnostico::new("llave `}` sin pareja", pos(i)..pos(i + 1), "no hay ninguna `{` abierta")
                            .con_nota("para escribir una llave literal usa `}}`"));
                    }
                    if ch == '{' {
                        let abre = i;
                        i += 1;
                        let (mut profundidad, mut dentro) = (1, None::<char>);
                        while profundidad > 0 {
                            if i >= n || cs[i].1 == '\n' {
                                return Err(Diagnostico::new("falta cerrar la llave `{` del texto", pos(abre)..pos(abre + 1), "esta llave no se cierra")
                                    .con_nota("para escribir una llave literal usa `{{`"));
                            }
                            match (dentro, cs[i].1) {
                                (Some(_), '\\') => i += 1, // dentro de un texto anidado, salta el carácter escapado
                                (Some(q), c) if c == q => dentro = None,
                                (Some(_), _) => {}
                                (None, '"' | '\'') => dentro = Some(cs[i].1),
                                (None, '{') => profundidad += 1,
                                (None, '}') => profundidad -= 1,
                                _ => {}
                            }
                            i += 1;
                        }
                        if !s.is_empty() {
                            partes.push(Parte::Lit(std::mem::take(&mut s)));
                        }
                        let interior = pos(abre + 1)..pos(i - 1);
                        partes.push(Parte::Expr(tokenizar_interpolacion(&src[interior.clone()], interior.start, pos(abre)..pos(i))?));
                        continue;
                    }
                    if ch == '\\' && i + 1 < n && cs[i + 1].1 != '\n' {
                        let esc = cs[i + 1].1;
                        s.push(match esc {
                            'n' => '\n', 't' => '\t', 'r' => '\r', '\\' => '\\', '"' => '"', '\'' => '\'', '0' => '\0',
                            otro => return Err(Diagnostico::new(
                                format!("secuencia de escape desconocida `\\{otro}`"),
                                pos(i)..pos(i + 2), "no es una secuencia válida",
                            ).con_nota("las secuencias válidas son \\n \\t \\r \\\\ \\\" \\' \\0")),
                        });
                        i += 2;
                        continue;
                    }
                    s.push(ch);
                    i += 1;
                }
                let tok = if partes.is_empty() {
                    Tok::Texto(s)
                } else {
                    if !s.is_empty() {
                        partes.push(Parte::Lit(s));
                    }
                    Tok::Interpolado(partes)
                };
                toks.push(Token { tok, span: pos(ini)..pos(i) });
            }
            c if c.is_alphabetic() || c == '_' => {
                while i < n && (cs[i].1.is_alphanumeric() || cs[i].1 == '_') { i += 1; }
                let span = pos(ini)..pos(i);
                let palabra = &src[span.clone()];
                let tok = palabra_clave(palabra).unwrap_or_else(|| Tok::Ident(palabra.to_string()));
                toks.push(Token { tok, span });
            }
            _ => {
                let sig = if i + 1 < n { cs[i + 1].1 } else { '\0' };
                use Tok::*;
                let (tok, largo) = match (c, sig) {
                    ('-', '>') => (Flecha, 2), ('=', '=') => (IgualIgual, 2), ('!', '=') => (Distinto, 2),
                    ('<', '=') => (MenorIgual, 2), ('>', '=') => (MayorIgual, 2), ('+', '=') => (MasIgual, 2),
                    ('-', '=') => (MenosIgual, 2), ('*', '=') => (PorIgual, 2), ('/', '/') => (EntreEntero, 2),
                    ('/', '=') => (EntreIgual, 2),
                    ('(', _) => (ParenIzq, 1), (')', _) => (ParenDer, 1), (',', _) => (Coma, 1),
                    ('[', _) => (CorcheteIzq, 1), (']', _) => (CorcheteDer, 1), ('{', _) => (LlaveIzq, 1), ('}', _) => (LlaveDer, 1), ('.', _) => (Punto, 1),
                    (':', _) => (DosPuntos, 1), ('+', _) => (Mas, 1), ('-', _) => (Menos, 1),
                    ('*', _) => (Por, 1), ('/', _) => (Entre, 1), ('%', _) => (Modulo, 1),
                    ('=', _) => (Igual, 1), ('<', _) => (Menor, 1), ('>', _) => (Mayor, 1),
                    _ => return Err(Diagnostico::new(format!("carácter inesperado `{c}`"), pos(i)..pos(i + 1), "Rau no reconoce este símbolo")),
                };
                match tok {
                    ParenIzq | CorcheteIzq | LlaveIzq => parens += 1,
                    ParenDer | CorcheteDer | LlaveDer => parens = parens.saturating_sub(1),
                    _ => {}
                }
                i += largo;
                toks.push(Token { tok, span: pos(ini)..pos(i) });
            }
        }
    }

    if !ultima_es_fin_de_linea(&toks) {
        toks.push(Token { tok: Tok::NuevaLinea, span: src.len()..src.len() });
    }
    while pila.len() > 1 {
        pila.pop();
        toks.push(Token { tok: Tok::Desangria, span: src.len()..src.len() });
    }
    toks.push(Token { tok: Tok::Fin, span: src.len()..src.len() });
    Ok(toks)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn tipos(src: &str) -> Vec<Tok> {
        tokenizar(src).unwrap().into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn sangria_genera_bloques() {
        use Tok::*;
        let t = tipos("si x:\n    y_1 = 1\n\n    # comentario\nz = 2\n");
        assert_eq!(t, vec![
            Si, Ident("x".into()), DosPuntos, NuevaLinea,
            Sangria, Ident("y_1".into()), Igual, Entero(1), NuevaLinea,
            Desangria, Ident("z".into()), Igual, Entero(2), NuevaLinea, Fin,
        ]);
    }

    #[test]
    fn identificadores_con_tildes_y_enie() {
        assert_eq!(tipos("año_número")[0], Tok::Ident("año_número".into()));
    }

    #[test]
    fn saltos_dentro_de_parentesis_se_ignoran() {
        let t = tipos("f(1,\n  2)\n");
        assert!(!t.contains(&Tok::Sangria));
        assert_eq!(t.iter().filter(|t| **t == Tok::NuevaLinea).count(), 1);
    }

    #[test]
    fn texto_sin_llaves_sigue_siendo_texto_simple() {
        assert_eq!(tipos("\"hola\" 'adiós'")[..2], [Tok::Texto("hola".into()), Tok::Texto("adiós".into())]);
    }

    #[test]
    fn numeros_con_exponente() {
        assert_eq!(tipos("1e3 2.5E-2 4e+1")[..3], [Tok::Decimal(1000.0), Tok::Decimal(0.025), Tok::Decimal(40.0)]);
        // Sin dígitos detrás, la `e` es otro token.
        assert_eq!(tipos("2e")[..2], [Tok::Entero(2), Tok::Ident("e".into())]);
        assert!(tokenizar("1e999").is_err());
    }

    #[test]
    fn llaves_dobles_son_llaves_literales() {
        assert_eq!(tipos("\"{{a}}\"")[0], Tok::Texto("{a}".into()));
    }

    #[test]
    fn interpolacion_separa_texto_y_expresiones_con_su_posicion() {
        let src = "\"a{ x + 1 }b\"";
        let Tok::Interpolado(partes) = &tokenizar(src).unwrap()[0].tok else { panic!("no es interpolado") };
        assert_eq!(partes.len(), 3);
        assert_eq!(partes[0], Parte::Lit("a".into()));
        assert_eq!(partes[2], Parte::Lit("b".into()));
        let Parte::Expr(toks) = &partes[1] else { panic!("falta la expresión") };
        // Los tokens de dentro conservan su posición en el archivo.
        assert_eq!(&src[toks[0].span.clone()], "x");
        assert_eq!(&src[toks[2].span.clone()], "1");
    }

    #[test]
    fn interpolacion_dentro_de_otra_conserva_su_posicion() {
        let src = "\"{ \"{ 'x{y}' }\" }\"";
        let mut toks = tokenizar(src).unwrap();
        // Tres niveles: en cada uno, el primer token es un texto interpolado con una expresión.
        for _ in 0..3 {
            let Tok::Interpolado(partes) = toks.remove(0).tok else { panic!("no es interpolado") };
            toks = partes.into_iter().find_map(|p| if let Parte::Expr(t) = p { Some(t) } else { None }).unwrap();
        }
        assert_eq!(&src[toks[0].span.clone()], "y");
    }

    #[test]
    fn llaves_sin_pareja_son_error() {
        for src in ["\"{\"", "\"}\"", "\"{}\"", "\"{ }\"", "\"{x\""] {
            assert!(tokenizar(src).is_err(), "`{src}` debería fallar");
        }
    }

    #[test]
    fn barra_al_final_de_linea_deja_el_texto_sin_cerrar() {
        let e = tokenizar("\"abc\\\n\"").unwrap_err();
        assert_eq!(e.mensaje, "texto sin cerrar");
    }

    #[test]
    fn el_retorno_de_carro_es_un_escape_valido() {
        let t = tokenizar("\"a\\r\\nb\"").unwrap();
        assert!(matches!(&t[0].tok, Tok::Texto(s) if s == "a\r\nb"), "{t:?}");
    }

    #[test]
    fn sangria_inconsistente_es_error() {
        assert!(tokenizar("si x:\n        a = 1\n    b = 2\n").is_err());
    }
}
