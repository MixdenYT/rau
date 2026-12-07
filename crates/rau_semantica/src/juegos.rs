//! Lo que Rau añade para juegos (ver `docs/JUEGOS.md`): declaraciones `externa` (lo que da el anfitrión de un
//! programa de WebAssembly) y clases de script (`clase Jugador extiende Personaje2D:`, con `cuando`).

use crate::hir::{self, Cmp, Expr, Op, Pos, Sent};
use crate::tipos::Tipo;
use crate::{valor_inicial, Ambito, Comprobador, Estr, Firma, INTEGRADAS, TIPOS_INTEGRADOS};
use rau_sintaxis::ast::{self, ExprK, ExternaK, Span};
use rau_sintaxis::{pistas, Diagnostico};

/// Lo registrado de las declaraciones `externa`.
#[derive(Default)]
pub(crate) struct Externas {
    /// Tipos externos: nombre (filtrado para `Tipo`) y su base.
    pub tipos: std::collections::HashMap<String, (&'static str, Option<String>)>,
    pub lista: Vec<hir::Externa>,
    /// Funciones y métodos (`f`, `Tipo.m`): índices en `lista`, uno por aridad.
    pub funciones: std::collections::HashMap<String, Vec<u32>>,
    /// Propiedades (`Tipo.p`): lectura, escritura y tipo.
    pub propiedades: std::collections::HashMap<String, (u32, u32, Tipo)>,
    /// Eventos: los tipos de sus datos.
    pub eventos: std::collections::HashMap<String, Vec<Tipo>>,
    /// Los cuerpos de las externas que implementa el programa: qué externa implementa cada uno (`None`: `esperar`) y
    /// la función, que se llama como la externa (`Nodo.mover#2`, `Nodo.x=`). Y la función que implementa `esperar`.
    pub cuerpos: Vec<(Option<u32>, ast::Funcion)>,
    pub esperar: Option<u32>,
    /// `avisar(objeto, "evento", ...)`: las funciones que reparten un evento a los `cuando` de una clase
    /// (`Clase.avisar.evento`: su nombre, la clase y el evento), en el orden en que aparecen; la primera es la número
    /// `avisos_base` (`None` mientras se comprueban las clases y los valores iniciales).
    pub avisos: Vec<(String, usize, String)>,
    pub avisos_base: Option<u32>,
}

/// Nombres de las variables ocultas con los datos de un evento.
fn dato_oculto(i: usize) -> String {
    format!("%dato{i}")
}

impl Comprobador {
    /// `externa tipo`: antes que las estructuras, que pueden tener campos de esos tipos.
    pub(crate) fn registrar_tipos_externos(&mut self, prog: &ast::Programa) {
        for e in &prog.externas {
            let ExternaK::Tipo { base } = &e.kind else { continue };
            if INTEGRADAS.contains(&e.nombre.as_str()) || TIPOS_INTEGRADOS.contains(&e.nombre.as_str()) || ["entero", "decimal", "texto"].contains(&e.nombre.as_str()) {
                self.error(Diagnostico::new(format!("`{}` es un nombre integrado", e.nombre), e.nombre_span.clone(), "elige otro nombre"));
                continue;
            }
            if self.ext.tipos.contains_key(&e.nombre) || self.enums.contains_key(&e.nombre) {
                self.error(Diagnostico::new(format!("el tipo `{}` ya está definido", e.nombre), e.nombre_span.clone(), "nombre repetido"));
                continue;
            }
            let nombre: &'static str = Box::leak(e.nombre.clone().into_boxed_str());
            self.ext.tipos.insert(e.nombre.clone(), (nombre, base.as_ref().map(|b| b.0.clone())));
        }
        // Las bases deben ser tipos externos y no formar ciclos.
        for e in &prog.externas {
            let ExternaK::Tipo { base: Some((b, span)) } = &e.kind else { continue };
            if !self.ext.tipos.contains_key(b) {
                self.error(Diagnostico::new(format!("`{b}` no es un tipo externo"), span.clone(), "base desconocida")
                    .con_nota("un tipo externo solo puede extender otro tipo externo"));
                continue;
            }
            let mut visto = vec![e.nombre.clone()];
            let mut actual = Some(b.clone());
            while let Some(t) = actual {
                if visto.contains(&t) {
                    self.error(Diagnostico::new(format!("el tipo `{}` se extiende a sí mismo", e.nombre), span.clone(), "ciclo de tipos"));
                    self.ext.tipos.get_mut(&e.nombre).expect("registrado arriba").1 = None;
                    break;
                }
                visto.push(t.clone());
                actual = self.ext.tipos.get(&t).and_then(|x| x.1.clone());
            }
        }
    }

    /// `externa func`, `externa propiedad` y `externa evento`, cuando ya se conocen todos los tipos.
    pub(crate) fn registrar_externas(&mut self, prog: &ast::Programa) {
        for e in &prog.externas {
            match &e.kind {
                ExternaK::Tipo { .. } | ExternaK::Func { cuerpo: Some(_), .. } => {}
                ExternaK::Func { params, retorno, biblioteca, cuerpo: None } => {
                    if let Some((t, _)) = e.nombre.split_once('.') {
                        if !self.ext.tipos.contains_key(t) {
                            self.error(Diagnostico::new(format!("`{t}` no es un tipo externo"), e.nombre_span.clone(), "tipo desconocido")
                                .con_nota(format!("declara antes el tipo: `externa tipo {t}`")));
                            continue;
                        }
                    } else if INTEGRADAS.contains(&e.nombre.as_str()) {
                        self.error(Diagnostico::new(format!("`{}` es una función integrada", e.nombre), e.nombre_span.clone(), "elige otro nombre"));
                        continue;
                    }
                    let mut tipos: Vec<Tipo> = Vec::new();
                    let mut frontera: Vec<&'static str> = Vec::new();
                    for (i, p) in params.iter().enumerate() {
                        if i == 0 && e.nombre.contains('.') {
                            let t = e.nombre.split_once('.').expect("es un método").0;
                            tipos.push(Tipo::Externo(self.ext.tipos[t].0));
                            frontera.push("");
                        } else {
                            let (t, f) = self.tipo_anot_frontera(&p.tipo);
                            tipos.push(t);
                            frontera.push(f);
                        }
                    }
                    if e.nombre.contains('.') && params.is_empty() {
                        self.error(Diagnostico::new("un método externo recibe primero `este`", e.nombre_span.clone(), "falta `este`")
                            .con_nota(format!("por ejemplo: `externa func {}(este)`", e.nombre)));
                        continue;
                    }
                    let (retorno, f) = retorno.as_ref().map_or((Tipo::Nada, ""), |t| self.tipo_anot_frontera(t));
                    frontera.push(f);
                    // Lo que recibe o devuelve una función de una biblioteca cabe en un registro de la máquina.
                    if biblioteca.is_some() && !tipos.iter().chain([&retorno]).all(|t| matches!(t, Tipo::Entero | Tipo::Decimal | Tipo::Booleano | Tipo::Nada | Tipo::Error)) {
                        self.error(Diagnostico::new(format!("`{}` es de una biblioteca: solo recibe y devuelve `entero`, `decimal` o `booleano`", e.nombre), e.nombre_span.clone(), "tipo que no cruza")
                            .con_nota("las direcciones y los manejadores son `entero`"));
                        continue;
                    }
                    let mismas = self.ext.funciones.entry(e.nombre.clone()).or_default();
                    if mismas.iter().any(|&i| self.ext.lista[i as usize].params.len() == tipos.len()) {
                        self.error(Diagnostico::new(format!("`{}` ya está declarada con {}", e.nombre, pistas::cuantos(tipos.len(), "parámetro")), e.nombre_span.clone(), "declaración repetida")
                            .con_nota("las externas solo se pueden repetir con otro número de parámetros"));
                        continue;
                    }
                    let i = self.ext.lista.len() as u32;
                    mismas.push(i);
                    self.ext.lista.push(hir::Externa { nombre: e.nombre.clone(), params: tipos, retorno, biblioteca: biblioteca.clone(), frontera, implementada: None });
                }
                ExternaK::Propiedad(t) => {
                    let (dueno, _) = e.nombre.split_once('.').expect("el parser exige `Tipo.nombre`");
                    let Some(&(d, _)) = self.ext.tipos.get(dueno) else {
                        self.error(Diagnostico::new(format!("`{dueno}` no es un tipo externo"), e.nombre_span.clone(), "tipo desconocido"));
                        continue;
                    };
                    if self.ext.propiedades.contains_key(&e.nombre) {
                        self.error(Diagnostico::new(format!("la propiedad `{}` ya está declarada", e.nombre), e.nombre_span.clone(), "declaración repetida"));
                        continue;
                    }
                    let tipo = self.tipo_anot(t);
                    let leer = self.ext.lista.len() as u32;
                    self.ext.lista.push(hir::Externa { nombre: e.nombre.clone(), params: vec![Tipo::Externo(d)], retorno: tipo, biblioteca: None, frontera: vec![""; 2], implementada: None });
                    self.ext.lista.push(hir::Externa { nombre: format!("{}=", e.nombre), params: vec![Tipo::Externo(d), tipo], retorno: Tipo::Nada, biblioteca: None, frontera: vec![""; 3], implementada: None });
                    self.ext.propiedades.insert(e.nombre.clone(), (leer, leer + 1, tipo));
                }
                ExternaK::Evento(params) => {
                    if self.ext.eventos.contains_key(&e.nombre) {
                        self.error(Diagnostico::new(format!("el evento `{}` ya está declarado", e.nombre), e.nombre_span.clone(), "declaración repetida"));
                        continue;
                    }
                    let tipos = params.iter().map(|p| self.tipo_anot(&p.tipo)).collect();
                    self.ext.eventos.insert(e.nombre.clone(), tipos);
                }
            }
        }
        // Las externas se importan con su nombre, más `#n` si hay varias aridades.
        let repetidas: Vec<Vec<u32>> = self.ext.funciones.values().filter(|v| v.len() > 1).cloned().collect();
        for v in repetidas {
            for i in v {
                let x = &mut self.ext.lista[i as usize];
                x.nombre = format!("{}#{}", x.nombre, x.params.len());
            }
        }
        self.registrar_cuerpos(prog);
    }

    /// `externa func f(...):` con cuerpo implementa la externa `f` del anfitrión, ya declarada sin cuerpo con los
    /// mismos parámetros y el mismo resultado (ver `docs/NATIVO.md`). Una propiedad `Tipo.p` se implementa con
    /// `Tipo.p(este) -> T` (la lee) y `Tipo.p(este, valor: T)` (la cambia); `esperar(segundos: decimal)` también.
    fn registrar_cuerpos(&mut self, prog: &ast::Programa) {
        let mut hechas: Vec<Option<u32>> = Vec::new();
        for e in &prog.externas {
            let ExternaK::Func { params, retorno, cuerpo: Some(cuerpo), .. } = &e.kind else { continue };
            let dueno = e.nombre.split_once('.').map(|(t, _)| t);
            if dueno.is_some_and(|t| !self.ext.tipos.contains_key(t) || params.is_empty()) {
                self.error(Diagnostico::new(format!("`{}` no es un método de un tipo externo", e.nombre), e.nombre_span.clone(), "tipo desconocido o falta `este`")
                    .con_nota("por ejemplo: `externa func Nodo.mover(este, x: decimal):`"));
                continue;
            }
            let tipos: Vec<Tipo> = params.iter().enumerate().map(|(k, p)| match dueno {
                Some(t) if k == 0 => Tipo::Externo(self.ext.tipos[t].0),
                _ => self.tipo_anot_frontera(&p.tipo).0,
            }).collect();
            let t_retorno = retorno.as_ref().map_or(Tipo::Nada, |t| self.tipo_anot_frontera(t).0);
            let n = params.len();
            let implementa: Option<Option<u32>> = if let (Some(&(leer, _, _)), true) = (self.ext.propiedades.get(&e.nombre), n == 1 || n == 2) {
                Some(Some(leer + n as u32 - 1))
            } else if e.nombre == "esperar" {
                Some(None)
            } else {
                self.ext.funciones.get(&e.nombre).and_then(|v| v.iter().rev().find(|&&k| self.ext.lista[k as usize].params.len() == n)).map(|&k| Some(k))
            };
            let Some(i) = implementa else {
                self.error(Diagnostico::new(format!("`{}` no está declarada con {}", e.nombre, pistas::cuantos(n, "parámetro")), e.nombre_span.clone(), "no hay nada que implementar")
                    .con_nota(format!("un cuerpo implementa una externa del anfitrión ya declarada sin cuerpo: `externa func {}(...)` o `externa propiedad`", e.nombre)));
                continue;
            };
            let (esperados, retorno_esperado) = match i {
                Some(k) => {
                    let x = &self.ext.lista[k as usize];
                    if x.biblioteca.is_some() {
                        self.error(Diagnostico::new(format!("`{}` es de una biblioteca: la da la DLL", e.nombre), e.nombre_span.clone(), "no se puede implementar"));
                        continue;
                    }
                    (x.params.clone(), x.retorno)
                }
                None => (vec![Tipo::Decimal], Tipo::Nada),
            };
            if tipos != esperados || t_retorno != retorno_esperado {
                self.error(Diagnostico::new(format!("el cuerpo de `{}` no tiene los tipos de su declaración", e.nombre), e.nombre_span.clone(), "tipos distintos")
                    .con_nota("los parámetros y el resultado son los de la declaración sin cuerpo"));
                continue;
            }
            if hechas.contains(&i) {
                self.error(Diagnostico::new(format!("`{}` ya tiene cuerpo", e.nombre), e.nombre_span.clone(), "cuerpo repetido"));
                continue;
            }
            hechas.push(i);
            let nombre = i.map_or_else(|| "esperar".to_string(), |k| self.ext.lista[k as usize].nombre.clone());
            let f = ast::Funcion { nombre, nombre_span: e.nombre_span.clone(), params: params.clone(), retorno: retorno.clone(), cuerpo: cuerpo.clone() };
            self.ext.cuerpos.push((i, f));
        }
    }

    /// La llamada a la externa `i` con los argumentos `args`; si el programa la implementa, una llamada a esa función.
    pub(crate) fn externa(&self, i: u32, args: Vec<Expr>, t: Tipo, pos: Pos) -> Expr {
        match self.ext.lista[i as usize].implementada {
            Some(f) => Expr::Llamar(f, args),
            None => Expr::Externa(i, args, t, pos),
        }
    }

    /// El tipo de un parámetro o del resultado de una `externa func`. Ahí valen también los tipos de la frontera con
    /// una DLL que Rau no tiene (`docs/NATIVO.md`): `f32` es un `decimal`; `i32` y `u32`, un `entero`. Devuelve también
    /// cuál de ellos es (o "").
    fn tipo_anot_frontera(&mut self, t: &ast::TipoAnot) -> (Tipo, &'static str) {
        match t.nombre.as_str() {
            "f32" => (Tipo::Decimal, "f32"),
            "i32" => (Tipo::Entero, "i32"),
            "u32" => (Tipo::Entero, "u32"),
            _ => (self.tipo_anot(t), ""),
        }
    }

    /// ¿Se puede usar un `de` donde se pide un `a`? (los dos, tipos externos).
    pub(crate) fn es_subtipo(&self, de: &str, a: &str) -> bool {
        let mut actual = Some(de.to_string());
        while let Some(t) = actual {
            if t == a {
                return true;
            }
            actual = self.ext.tipos.get(&t).and_then(|x| x.1.clone());
        }
        false
    }

    /// El miembro `nombre` (método o propiedad) del tipo externo `t` o de sus bases: `Tipo.nombre`.
    fn miembro_externo(&self, t: &str, nombre: &str, metodo: bool) -> Option<String> {
        let mut actual = Some(t.to_string());
        while let Some(x) = actual {
            let k = format!("{x}.{nombre}");
            if (metodo && self.ext.funciones.contains_key(&k)) || (!metodo && self.ext.propiedades.contains_key(&k)) {
                return Some(k);
            }
            actual = self.ext.tipos.get(&x).and_then(|y| y.1.clone());
        }
        None
    }

    /// `retrollamada(f)`: la dirección de la función `f` del programa, para dársela a una DLL, que la llamará con la
    /// convención de Windows x64 (`docs/NATIVO.md`). Es una externa de `rau:retrollamada` sin argumentos, que se
    /// importa con el nombre de la función (una sola por función); el generador exporta además la envoltura de `f`.
    pub(crate) fn retrollamada(&mut self, args: &[ast::Expr], span: &Span) -> (Expr, Tipo) {
        let error = (Expr::Entero(0), Tipo::Error);
        if args.len() != 1 {
            self.error(Diagnostico::new(format!("`retrollamada` espera 1 argumento (una función), pero recibe {}", args.len()), span.clone(), "número de argumentos incorrecto"));
            return error;
        }
        let firma = match &args[0].kind {
            ExprK::Var(n) => self.firmas.get(n).map(|f| (n.clone(), f.params.clone(), f.retorno)),
            _ => None,
        };
        let Some((nombre, params, retorno)) = firma else {
            self.error(Diagnostico::new("`retrollamada` necesita el nombre de una función del programa", args[0].span.clone(), "esto no es una función"));
            return error;
        };
        if !params.iter().chain([&retorno]).all(|t| matches!(t, Tipo::Entero | Tipo::Decimal | Tipo::Booleano | Tipo::Nada | Tipo::Error)) {
            self.error(Diagnostico::new(format!("`{nombre}` no se puede dar a una DLL: solo recibe y devuelve `entero`, `decimal` o `booleano`"), args[0].span.clone(), "tipo que no cruza"));
            return error;
        }
        let biblioteca = Some("rau:retrollamada".to_string());
        let i = match self.ext.lista.iter().position(|x| x.biblioteca == biblioteca && x.nombre == nombre) {
            Some(i) => i,
            None => {
                self.ext.lista.push(hir::Externa { nombre, params: Vec::new(), retorno: Tipo::Entero, biblioteca, frontera: vec![""], implementada: None });
                self.ext.lista.len() - 1
            }
        };
        (Expr::Externa(i as u32, Vec::new(), Tipo::Entero, Pos::de(span)), Tipo::Entero)
    }

    /// Llama a la externa `nombre` (una función o un método ya resuelto) con `previos` (el objeto, si es un método)
    /// y los argumentos `args`, eligiendo la aridad.
    fn llamar_externa(&mut self, nombre: &str, previos: Vec<Expr>, args: &[ast::Expr], span: &Span, amb: &mut Ambito) -> (Expr, Tipo) {
        let error = (Expr::Entero(0), Tipo::Error);
        let total = previos.len() + args.len();
        let opciones = self.ext.funciones.get(nombre).cloned().unwrap_or_default();
        let Some(&i) = opciones.iter().find(|&&i| self.ext.lista[i as usize].params.len() == total) else {
            for a in args { self.expr(a, amb); }
            let mut aridades: Vec<usize> = opciones.iter().map(|&i| self.ext.lista[i as usize].params.len() - previos.len()).collect();
            aridades.sort();
            let aridades: Vec<String> = aridades.iter().map(usize::to_string).collect();
            let simple = nombre.rsplit('.').next().unwrap_or(nombre);
            self.error(Diagnostico::new(format!("`{simple}` espera {} {}, pero recibe {}", aridades.join(" o "), if aridades.len() == 1 && aridades[0] == "1" { "argumento" } else { "argumentos" }, args.len()), span.clone(), "número de argumentos incorrecto"));
            return error;
        };
        let x = self.ext.lista[i as usize].clone();
        let mut hs = previos;
        for (k, a) in args.iter().enumerate() {
            let tp = x.params[hs.len()];
            let (h, t) = self.expr_con_esperado(a, amb, Some(tp));
            let simple = nombre.rsplit('.').next().unwrap_or(nombre).to_string();
            hs.push(self.coaccionar(h, t, tp, &a.span, || format!("el argumento {} de `{simple}` es de tipo {tp}", k + 1)));
        }
        (self.externa(i, hs, x.retorno, Pos::de(span)), x.retorno)
    }

    /// `f(args)` cuando `f` no es una función del programa: una externa, o (dentro de una clase) una función de la
    /// clase o un método del tipo base sobre `yo`.
    pub(crate) fn llamada_de_juego(&mut self, nombre: &str, args: &[ast::Expr], span: &Span, amb: &mut Ambito) -> Option<(Expr, Tipo)> {
        if let Some(clase) = self.clase_actual() {
            if let Some(firma) = self.firmas.get(&format!("{clase}.{nombre}")).cloned() {
                let este = self.este(amb)?;
                return Some(self.llamar_metodo(nombre, &firma, este, args, span, amb));
            }
            let base = self.estructuras[clase.as_str()].campos[0].1;
            if let Tipo::Externo(b) = base {
                if let Some(k) = self.miembro_externo(b, nombre, true) {
                    let yo = self.yo(amb)?;
                    return Some(self.llamar_externa(&k, vec![yo], args, span, amb));
                }
            }
        }
        if self.ext.funciones.contains_key(nombre) && !nombre.contains('.') {
            return Some(self.llamar_externa(nombre, Vec::new(), args, span, amb));
        }
        None
    }

    /// `objeto.metodo(args)` sobre un objeto de un tipo externo.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn metodo_externo(&mut self, ho: Expr, t: &'static str, nombre: &str, nspan: &Span, args: &[ast::Expr], span: &Span, amb: &mut Ambito) -> (Expr, Tipo) {
        match self.miembro_externo(t, nombre, true) {
            Some(k) => self.llamar_externa(&k, vec![ho], args, span, amb),
            None => {
                for a in args { self.expr(a, amb); }
                self.error(Diagnostico::new(format!("el tipo `{t}` no tiene el método `{nombre}`"), nspan.clone(), "método desconocido"));
                (Expr::Entero(0), Tipo::Error)
            }
        }
    }

    /// `objeto.propiedad` sobre un objeto de un tipo externo: (lectura, escritura, tipo).
    pub(crate) fn propiedad_externa(&mut self, t: &'static str, nombre: &str, nspan: &Span) -> Option<(u32, u32, Tipo)> {
        match self.miembro_externo(t, nombre, false) {
            Some(k) => Some(self.ext.propiedades[&k]),
            None => {
                let mut d = Diagnostico::new(format!("el tipo `{t}` no tiene la propiedad `{nombre}`"), nspan.clone(), "propiedad desconocida");
                if self.miembro_externo(t, nombre, true).is_some() {
                    d = d.con_nota(format!("`{nombre}` es un método: escribe `.{nombre}(...)`"));
                }
                self.error(d);
                None
            }
        }
    }

    fn llamar_metodo(&mut self, nombre: &str, firma: &Firma, este: Expr, args: &[ast::Expr], span: &Span, amb: &mut Ambito) -> (Expr, Tipo) {
        if args.len() + 1 != firma.params.len() {
            for a in args { self.expr(a, amb); }
            self.error(Diagnostico::new(format!("`{nombre}` espera {}, pero recibe {}", pistas::cuantos(firma.params.len() - 1, "argumento"), args.len()), span.clone(), "número de argumentos incorrecto"));
            return (Expr::Entero(0), Tipo::Error);
        }
        let mut hs = vec![este];
        for (i, (a, &tp)) in args.iter().zip(&firma.params[1..]).enumerate() {
            let (h, t) = self.expr_con_esperado(a, amb, Some(tp));
            hs.push(self.coaccionar(h, t, tp, &a.span, || format!("el argumento {} de `{nombre}` es de tipo {tp}", i + 1)));
        }
        (Expr::Llamar(firma.indice, hs), firma.retorno)
    }

    /// La clase cuyo código se está comprobando (si es de una clase de script).
    fn clase_actual(&self) -> Option<String> {
        self.clase.clone()
    }

    fn este(&self, amb: &Ambito) -> Option<Expr> {
        amb.locales.get("este").map(|&(r, _)| Expr::Local(r))
    }

    fn yo(&self, amb: &Ambito) -> Option<Expr> {
        let este = self.este(amb)?;
        let clase = self.clase.as_ref()?;
        let t = self.estructuras[clase.as_str()].campos[0].1;
        Some(Expr::Campo(Box::new(este), 0, t, Pos::NINGUNA))
    }

    /// Un nombre suelto dentro de una clase que no es una variable local: un campo (`yo` es el campo 0) o una
    /// propiedad del tipo base. Devuelve la lectura.
    pub(crate) fn nombre_de_clase(&mut self, n: &str, span: &Span, amb: &Ambito) -> Option<(Expr, Tipo)> {
        let clase = self.clase_actual()?;
        let este = self.este(amb)?;
        let est = &self.estructuras[clase.as_str()];
        if let Some(i) = est.campos.iter().position(|(c, _)| c == n) {
            let t = est.campos[i].1;
            return Some((Expr::Campo(Box::new(este), i as u32, t, Pos::de(span)), t));
        }
        if let Tipo::Externo(b) = est.campos[0].1 {
            if let Some(k) = self.miembro_externo(b, n, false) {
                let (leer, _, t) = self.ext.propiedades[&k];
                let yo = self.yo(amb)?;
                return Some((self.externa(leer, vec![yo], t, Pos::de(span)), t));
            }
        }
        None
    }

    /// `nombre = valor` dentro de una clase, si `nombre` es un campo o una propiedad del tipo base (y no una local).
    pub(crate) fn asignar_de_clase(&mut self, nombre: &str, valor: &ast::Expr, span: &Span, amb: &mut Ambito) -> Option<Option<Sent>> {
        if amb.locales.contains_key(nombre) {
            return None;
        }
        let clase = self.clase_actual()?;
        let este = self.este(amb)?;
        let est = self.estructuras[clase.as_str()].clone();
        let pos = Pos::de(span);
        if let Some(i) = est.campos.iter().position(|(c, _)| c == nombre) {
            if i == 0 {
                self.error(Diagnostico::new("`yo` no se puede cambiar", span.clone(), "es el objeto del anfitrión de esta clase"));
                return Some(None);
            }
            let tc = est.campos[i].1;
            let (h, t) = self.expr_con_esperado(valor, amb, Some(tc));
            let h = self.coaccionar(h, t, tc, &valor.span, || format!("el campo `{nombre}` es de tipo {tc}"));
            return Some(Some(Sent::AsignarCampo { objeto: este, indice: i as u32, tipo: tc, valor: h, pos }));
        }
        if let Tipo::Externo(b) = est.campos[0].1 {
            if let Some(k) = self.miembro_externo(b, nombre, false) {
                let (_, poner, tp) = self.ext.propiedades[&k];
                let yo = self.yo(amb)?;
                let (h, t) = self.expr_con_esperado(valor, amb, Some(tp));
                let h = self.coaccionar(h, t, tp, &valor.span, || format!("la propiedad `{nombre}` es de tipo {tp}"));
                return Some(Some(Sent::Expr(self.externa(poner, vec![yo, h], Tipo::Nada, pos))));
            }
        }
        None
    }

    /// Las clases de script se registran como estructuras: su campo 0 es `yo`, del tipo externo que extienden.
    pub(crate) fn registrar_clases(&mut self, prog: &ast::Programa, siguiente_estructura: &mut u32) {
        for c in &prog.clases {
            if INTEGRADAS.contains(&c.nombre.as_str()) || TIPOS_INTEGRADOS.contains(&c.nombre.as_str()) {
                self.error(Diagnostico::new(format!("`{}` es un nombre integrado", c.nombre), c.nombre_span.clone(), "elige otro nombre"));
                continue;
            }
            if self.estructuras.contains_key(&c.nombre) || self.enums.contains_key(&c.nombre) || self.ext.tipos.contains_key(&c.nombre) {
                self.error(Diagnostico::new(format!("`{}` ya es el nombre de otro tipo", c.nombre), c.nombre_span.clone(), "nombre repetido"));
                continue;
            }
            let base = match &c.base {
                Some((b, span)) => match self.ext.tipos.get(b) {
                    Some(&(n, _)) => n,
                    None => {
                        self.error(Diagnostico::new(format!("`{b}` no es un tipo del anfitrión"), span.clone(), "una clase extiende un tipo externo")
                            .con_nota("los tipos que puede extender una clase se declaran con `externa tipo`"));
                        continue;
                    }
                },
                None => match self.ext.tipos.get("Nodo") {
                    Some(&(n, _)) => n,
                    None => {
                        self.error(Diagnostico::new(format!("la clase `{}` no dice qué tipo extiende", c.nombre), c.nombre_span.clone(), "falta `extiende`")
                            .con_nota(format!("por ejemplo: `clase {} extiende Nodo:`", c.nombre)));
                        continue;
                    }
                },
            };
            let nombre: &'static str = Box::leak(c.nombre.clone().into_boxed_str());
            self.estructuras.insert(c.nombre.clone(), Estr { indice: *siguiente_estructura, nombre, campos: vec![("yo".into(), Tipo::Externo(base))], variantes: Vec::new() });
            *siguiente_estructura += 1;
            self.clases_de_script.push(c.nombre.clone());
        }
    }

    /// Comprueba las clases (campos, `cuando` y lo que llama el anfitrión) y devuelve sus funciones generadas, que
    /// empiezan en el índice `base`. Va antes de los cuerpos de las funciones de las clases, que necesitan los
    /// tipos de los campos.
    pub(crate) fn clases(&mut self, prog: &ast::Programa, base: usize) -> Vec<hir::Funcion> {
        let mut funciones = Vec::new();
        for c in &prog.clases {
            if !self.clases_de_script.contains(&c.nombre) {
                continue;
            }
            self.clase = Some(c.nombre.clone());
            let est_indice = self.estructuras[&c.nombre].indice;
            let t_clase = Tipo::Estructura(self.estructuras[&c.nombre].nombre);
            let t_yo = self.estructuras[&c.nombre].campos[0].1;

            // crear(yo): el objeto con todos los campos a su valor inicial y luego cada `campo = valor`, en orden.
            let mut amb = Ambito::nuevo(t_clase, false);
            let r_yo = amb.declarar("%yo", t_yo);
            let r_este = amb.declarar("este", t_clase);
            let mut asignaciones = Vec::new();
            let mut campos = Vec::new();
            for campo in &c.campos {
                if self.estructuras[&c.nombre].campos.iter().any(|(n, _)| *n == campo.nombre) {
                    self.error(Diagnostico::new(format!("el campo `{}` está repetido", campo.nombre), campo.span.clone(), "nombre repetido"));
                    continue;
                }
                let esperado = campo.tipo.as_ref().map(|t| self.tipo_anot(t));
                let (h, t) = self.expr_con_esperado(&campo.valor, &mut amb, esperado);
                let t_campo = esperado.unwrap_or(t);
                let h = self.coaccionar(h, t, t_campo, &campo.valor.span, || format!("el campo `{}` es de tipo {t_campo}", campo.nombre));
                if matches!(t_campo, Tipo::Nada) {
                    self.error(Diagnostico::new("un campo no puede guardar `nada`", campo.valor.span.clone(), "esta expresión no da ningún valor"));
                }
                if campo.exportar && !matches!(t_campo, Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano | Tipo::Error) {
                    self.error(Diagnostico::new(format!("solo se pueden exportar números, textos y booleanos, y `{}` es {t_campo}", campo.nombre), campo.span.clone(), "no se puede exportar")
                        .con_nota("el Inspector solo sabe editar esos tipos"));
                }
                let i = self.estructuras[&c.nombre].campos.len() as u32;
                self.estructuras.get_mut(&c.nombre).expect("registrada").campos.push((campo.nombre.clone(), t_campo));
                asignaciones.push(Sent::AsignarCampo { objeto: Expr::Local(r_este), indice: i, tipo: t_campo, valor: h, pos: Pos::de(&campo.span) });
                campos.push((campo.nombre.clone(), t_campo, campo.exportar, i));
            }
            let tipos_campos: Vec<Tipo> = self.estructuras[&c.nombre].campos.iter().map(|(_, t)| *t).collect();
            let iniciales = tipos_campos.iter().enumerate().map(|(i, &t)| {
                if i == 0 { Expr::Local(r_yo) } else { valor_inicial(t, &mut |t| amb.declarar(&format!("%sin_valor{}", amb.tipos.len()), t)) }
            }).collect();
            let mut cuerpo = vec![Sent::Asignar(r_este, Expr::Nueva(est_indice, iniciales, t_clase))];
            cuerpo.extend(asignaciones);
            cuerpo.push(Sent::Devolver(Some(Expr::Local(r_este))));
            let crear = (base + funciones.len()) as u32;
            funciones.push(hir::Funcion { nombre: format!("{}.crear", c.nombre), pos: Pos::de(&c.nombre_span), n_params: 1, tipos_locales: amb.tipos, retorno: t_clase, cuerpo });

            // Leer y poner cada campo (para el Inspector, «valores en vivo» y la recarga en caliente).
            let mut campos_hir = Vec::new();
            for (nombre, t, exportar, i) in campos {
                let leer = (base + funciones.len()) as u32;
                funciones.push(hir::Funcion {
                    nombre: format!("{}.leer.{nombre}", c.nombre), pos: Pos::NINGUNA, n_params: 1, tipos_locales: vec![t_clase], retorno: t,
                    cuerpo: vec![Sent::Devolver(Some(Expr::Campo(Box::new(Expr::Local(0)), i, t, Pos::NINGUNA)))],
                });
                // Los campos de tipos simples se pueden cambiar desde fuera: el Inspector (los exportados) y la
                // recarga en caliente, que conserva sus valores.
                let poner = matches!(t, Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano).then(|| {
                    funciones.push(hir::Funcion {
                        nombre: format!("{}.poner.{nombre}", c.nombre), pos: Pos::NINGUNA, n_params: 2, tipos_locales: vec![t_clase, t], retorno: Tipo::Nada,
                        cuerpo: vec![Sent::AsignarCampo { objeto: Expr::Local(0), indice: i, tipo: t, valor: Expr::Local(1), pos: Pos::NINGUNA }],
                    });
                    (base + funciones.len() - 1) as u32
                });
                campos_hir.push(hir::CampoClase { nombre, tipo: t, exportar, leer, poner });
            }

            // Cada `cuando` es una función (objeto, datos del evento…).
            let mut eventos = Vec::new();
            let mut cuantos: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
            for ev in &c.eventos {
                let Some(tipos) = self.ext.eventos.get(&ev.evento).cloned() else {
                    let mut conocidos: Vec<&String> = self.ext.eventos.keys().collect();
                    conocidos.sort();
                    let conocidos: Vec<&str> = conocidos.iter().map(|s| s.as_str()).collect();
                    self.error(Diagnostico::new(format!("el evento `{}` no existe", ev.evento), ev.evento_span.clone(), "evento desconocido")
                        .con_nota(if conocidos.is_empty() { "no hay eventos declarados (`externa evento ...`)".to_string() } else { format!("los eventos son: {}", conocidos.join(", ")) }));
                    continue;
                };
                if ev.params.len() > tipos.len() {
                    self.error(Diagnostico::new(format!("el evento `{}` da {}, pero aquí se nombran {}", ev.evento, pistas::cuantos(tipos.len(), "dato"), ev.params.len()), ev.evento_span.clone(), "demasiados datos"));
                    continue;
                }
                let mut amb = Ambito::nuevo(Tipo::Nada, false);
                amb.declarar("este", t_clase);
                for (i, t) in tipos.iter().enumerate() {
                    amb.declarar(&dato_oculto(i), *t);
                }
                let mut cuerpo = Vec::new();
                let mut filtro = None;
                for (i, p) in ev.params.iter().enumerate() {
                    let dato = Expr::Local(1 + i as u32);
                    match &p.kind {
                        ExprK::Var(n) if n == "_" => {}
                        ExprK::Var(n) => {
                            if amb.locales.contains_key(n) {
                                self.error(Diagnostico::new(format!("el dato `{n}` está repetido"), p.span.clone(), "nombre repetido"));
                            }
                            let r = amb.declarar(n, tipos[i]);
                            cuerpo.push(Sent::Asignar(r, dato));
                        }
                        ExprK::Texto(_) | ExprK::Entero(_) | ExprK::Decimal(_) | ExprK::Bool(_) if i == 0 => {
                            // `cuando se_pulsa("saltar"):` solo con ese valor.
                            let (h, t) = self.expr(p, &mut amb);
                            let (igual, _) = self.binaria(ast::OpBin::Distinto, dato, tipos[0], h, t, &p.span);
                            cuerpo.push(Sent::Si(igual, vec![Sent::Devolver(None)], Vec::new()));
                            filtro = Some(match &p.kind {
                                ExprK::Texto(s) => s.clone(),
                                ExprK::Entero(n) => n.to_string(),
                                ExprK::Decimal(x) => x.to_string(),
                                ExprK::Bool(b) => (if *b { "verdadero" } else { "falso" }).to_string(),
                                _ => unreachable!("comprobado en la guarda"),
                            });
                        }
                        _ => self.error(Diagnostico::new("en un `cuando` van nombres para los datos del evento (o un literal el primero)", p.span.clone(), "aquí se esperaba un nombre")
                            .con_nota(format!("por ejemplo: `cuando {}(otro):`", ev.evento))),
                    }
                }
                cuerpo.extend(self.bloque(&ev.cuerpo, &mut amb));
                let n = cuantos.entry(ev.evento.as_str()).or_insert(0);
                *n += 1;
                let funcion = (base + funciones.len()) as u32;
                funciones.push(hir::Funcion {
                    nombre: format!("{}.cuando.{}#{}", c.nombre, ev.evento, n), pos: Pos::de(&ev.evento_span), n_params: 1 + tipos.len(),
                    tipos_locales: amb.tipos, retorno: Tipo::Nada, cuerpo,
                });
                eventos.push(hir::Evento { evento: ev.evento.clone(), filtro, funcion });
            }
            // Las funciones que se pueden llamar desde fuera por su nombre.
            let cruza = |t: &Tipo| matches!(t, Tipo::Entero | Tipo::Decimal | Tipo::Booleano | Tipo::Texto | Tipo::Externo(_));
            let funciones_clase = c.metodos.iter().filter_map(|m| {
                let firma = self.firmas.get(&m.nombre)?;
                let llamable = firma.params[1..].iter().all(cruza) && (firma.retorno == Tipo::Nada || (cruza(&firma.retorno) && firma.retorno != Tipo::Texto));
                let corto = m.nombre.split_once('.').map_or(m.nombre.as_str(), |(_, f)| f);
                llamable.then(|| hir::FuncionClase { nombre: corto.to_string(), funcion: firma.indice })
            }).collect();
            let base_externa = match t_yo { Tipo::Externo(b) => b.to_string(), _ => String::new() };
            self.clases_hir.push(hir::Clase { nombre: c.nombre.clone(), base: base_externa, estructura: est_indice, crear, campos: campos_hir, eventos, funciones: funciones_clase });
        }
        self.clase = None;
        funciones
    }

    /// `Clase(yo)`: un objeto de la clase de script unido al objeto del anfitrión `yo`, con sus campos a su valor
    /// inicial (lo que el anfitrión de WebAssembly hace con `Clase.crear`). Lo usa un anfitrión escrito en Rau.
    pub(crate) fn crear_de_clase(&mut self, nombre: &str, args: &[ast::Expr], span: &Span, amb: &mut Ambito) -> (Expr, Tipo) {
        let error = (Expr::Entero(0), Tipo::Error);
        let est = self.estructuras[nombre].clone();
        if args.len() != 1 {
            for a in args { self.expr(a, amb); }
            self.error(Diagnostico::new(format!("`{nombre}` es una clase de script: se crea con el objeto del anfitrión al que se une, `{nombre}(yo)`"), span.clone(), "número de argumentos incorrecto"));
            return error;
        }
        let t_yo = est.campos[0].1;
        let (h, t) = self.expr_con_esperado(&args[0], amb, Some(t_yo));
        let h = self.coaccionar(h, t, t_yo, &args[0].span, || format!("el argumento 1 de `{nombre}` es de tipo {t_yo}"));
        if self.ext.avisos_base.is_none() {
            return self.solo_en_funciones(&format!("`{nombre}(yo)`"), span);
        }
        match self.clases_hir.iter().find(|c| c.nombre == nombre) {
            Some(c) => (Expr::Llamar(c.crear, vec![h]), Tipo::Estructura(est.nombre)),
            None => error,
        }
    }

    fn solo_en_funciones(&mut self, que: &str, span: &Span) -> (Expr, Tipo) {
        self.error(Diagnostico::new(format!("{que} solo se puede usar en funciones y en el código del programa"), span.clone(), "aquí no")
            .con_nota("no en los `cuando` ni en los valores iniciales de campos y variables globales, que se comprueban antes que las clases"));
        (Expr::Entero(0), Tipo::Error)
    }

    /// `avisar(objeto, "evento", datos...)`: ejecuta los `cuando evento` de la clase del objeto, en orden (con sus
    /// filtros), como hace el anfitrión con cada nodo. Va a la función `Clase.avisar.evento`, que se crea la primera vez.
    pub(crate) fn avisar(&mut self, args: &[ast::Expr], span: &Span, amb: &mut Ambito) -> (Expr, Tipo) {
        let error = (Expr::Entero(0), Tipo::Error);
        let Some(ExprK::Texto(evento)) = args.get(1).map(|a| &a.kind) else {
            for a in args { self.expr(a, amb); }
            self.error(Diagnostico::new("`avisar` recibe un objeto de una clase de script, el nombre de un evento (un texto tal cual) y los datos del evento", span.clone(), "argumentos incorrectos")
                .con_nota("por ejemplo: `avisar(jugador, \"toca\", otro)`"));
            return error;
        };
        let evento = evento.to_string();
        let (ho, t) = self.expr(&args[0], amb);
        let clase = match t {
            Tipo::Estructura(n) => self.clases_hir.iter().position(|c| c.nombre == n),
            _ => None,
        };
        let datos = self.ext.eventos.get(&evento).cloned();
        if clase.is_none() || datos.as_ref().is_none_or(|d| d.len() != args.len() - 2) {
            for a in &args[2..] { self.expr(a, amb); }
            if t == Tipo::Error {
                return error;
            }
            if clase.is_none() {
                self.error(Diagnostico::new("`avisar` necesita un objeto de una clase de script", args[0].span.clone(), format!("esto es {t}")));
            } else if let Some(d) = datos {
                self.error(Diagnostico::new(format!("el evento `{evento}` da {}, pero `avisar` recibe {}", pistas::cuantos(d.len(), "dato"), args.len() - 2), span.clone(), "número de datos incorrecto"));
            } else {
                self.error(Diagnostico::new(format!("el evento `{evento}` no existe"), args[1].span.clone(), "evento desconocido"));
            }
            return error;
        }
        let (clase, datos) = (clase.expect("comprobada"), datos.expect("comprobados"));
        let mut hs = vec![ho];
        for (k, (a, &tp)) in args[2..].iter().zip(&datos).enumerate() {
            let (h, t) = self.expr_con_esperado(a, amb, Some(tp));
            hs.push(self.coaccionar(h, t, tp, &a.span, || format!("el dato {} de `{evento}` es de tipo {tp}", k + 1)));
        }
        let Some(base) = self.ext.avisos_base else {
            return self.solo_en_funciones("`avisar`", span);
        };
        let nombre = format!("{}.avisar.{evento}", self.clases_hir[clase].nombre);
        let i = match self.ext.avisos.iter().position(|(n, ..)| *n == nombre) {
            Some(i) => i,
            None => {
                self.ext.avisos.push((nombre, clase, evento));
                self.ext.avisos.len() - 1
            }
        };
        (Expr::Llamar(base + i as u32, hs), Tipo::Nada)
    }

    /// Las funciones de `avisar` (ver `avisar`): cada una llama, en orden, a los `cuando` de su evento en su clase.
    pub(crate) fn funciones_de_avisos(&self) -> Vec<hir::Funcion> {
        self.ext.avisos.iter().map(|(nombre, clase, evento)| {
            let c = &self.clases_hir[*clase];
            let mut tipos = vec![Tipo::Estructura(self.estructuras[&c.nombre].nombre)];
            tipos.extend(self.ext.eventos[evento].iter().copied());
            let cuerpo = c.eventos.iter().filter(|e| e.evento == *evento)
                .map(|e| Sent::Expr(Expr::Llamar(e.funcion, (0..tipos.len() as u32).map(Expr::Local).collect())))
                .collect();
            hir::Funcion { nombre: nombre.clone(), pos: Pos::NINGUNA, n_params: tipos.len(), tipos_locales: tipos, retorno: Tipo::Nada, cuerpo }
        }).collect()
    }
}

/// `==`/`!=` entre objetos externos: comparan el manejador.
pub(crate) fn comparar_externos(cmp: Cmp, a: Expr, b: Expr, pos: Pos) -> Expr {
    Expr::Binaria(Op::CmpEntero(cmp), Box::new(a), Box::new(b), pos)
}

/// Tipos que no caben en un objeto externo.
pub(crate) fn es_externo(t: Tipo) -> Option<&'static str> {
    match t {
        Tipo::Externo(n) => Some(n),
        _ => None,
    }
}
