//! Parser de descenso recursivo escrito a mano: más rápido que un generador y
//! permite mensajes de error pensados para personas.

use crate::ast::*;
use crate::diagnostico::Diagnostico;
use crate::lexer::{Parte, Tok, Token};

type R<T> = Result<T, Diagnostico>;

pub fn parsear(toks: Vec<Token>) -> R<Programa> {
    Parser { toks, pos: 0 }.programa()
}

struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

fn binaria(op: OpBin, a: Expr, b: Expr) -> Expr {
    let span = a.span.start..b.span.end;
    Expr { kind: ExprK::Binaria(op, Box::new(a), Box::new(b)), span }
}

/// Quien llama a una variable `y` o `en` choca con una palabra reservada: se lo explicamos.
fn con_nota_reservada(d: Diagnostico, t: &Tok) -> Diagnostico {
    if matches!(t, Tok::Sino) {
        d.con_nota("`sino` va justo después del bloque de un `si`, con su misma sangría (es una palabra reservada: no sirve como nombre)")
    } else if matches!(t, Tok::Caso) {
        d.con_nota("`caso` va dentro de un `segun` (es una palabra reservada: no sirve como nombre)")
    } else if t.es_palabra_clave() {
        d.con_nota(format!("{t} es una palabra reservada de Rau y no se puede usar como nombre; elige otra (por ejemplo `{0}_1` o un nombre más descriptivo)", t.to_string().trim_matches('`')))
    } else {
        d
    }
}

fn op_comparacion(t: &Tok) -> Option<OpBin> {
    Some(match t {
        Tok::IgualIgual => OpBin::Igual,
        Tok::Distinto => OpBin::Distinto,
        Tok::Menor => OpBin::Menor,
        Tok::MenorIgual => OpBin::MenorIg,
        Tok::Mayor => OpBin::Mayor,
        Tok::MayorIgual => OpBin::MayorIg,
        _ => return None,
    })
}

impl Parser {
    fn ver(&self) -> &Tok {
        &self.toks[self.pos].tok
    }

    fn ver_en(&self, k: usize) -> &Tok {
        &self.toks[(self.pos + k).min(self.toks.len() - 1)].tok
    }

    fn span(&self) -> Span {
        self.toks[self.pos].span.clone()
    }

    fn es(&self, t: &Tok) -> bool {
        self.ver() == t
    }

    fn avanzar(&mut self) -> Token {
        let t = self.toks[self.pos].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn error_esperado(&self, que: &str) -> Diagnostico {
        let t = &self.toks[self.pos];
        Diagnostico::new(format!("se esperaba {que}, pero se encontró {}", t.tok), t.span.clone(), format!("aquí se esperaba {que}"))
    }

    fn esperar(&mut self, t: Tok, que: &str) -> R<Token> {
        if self.es(&t) { Ok(self.avanzar()) } else { Err(self.error_esperado(que)) }
    }

    fn fin_linea(&mut self) -> R<()> {
        self.esperar(Tok::NuevaLinea, "el final de la línea").map(|_| ())
    }

    fn ident(&mut self, que: &str) -> R<(String, Span)> {
        match self.ver().clone() {
            Tok::Ident(s) => Ok((s, self.avanzar().span)),
            otro => Err(con_nota_reservada(self.error_esperado(que), &otro)),
        }
    }

    /// Un nombre de campo, método o propiedad: además de los identificadores valen `y` y `o`, que fuera de una
    /// expresión no pueden confundirse con los operadores (`punto.y`, `campo y: decimal`).
    fn ident_miembro(&mut self, que: &str) -> R<(String, Span)> {
        match self.ver() {
            Tok::Y => Ok(("y".into(), self.avanzar().span)),
            Tok::O => Ok(("o".into(), self.avanzar().span)),
            _ => self.ident(que),
        }
    }

    fn tipo(&mut self) -> R<TipoAnot> {
        self.tipo_de("un tipo (entero, decimal, texto, booleano o lista[...])")
    }

    fn tipo_de(&mut self, que: &str) -> R<TipoAnot> {
        let (mut nombre, mut span) = self.ident(que)?;
        // `modulo.Tipo`: un tipo de un módulo importado.
        if self.es(&Tok::Punto) {
            self.avanzar();
            let (miembro, mspan) = self.ident("el nombre del tipo")?;
            return Ok(TipoAnot { nombre: format!("{nombre}.{miembro}"), span: span.start..mspan.end });
        }
        if nombre == "diccionario" && self.es(&Tok::CorcheteIzq) {
            self.avanzar();
            let clave = self.tipo_de("el tipo de las claves del diccionario")?;
            self.esperar(Tok::Coma, "`,` entre el tipo de la clave y el del valor")?;
            let valor = self.tipo_de("el tipo de los valores del diccionario")?;
            let fin = self.esperar(Tok::CorcheteDer, "`]`")?.span.end;
            return Ok(TipoAnot { nombre: format!("diccionario[{}, {}]", clave.nombre, valor.nombre), span: span.start..fin });
        }
        // `lista[entero]` y `lista[lista[entero]]` viajan como un solo nombre; la semántica lo interpreta.
        if nombre == "lista" && self.es(&Tok::CorcheteIzq) {
            self.avanzar();
            let elemento = self.tipo_de("el tipo de los elementos de la lista")?;
            let fin = self.esperar(Tok::CorcheteDer, "`]`")?.span.end;
            nombre = format!("lista[{}]", elemento.nombre);
            span = span.start..fin;
        }
        Ok(TipoAnot { nombre, span })
    }

    // ---------- Nivel superior ----------

    fn programa(&mut self) -> R<Programa> {
        let mut importaciones = Vec::new();
        let mut constantes = Vec::new();
        let mut globales = Vec::new();
        let mut estructuras = Vec::new();
        let mut enumeraciones = Vec::new();
        let mut funciones = Vec::new();
        let mut externas = Vec::new();
        let mut clases = Vec::new();
        let mut sentencias = Vec::new();
        loop {
            match self.ver() {
                Tok::Fin => break,
                Tok::NuevaLinea => { self.avanzar(); }
                Tok::Importar => importaciones.push(self.importar()?),
                Tok::Const => constantes.push(self.declaracion("constante", "const")?),
                Tok::Global => globales.push(self.declaracion("variable global", "global")?),
                Tok::Estructura => estructuras.push(self.estructura()?),
                Tok::Enumeracion => enumeraciones.push(self.enumeracion()?),
                Tok::Func => funciones.push(self.funcion(None)?),
                Tok::Externa => externas.push(self.externa()?),
                Tok::Clase => clases.push(self.clase()?),
                Tok::Cuando | Tok::Exportar => {
                    return Err(Diagnostico::new(format!("{} solo puede ir dentro de una clase", self.ver()), self.span(), "fuera de una clase")
                        .con_nota("ejemplo:\n    clase Jugador extiende Nodo:\n        cuando empieza():\n            mostrar(\"hola\")"));
                }
                _ => sentencias.push(self.sentencia()?),
            }
        }
        Ok(Programa { importaciones, constantes, globales, modulos: Vec::new(), estructuras, enumeraciones, funciones, externas, clases, sentencias })
    }

    /// `importar nombre` o `importar carpeta.nombre`.
    fn importar(&mut self) -> R<Importacion> {
        let ini = self.avanzar().span.start;
        let (primero, mut fin) = self.ident("el nombre del módulo")?;
        let mut partes = vec![primero];
        while self.es(&Tok::Punto) {
            self.avanzar();
            let (n, span) = self.ident("el nombre del módulo")?;
            fin = span;
            partes.push(n);
        }
        self.fin_linea()?;
        Ok(Importacion { nombre: partes.join("."), ruta: partes.join("/") + ".rau", span: ini..fin.end })
    }

    /// `const NOMBRE = valor` o `global nombre: tipo = valor`; `que` y `palabra` solo cambian los mensajes.
    fn declaracion(&mut self, que: &str, palabra: &str) -> R<Constante> {
        self.avanzar(); // const o global
        let (nombre, nombre_span) = self.ident(&format!("el nombre de la {que}"))?;
        let tipo = if self.es(&Tok::DosPuntos) {
            self.avanzar();
            Some(self.tipo()?)
        } else {
            None
        };
        if !self.es(&Tok::Igual) {
            return Err(Diagnostico::new(format!("a la {que} `{nombre}` le falta su valor"), nombre_span, "añade `= valor`")
                .con_nota(format!("por ejemplo: `{palabra} {nombre} = 100`")));
        }
        self.avanzar();
        let valor = self.expr()?;
        self.fin_linea()?;
        Ok(Constante { nombre, nombre_span, tipo, valor })
    }

    /// `Nombre` o `Tipo.nombre` (métodos y propiedades externos).
    fn nombre_con_punto(&mut self, que: &str) -> R<(String, Span)> {
        let (mut nombre, mut span) = self.ident(que)?;
        if self.es(&Tok::Punto) {
            self.avanzar();
            let (n, s) = self.ident_miembro(que)?;
            nombre = format!("{nombre}.{n}");
            span = span.start..s.end;
        }
        Ok((nombre, span))
    }

    /// Parámetros con tipo entre paréntesis. Si `metodo`, el primero es `este` sin tipo.
    fn params_con_tipo(&mut self, metodo: bool) -> R<Vec<Param>> {
        self.esperar(Tok::ParenIzq, "`(`")?;
        let mut params = Vec::new();
        while !self.es(&Tok::ParenDer) {
            // En una declaración (externa o variante) los nombres solo documentan: `y` también vale.
            let (n, span) = self.ident_miembro("el nombre de un parámetro")?;
            if metodo && params.is_empty() && !self.es(&Tok::DosPuntos) {
                params.push(Param { nombre: n, tipo: TipoAnot { nombre: String::new(), span: span.clone() }, span });
            } else {
                if !self.es(&Tok::DosPuntos) {
                    return Err(Diagnostico::new(format!("al parámetro `{n}` le falta el tipo"), span, "añade su tipo")
                        .con_nota(format!("por ejemplo: `{n}: decimal`")));
                }
                self.avanzar();
                let tipo = self.tipo()?;
                params.push(Param { nombre: n, tipo, span });
            }
            if self.es(&Tok::Coma) { self.avanzar(); } else { break; }
        }
        self.esperar(Tok::ParenDer, "`)`")?;
        Ok(params)
    }

    /// `externa tipo|func|propiedad|evento ...` (una línea; `externa func` puede llevar cuerpo).
    fn externa(&mut self) -> R<Externa> {
        self.avanzar(); // externa
        // `externa "user32.dll" func ...`: una función de una biblioteca del sistema (ver `docs/NATIVO.md`).
        let biblioteca = if let Tok::Texto(s) = self.ver().clone() {
            self.avanzar();
            if !self.es(&Tok::Func) {
                return Err(self.error_esperado("`func`").con_nota("una biblioteca solo da funciones: `externa \"user32.dll\" func MessageBoxW(...)`"));
            }
            Some(s).filter(|s| !s.is_empty())
        } else {
            None
        };
        let clase = match self.ver().clone() {
            Tok::Func => { self.avanzar(); "func" }
            Tok::Ident(s) if matches!(s.as_str(), "tipo" | "propiedad" | "evento") => {
                self.avanzar();
                if s == "tipo" { "tipo" } else if s == "propiedad" { "propiedad" } else { "evento" }
            }
            _ => {
                return Err(self.error_esperado("`tipo`, `func`, `propiedad` o `evento`")
                    .con_nota("ejemplos: `externa tipo Nodo`, `externa func se_pulsa(accion: texto) -> booleano`, `externa propiedad Nodo.x: decimal`"));
            }
        };
        let (nombre, nombre_span) = if clase == "func" || clase == "propiedad" { self.nombre_con_punto("un nombre")? } else { self.ident("un nombre")? };
        if biblioteca.is_some() && nombre.contains('.') {
            return Err(Diagnostico::new("una función de una biblioteca no es un método", nombre_span, "quita el tipo"));
        }
        let kind = match clase {
            "tipo" => {
                let base = if self.es(&Tok::Extiende) {
                    self.avanzar();
                    Some(self.ident("el tipo base")?)
                } else {
                    None
                };
                ExternaK::Tipo { base }
            }
            "func" => {
                let params = self.params_con_tipo(nombre.contains('.'))?;
                let retorno = if self.es(&Tok::Flecha) {
                    self.avanzar();
                    Some(self.tipo()?)
                } else {
                    None
                };
                // `externa func ...:` con cuerpo: la implementa el programa (ver `docs/NATIVO.md`).
                if self.es(&Tok::DosPuntos) {
                    if biblioteca.is_some() {
                        return Err(Diagnostico::new("una función de una biblioteca no tiene cuerpo: la da la DLL", nombre_span, "quita el cuerpo"));
                    }
                    let cuerpo = Some(self.bloque()?);
                    return Ok(Externa { nombre, nombre_span, kind: ExternaK::Func { params, retorno, biblioteca, cuerpo } });
                }
                ExternaK::Func { params, retorno, biblioteca, cuerpo: None }
            }
            "propiedad" => {
                if !nombre.contains('.') {
                    return Err(Diagnostico::new("una propiedad externa pertenece a un tipo", nombre_span, "escribe `Tipo.nombre`")
                        .con_nota("por ejemplo: `externa propiedad Nodo.x: decimal`"));
                }
                self.esperar(Tok::DosPuntos, "`:` y el tipo de la propiedad")?;
                ExternaK::Propiedad(self.tipo()?)
            }
            _ => ExternaK::Evento(self.params_con_tipo(false)?),
        };
        self.fin_linea()?;
        Ok(Externa { nombre, nombre_span, kind })
    }

    /// `clase Nombre extiende Base:` con campos (`[exportar] nombre[: tipo] = valor`), `cuando` y `func`.
    fn clase(&mut self) -> R<Clase> {
        self.avanzar(); // clase
        let (nombre, nombre_span) = self.ident("el nombre de la clase")?;
        let base = if self.es(&Tok::Extiende) {
            self.avanzar();
            Some(self.ident("el tipo que extiende la clase")?)
        } else {
            None
        };
        self.esperar(Tok::DosPuntos, "`:` antes del bloque")?;
        self.esperar(Tok::NuevaLinea, "un salto de línea después de `:`")?;
        if !self.es(&Tok::Sangria) {
            return Err(self.error_esperado("el bloque de la clase, con sangría"));
        }
        self.avanzar();
        let (mut campos, mut eventos, mut metodos) = (Vec::new(), Vec::new(), Vec::new());
        while !self.es(&Tok::Desangria) && !self.es(&Tok::Fin) {
            match self.ver().clone() {
                Tok::NuevaLinea => { self.avanzar(); }
                // Una clase vacía (como en Python): `pasar` no añade nada.
                Tok::Pasar => { self.avanzar(); self.fin_linea()?; }
                Tok::Func => {
                    let mut f = self.funcion(None)?;
                    let span = f.nombre_span.clone();
                    f.params.insert(0, Param { nombre: "este".into(), tipo: TipoAnot { nombre: nombre.clone(), span: span.clone() }, span });
                    f.nombre = format!("{nombre}.{}", f.nombre);
                    metodos.push(f);
                }
                Tok::Cuando => {
                    self.avanzar();
                    let (evento, evento_span) = self.ident("el nombre del evento")?;
                    self.esperar(Tok::ParenIzq, "`(`")?;
                    let mut params = Vec::new();
                    while !self.es(&Tok::ParenDer) {
                        params.push(self.expr()?);
                        if self.es(&Tok::Coma) { self.avanzar(); } else { break; }
                    }
                    self.esperar(Tok::ParenDer, "`)`")?;
                    eventos.push(Cuando { evento, evento_span, params, cuerpo: self.bloque()? });
                }
                Tok::Exportar | Tok::Ident(_) => {
                    let exportar = self.es(&Tok::Exportar);
                    if exportar {
                        self.avanzar();
                    }
                    let (n, span) = self.ident("el nombre de un campo")?;
                    let tipo = if self.es(&Tok::DosPuntos) {
                        self.avanzar();
                        Some(self.tipo()?)
                    } else {
                        None
                    };
                    if !self.es(&Tok::Igual) {
                        return Err(Diagnostico::new(format!("al campo `{n}` le falta su valor inicial"), span, "añade `= valor`")
                            .con_nota(format!("por ejemplo: `{n} = 0`")));
                    }
                    self.avanzar();
                    let valor = self.expr()?;
                    self.fin_linea()?;
                    campos.push(CampoClase { nombre: n, span, exportar, tipo, valor });
                }
                otro => {
                    let d = Diagnostico::new("dentro de una clase solo caben campos, `cuando`, `func` y `pasar`", self.span(), "aquí no")
                        .con_nota("ejemplo: `vida = 3`, `cuando empieza():` o `func curar(n: entero):`");
                    return Err(con_nota_reservada(d, &otro));
                }
            }
        }
        if self.es(&Tok::Desangria) {
            self.avanzar();
        }
        Ok(Clase { nombre, nombre_span, base, campos, eventos, metodos })
    }

    /// `enumeracion Nombre:` con una variante por línea.
    fn enumeracion(&mut self) -> R<Enumeracion> {
        self.avanzar(); // enumeracion
        let (nombre, nombre_span) = self.ident("el nombre de la enumeración")?;
        self.esperar(Tok::DosPuntos, "`:` antes del bloque")?;
        self.esperar(Tok::NuevaLinea, "un salto de línea después de `:`")?;
        if !self.es(&Tok::Sangria) {
            return Err(self.error_esperado("las variantes de la enumeración, con sangría")
                .con_nota("ejemplo:\n    enumeracion Color:\n        rojo\n        verde"));
        }
        self.avanzar();
        let (mut variantes, mut datos) = (Vec::new(), Vec::new());
        while !self.es(&Tok::Desangria) && !self.es(&Tok::Fin) {
            if self.es(&Tok::NuevaLinea) {
                self.avanzar();
                continue;
            }
            let (v, span) = self.ident("el nombre de una variante")?;
            // `circulo(radio: decimal)`: los datos de la variante, con nombre y tipo, como los parámetros de una función.
            let mut campos = Vec::new();
            if self.es(&Tok::ParenIzq) {
                self.avanzar();
                while !self.es(&Tok::ParenDer) {
                    let (n, nspan) = self.ident("el nombre de un dato de la variante")?;
                    if !self.es(&Tok::DosPuntos) {
                        return Err(Diagnostico::new(format!("al dato `{n}` le falta el tipo"), nspan, "añade su tipo")
                            .con_nota(format!("por ejemplo: `{v}({n}: decimal)`")));
                    }
                    self.avanzar();
                    let tipo = self.tipo()?;
                    campos.push(Param { nombre: n, tipo, span: nspan });
                    if self.es(&Tok::Coma) { self.avanzar(); } else { break; }
                }
                self.esperar(Tok::ParenDer, "`)`")?;
                if campos.is_empty() {
                    return Err(Diagnostico::new(format!("la variante `{v}` tiene paréntesis pero ningún dato"), span, "quita los paréntesis")
                        .con_nota("una variante sin datos se escribe solo con su nombre"));
                }
            }
            variantes.push((v, span));
            datos.push(campos);
            self.fin_linea()?;
        }
        if self.es(&Tok::Desangria) {
            self.avanzar();
        }
        if variantes.is_empty() {
            return Err(Diagnostico::new(format!("la enumeración `{nombre}` no tiene variantes"), nombre_span, "añade al menos una"));
        }
        Ok(Enumeracion { nombre, nombre_span, variantes, datos })
    }

    /// `segun x:` con ramas `caso a, b:` y un `sino:` final opcional.
    fn segun(&mut self) -> R<SentenciaK> {
        self.avanzar(); // segun
        let sujeto = self.expr()?;
        self.esperar(Tok::DosPuntos, "`:` antes de los casos")?;
        self.esperar(Tok::NuevaLinea, "un salto de línea después de `:`")?;
        if !self.es(&Tok::Sangria) {
            return Err(self.error_esperado("los `caso`, con sangría"));
        }
        self.avanzar();
        let (mut casos, mut sino) = (Vec::new(), None);
        while !self.es(&Tok::Desangria) && !self.es(&Tok::Fin) {
            match self.ver() {
                Tok::NuevaLinea => { self.avanzar(); }
                Tok::Caso if sino.is_none() => {
                    self.avanzar();
                    let mut patrones = vec![self.expr()?];
                    while self.es(&Tok::Coma) {
                        self.avanzar();
                        patrones.push(self.expr()?);
                    }
                    casos.push(Caso { patrones, cuerpo: self.bloque()? });
                }
                Tok::Sino if sino.is_none() => {
                    self.avanzar();
                    sino = Some(self.bloque()?);
                }
                _ => {
                    let d = if sino.is_some() {
                        Diagnostico::new("después de `sino` no puede haber más casos", self.span(), "`sino` debe ser lo último del `segun`")
                    } else {
                        Diagnostico::new("dentro de un `segun` solo caben `caso` y `sino`", self.span(), "aquí se esperaba `caso valor:` o `sino:`")
                    };
                    return Err(d);
                }
            }
        }
        if self.es(&Tok::Desangria) {
            self.avanzar();
        }
        if casos.is_empty() {
            return Err(Diagnostico::new("un `segun` necesita al menos un `caso`", sujeto.span, "añade `caso valor:` debajo"));
        }
        Ok(SentenciaK::Segun { sujeto, casos, sino })
    }

    /// `estructura Nombre:` con campos (`x: entero`) y métodos (`func ...`) en su bloque.
    fn estructura(&mut self) -> R<Estructura> {
        self.avanzar(); // estructura
        let (nombre, nombre_span) = self.ident("el nombre de la estructura")?;
        self.esperar(Tok::DosPuntos, "`:` antes del bloque")?;
        self.esperar(Tok::NuevaLinea, "un salto de línea después de `:`")?;
        if !self.es(&Tok::Sangria) {
            return Err(self.error_esperado("el bloque de la estructura, con sangría"));
        }
        self.avanzar();
        let (mut campos, mut metodos) = (Vec::new(), Vec::new());
        while !self.es(&Tok::Desangria) && !self.es(&Tok::Fin) {
            match self.ver().clone() {
                Tok::NuevaLinea => { self.avanzar(); }
                Tok::Pasar => { self.avanzar(); self.fin_linea()?; }
                Tok::Func => {
                    let mut f = self.funcion(Some(&nombre))?;
                    f.nombre = format!("{nombre}.{}", f.nombre);
                    metodos.push(f);
                }
                Tok::Ident(_) | Tok::Y | Tok::O => {
                    let (n, span) = self.ident_miembro("el nombre de un campo")?;
                    if !self.es(&Tok::DosPuntos) {
                        return Err(Diagnostico::new(format!("al campo `{n}` le falta el tipo"), span, "añade su tipo")
                            .con_nota(format!("por ejemplo: `{n}: entero`")));
                    }
                    self.avanzar();
                    let tipo = self.tipo()?;
                    self.fin_linea()?;
                    campos.push(Param { nombre: n, tipo, span });
                }
                otro => {
                    let d = Diagnostico::new("dentro de una estructura solo caben campos y métodos", self.span(), "aquí se esperaba `nombre: tipo` o `func`")
                        .con_nota("ejemplo: `x: entero` o `func mover(este, dx: entero):`");
                    return Err(con_nota_reservada(d, &otro));
                }
            }
        }
        if self.es(&Tok::Desangria) {
            self.avanzar();
        }
        Ok(Estructura { nombre, nombre_span, campos, metodos })
    }

    /// `propietario` es la estructura a la que pertenece un método: su primer parámetro no lleva tipo.
    fn funcion(&mut self, propietario: Option<&str>) -> R<Funcion> {
        self.avanzar(); // func
        let (nombre, nombre_span) = self.ident("el nombre de la función")?;
        self.esperar(Tok::ParenIzq, "`(`")?;
        let mut params = Vec::new();
        while !self.es(&Tok::ParenDer) {
            let (n, span) = self.ident("el nombre de un parámetro")?;
            if let (Some(dueno), true, false) = (propietario, params.is_empty(), self.es(&Tok::DosPuntos)) {
                params.push(Param { nombre: n, tipo: TipoAnot { nombre: dueno.to_string(), span: span.clone() }, span });
                if self.es(&Tok::Coma) { self.avanzar(); continue; } else { break; }
            }
            if !self.es(&Tok::DosPuntos) {
                return Err(Diagnostico::new(format!("al parámetro `{n}` le falta el tipo"), span, "añade su tipo")
                    .con_nota(format!("por ejemplo: `{n}: entero`. Los tipos de los parámetros hacen que Rau sea rápido")));
            }
            self.avanzar();
            let tipo = self.tipo()?;
            params.push(Param { nombre: n, tipo, span });
            if self.es(&Tok::Coma) { self.avanzar(); } else { break; }
        }
        self.esperar(Tok::ParenDer, "`)`")?;
        let retorno = if self.es(&Tok::Flecha) {
            self.avanzar();
            Some(self.tipo()?)
        } else {
            None
        };
        let cuerpo = self.bloque()?;
        Ok(Funcion { nombre, nombre_span, params, retorno, cuerpo })
    }

    fn bloque(&mut self) -> R<Vec<Sentencia>> {
        self.esperar(Tok::DosPuntos, "`:` antes del bloque")?;
        self.esperar(Tok::NuevaLinea, "un salto de línea después de `:`")?;
        if !self.es(&Tok::Sangria) {
            return Err(self.error_esperado("un bloque con sangría")
                .con_nota("las líneas del bloque deben tener más sangría que la línea que termina en `:`"));
        }
        self.avanzar();
        let mut cuerpo = Vec::new();
        while !self.es(&Tok::Desangria) && !self.es(&Tok::Fin) {
            if self.es(&Tok::NuevaLinea) {
                self.avanzar();
                continue;
            }
            if self.es(&Tok::Func) {
                return Err(Diagnostico::new("no se pueden definir funciones dentro de bloques", self.span(), "mueve esta función al nivel superior"));
            }
            cuerpo.push(self.sentencia()?);
        }
        if self.es(&Tok::Desangria) {
            self.avanzar();
        }
        Ok(cuerpo)
    }

    // ---------- Sentencias ----------

    fn sentencia(&mut self) -> R<Sentencia> {
        let ini = self.span().start;
        let kind = match self.ver().clone() {
            Tok::Sangria => {
                return Err(Diagnostico::new("sangría inesperada", self.span(), "esta línea tiene más sangría que la anterior")
                    .con_nota("solo se añade sangría después de una línea que termina en `:`"));
            }
            Tok::Si => {
                self.avanzar();
                let cond = self.expr()?;
                let mut ramas = vec![(cond, self.bloque()?)];
                let mut sino = None;
                while self.es(&Tok::Sino) {
                    self.avanzar();
                    if self.es(&Tok::Si) {
                        self.avanzar();
                        let cond = self.expr()?;
                        ramas.push((cond, self.bloque()?));
                    } else {
                        sino = Some(self.bloque()?);
                        break;
                    }
                }
                SentenciaK::Si { ramas, sino }
            }
            t @ (Tok::Importar | Tok::Const | Tok::Global) => {
                return Err(Diagnostico::new(format!("{t} solo puede ir en el nivel superior del archivo"), self.span(), "no dentro de funciones ni bloques"));
            }
            Tok::Segun => self.segun()?,
            Tok::Mientras => {
                self.avanzar();
                let cond = self.expr()?;
                SentenciaK::Mientras { cond, cuerpo: self.bloque()? }
            }
            // `paralelo` solo es especial justo delante de `para`: sigue valiendo como nombre.
            t if t == Tok::Para || (t == Tok::Ident("paralelo".into()) && *self.ver_en(1) == Tok::Para) => {
                let paralelo = t != Tok::Para;
                if paralelo {
                    self.avanzar();
                }
                self.avanzar();
                let (var, var_span) = self.ident("el nombre de la variable del bucle")?;
                // `para clave, valor en d:`: lo que se recorre pasa a ser una llamada interna de nombre `para`
                // (nadie más puede usarlo, por ser palabra reservada) con la segunda variable y el diccionario.
                let segunda = if !paralelo && self.es(&Tok::Coma) {
                    self.avanzar();
                    Some(self.ident("el nombre de la segunda variable del bucle")?)
                } else {
                    None
                };
                self.esperar(Tok::En, "`en`")?;
                let mut iter = self.expr()?;
                if let Some((nombre, nombre_span)) = segunda {
                    let span = iter.span.clone();
                    let variable = Expr { kind: ExprK::Var(nombre), span: nombre_span.clone() };
                    iter = Expr { kind: ExprK::Llamada { nombre: "para".into(), nombre_span, args: vec![variable, iter] }, span };
                }
                SentenciaK::Para { var, var_span, iter, cuerpo: self.bloque()?, paralelo }
            }
            Tok::Devolver => {
                self.avanzar();
                let valor = if self.es(&Tok::NuevaLinea) { None } else { Some(self.expr()?) };
                self.fin_linea()?;
                SentenciaK::Devolver(valor)
            }
            t @ (Tok::Romper | Tok::Continuar | Tok::Pasar) => {
                self.avanzar();
                self.fin_linea()?;
                match t {
                    Tok::Romper => SentenciaK::Romper,
                    Tok::Continuar => SentenciaK::Continuar,
                    _ => SentenciaK::Pasar,
                }
            }
            Tok::Ident(nombre)
                if matches!(self.ver_en(1), Tok::Igual | Tok::DosPuntos | Tok::MasIgual | Tok::MenosIgual | Tok::PorIgual | Tok::EntreIgual) =>
            {
                let nombre_span = self.avanzar().span;
                let tipo = if self.es(&Tok::DosPuntos) {
                    self.avanzar();
                    Some(self.tipo()?)
                } else {
                    None
                };
                let op = match self.ver() {
                    Tok::Igual => None,
                    Tok::MasIgual if tipo.is_none() => Some(OpBin::Suma),
                    Tok::MenosIgual if tipo.is_none() => Some(OpBin::Resta),
                    Tok::PorIgual if tipo.is_none() => Some(OpBin::Mult),
                    Tok::EntreIgual if tipo.is_none() => Some(OpBin::Div),
                    _ => return Err(self.error_esperado("`=`")),
                };
                self.avanzar();
                let valor = self.expr()?;
                self.fin_linea()?;
                SentenciaK::Asignar { nombre, nombre_span, tipo, op, valor }
            }
            _ => {
                let e = self.expr()?;
                let op = match self.ver() {
                    Tok::Igual => Some(None),
                    Tok::MasIgual => Some(Some(OpBin::Suma)),
                    Tok::MenosIgual => Some(Some(OpBin::Resta)),
                    Tok::PorIgual => Some(Some(OpBin::Mult)),
                    Tok::EntreIgual => Some(Some(OpBin::Div)),
                    _ => None,
                };
                match op {
                    Some(op) if matches!(e.kind, ExprK::Indice(..) | ExprK::Campo(..)) => {
                        self.avanzar();
                        let valor = self.expr()?;
                        self.fin_linea()?;
                        if matches!(e.kind, ExprK::Indice(..)) {
                            SentenciaK::AsignarIndice { destino: e, op, valor }
                        } else {
                            SentenciaK::AsignarCampo { destino: e, op, valor }
                        }
                    }
                    Some(_) => {
                        return Err(Diagnostico::new("no se puede asignar a esta expresión", e.span, "aquí solo puede ir una variable, un elemento `lista[i]` o un campo `objeto.campo`"));
                    }
                    None => {
                        self.fin_linea()?;
                        SentenciaK::Expr(e)
                    }
                }
            }
        };
        let fin = self.toks[self.pos.saturating_sub(1)].span.end.max(ini);
        Ok(Sentencia { kind, span: ini..fin })
    }

    // ---------- Expresiones (de menor a mayor precedencia) ----------

    fn expr(&mut self) -> R<Expr> {
        self.o()
    }

    fn o(&mut self) -> R<Expr> {
        let mut izq = self.y()?;
        while self.es(&Tok::O) {
            self.avanzar();
            izq = binaria(OpBin::O, izq, self.y()?);
        }
        Ok(izq)
    }

    fn y(&mut self) -> R<Expr> {
        let mut izq = self.no()?;
        while self.es(&Tok::Y) {
            self.avanzar();
            izq = binaria(OpBin::Y, izq, self.no()?);
        }
        Ok(izq)
    }

    fn no(&mut self) -> R<Expr> {
        if self.es(&Tok::No) {
            let ini = self.avanzar().span.start;
            let e = self.no()?;
            let span = ini..e.span.end;
            return Ok(Expr { kind: ExprK::Unaria(OpUn::No, Box::new(e)), span });
        }
        self.comparacion()
    }

    fn comparacion(&mut self) -> R<Expr> {
        let izq = self.suma()?;
        // `valor en coleccion` y `valor no en coleccion`: una llamada interna de nombre `en` (que nadie más
        // puede usar, por ser palabra reservada); el comprobador elige entre lista, texto y diccionario.
        let negado = self.es(&Tok::No) && self.ver_en(1) == &Tok::En;
        if negado || self.es(&Tok::En) {
            if negado { self.avanzar(); }
            let nombre_span = self.avanzar().span.clone();
            let der = self.suma()?;
            if op_comparacion(self.ver()).is_some() || self.es(&Tok::En) {
                return Err(Diagnostico::new("las comparaciones encadenadas aún no están soportadas", self.span(), "segunda comparación")
                    .con_nota("usa paréntesis: `(a en b) == c`"));
            }
            let span = izq.span.start..der.span.end;
            let en = Expr { kind: ExprK::Llamada { nombre: "en".into(), nombre_span, args: vec![der, izq] }, span: span.clone() };
            return Ok(if negado { Expr { kind: ExprK::Unaria(OpUn::No, Box::new(en)), span } } else { en });
        }
        let Some(op) = op_comparacion(self.ver()) else { return Ok(izq) };
        self.avanzar();
        let der = self.suma()?;
        if op_comparacion(self.ver()).is_some() || self.es(&Tok::En) {
            return Err(Diagnostico::new("las comparaciones encadenadas aún no están soportadas", self.span(), "segunda comparación")
                .con_nota("usa `a < b y b < c`"));
        }
        Ok(binaria(op, izq, der))
    }

    fn suma(&mut self) -> R<Expr> {
        let mut izq = self.mult()?;
        loop {
            let op = match self.ver() {
                Tok::Mas => OpBin::Suma,
                Tok::Menos => OpBin::Resta,
                _ => return Ok(izq),
            };
            self.avanzar();
            izq = binaria(op, izq, self.mult()?);
        }
    }

    fn mult(&mut self) -> R<Expr> {
        let mut izq = self.unaria()?;
        loop {
            let op = match self.ver() {
                Tok::Por => OpBin::Mult,
                Tok::Entre => OpBin::Div,
                Tok::EntreEntero => OpBin::DivEntera,
                Tok::Modulo => OpBin::Modulo,
                _ => return Ok(izq),
            };
            self.avanzar();
            izq = binaria(op, izq, self.unaria()?);
        }
    }

    fn unaria(&mut self) -> R<Expr> {
        if self.es(&Tok::Menos) {
            let ini = self.avanzar().span.start;
            let e = self.unaria()?;
            let span = ini..e.span.end;
            return Ok(Expr { kind: ExprK::Unaria(OpUn::Neg, Box::new(e)), span });
        }
        self.postfijo()
    }

    /// `"Hola {nombre}!"` se reescribe como `"Hola " + texto(nombre) + "!"`: así la interpolación
    /// reutiliza la comprobación de tipos y la concatenación en el sitio, sin código nuevo en el JIT.
    fn interpolado(partes: Vec<Parte>, span: Span) -> R<Expr> {
        let mut resultado: Option<Expr> = None;
        for parte in partes {
            let trozo = match parte {
                Parte::Lit(s) => Expr { kind: ExprK::Texto(s), span: span.clone() },
                Parte::Expr(toks) => {
                    let mut sub = Parser { toks, pos: 0 };
                    let e = sub.expr()?;
                    if !sub.es(&Tok::NuevaLinea) {
                        return Err(sub.error_esperado("`}`"));
                    }
                    let espan = e.span.clone();
                    Expr { kind: ExprK::Llamada { nombre: "texto".into(), nombre_span: espan.clone(), args: vec![e] }, span: espan }
                }
            };
            resultado = Some(match resultado {
                None => trozo,
                Some(a) => Expr { kind: ExprK::Binaria(OpBin::Suma, Box::new(a), Box::new(trozo)), span: span.clone() },
            });
        }
        Ok(resultado.expect("un texto interpolado siempre tiene alguna parte"))
    }

    /// Lo que sigue a un valor: indexado `a[i]`, campo `p.x` y método `p.mover(1)`, encadenables.
    fn postfijo(&mut self) -> R<Expr> {
        let mut e = self.primaria()?;
        loop {
            if self.es(&Tok::CorcheteIzq) {
                self.avanzar();
                let indice = self.expr()?;
                let fin = self.esperar(Tok::CorcheteDer, "`]`")?.span.end;
                let span = e.span.start..fin;
                e = Expr { kind: ExprK::Indice(Box::new(e), Box::new(indice)), span };
            } else if self.es(&Tok::Punto) {
                self.avanzar();
                let (nombre, nombre_span) = self.ident_miembro("el nombre de un campo o método")?;
                if self.es(&Tok::ParenIzq) {
                    self.avanzar();
                    let mut args = Vec::new();
                    while !self.es(&Tok::ParenDer) {
                        args.push(self.expr()?);
                        if self.es(&Tok::Coma) { self.avanzar(); } else { break; }
                    }
                    let fin = self.esperar(Tok::ParenDer, "`)` o `,`")?.span.end;
                    let span = e.span.start..fin;
                    e = Expr { kind: ExprK::Metodo { objeto: Box::new(e), nombre, nombre_span, args }, span };
                } else {
                    let span = e.span.start..nombre_span.end;
                    e = Expr { kind: ExprK::Campo(Box::new(e), nombre, nombre_span), span };
                }
            } else {
                return Ok(e);
            }
        }
    }

    fn primaria(&mut self) -> R<Expr> {
        let t = self.avanzar();
        let kind = match t.tok {
            Tok::Entero(n) => ExprK::Entero(n),
            Tok::Decimal(x) => ExprK::Decimal(x),
            Tok::Texto(s) => ExprK::Texto(s),
            Tok::Interpolado(partes) => return Self::interpolado(partes, t.span),
            Tok::Verdadero => ExprK::Bool(true),
            Tok::Falso => ExprK::Bool(false),
            Tok::CorcheteIzq => {
                let mut elementos = Vec::new();
                while !self.es(&Tok::CorcheteDer) {
                    elementos.push(self.expr()?);
                    if self.es(&Tok::Coma) { self.avanzar(); } else { break; }
                }
                let fin = self.esperar(Tok::CorcheteDer, "`]` o `,`")?.span.end;
                return Ok(Expr { kind: ExprK::Lista(elementos), span: t.span.start..fin });
            }
            Tok::LlaveIzq => {
                let mut pares = Vec::new();
                while !self.es(&Tok::LlaveDer) {
                    let clave = self.expr()?;
                    self.esperar(Tok::DosPuntos, "`:` entre la clave y el valor")?;
                    pares.push((clave, self.expr()?));
                    if self.es(&Tok::Coma) { self.avanzar(); } else { break; }
                }
                let fin = self.esperar(Tok::LlaveDer, "`}` o `,`")?.span.end;
                return Ok(Expr { kind: ExprK::Dic(pares), span: t.span.start..fin });
            }
            Tok::ParenIzq => {
                let mut e = self.expr()?;
                // Los paréntesis son parte de la expresión: un error en `a // (b - c)` la subraya entera.
                e.span = t.span.start..self.esperar(Tok::ParenDer, "`)`")?.span.end;
                return Ok(e);
            }
            Tok::Ident(nombre) => {
                if !self.es(&Tok::ParenIzq) {
                    return Ok(Expr { kind: ExprK::Var(nombre), span: t.span });
                }
                self.avanzar();
                let mut args = Vec::new();
                while !self.es(&Tok::ParenDer) {
                    args.push(self.expr()?);
                    if self.es(&Tok::Coma) { self.avanzar(); } else { break; }
                }
                let fin = self.esperar(Tok::ParenDer, "`)` o `,`")?.span.end;
                return Ok(Expr { kind: ExprK::Llamada { nombre, nombre_span: t.span.clone(), args }, span: t.span.start..fin });
            }
            otro => {
                let d = Diagnostico::new(format!("se esperaba una expresión, pero se encontró {otro}"), t.span, "aquí falta un valor");
                return Err(con_nota_reservada(d, &otro));
            }
        };
        Ok(Expr { kind, span: t.span })
    }
}
