//! Dependencias de un proyecto Ara. Un proyecto tiene un `ara.toml` junto a su programa principal (o en una
//! carpeta superior):
//!
//! ```toml
//! [dependencias]
//! mates  = { ruta = "../mates" }
//! utiles = { git = "https://github.com/usuario/utiles", rev = "v1.0" }
//! ```
//!
//! Con eso, `importar mates.vectores` carga `vectores.ara` de la carpeta de `mates`. Las dependencias por git
//! se descargan con `ara instalar` en `.ara/paquetes/<nombre>`. No hay registro central: cada dependencia
//! es una carpeta con archivos `.ara`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

/// De dónde sale una dependencia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origen {
    /// Una carpeta del disco, relativa a la del `ara.toml`.
    Ruta(String),
    /// Un repositorio git y, opcionalmente, una rama o etiqueta.
    Git { url: String, rev: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependencia {
    pub nombre: String,
    pub origen: Origen,
}

#[derive(Debug, Clone)]
pub struct Manifiesto {
    /// La carpeta que contiene el `ara.toml`.
    pub raiz: PathBuf,
    pub dependencias: Vec<Dependencia>,
}

pub const ARCHIVO: &str = "ara.toml";

/// En Windows, `canonicalize` da `\\?\C:\…`, que git no acepta: se deja `C:\…` (las rutas de red, tal cual).
fn sin_prefijo(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(resto) if resto.as_bytes().get(1) == Some(&b':') => PathBuf::from(resto),
        _ => p,
    }
}

fn nombre_valido(n: &str) -> bool {
    !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_') && !n.starts_with(|c: char| c.is_ascii_digit())
}

impl Manifiesto {
    /// Busca un `ara.toml` en `desde` y en sus carpetas superiores.
    pub fn buscar(desde: &Path) -> Result<Option<Manifiesto>, String> {
        let desde = if desde.as_os_str().is_empty() { Path::new(".") } else { desde };
        let absoluta = std::fs::canonicalize(desde).map(sin_prefijo).unwrap_or_else(|_| desde.to_path_buf());
        for carpeta in absoluta.ancestors() {
            let ruta = carpeta.join(ARCHIVO);
            if ruta.is_file() {
                let texto = std::fs::read_to_string(&ruta).map_err(|e| format!("no se pudo leer `{}`: {e}", ruta.display()))?;
                return Self::leer(carpeta, &texto).map(Some).map_err(|e| format!("{}: {e}", ruta.display()));
            }
        }
        Ok(None)
    }

    /// Interpreta el texto de un `ara.toml` que está en la carpeta `raiz`.
    pub fn leer(raiz: &Path, texto: &str) -> Result<Manifiesto, String> {
        let tabla: toml::Table = texto.parse().map_err(|e| format!("no es un TOML válido: {e}"))?;
        let mut dependencias = Vec::new();
        if let Some(deps) = tabla.get("dependencias") {
            let deps = deps.as_table().ok_or("`dependencias` debe ser una tabla")?;
            for (nombre, valor) in deps {
                if !nombre_valido(nombre) {
                    return Err(format!("`{nombre}` no es un nombre válido de dependencia (letras, números y `_`)"));
                }
                let t = valor.as_table().ok_or_else(|| format!("la dependencia `{nombre}` debe ser `{{ ruta = \"…\" }}` o `{{ git = \"…\" }}`"))?;
                let texto = |clave: &str| -> Result<Option<String>, String> {
                    match t.get(clave) {
                        None => Ok(None),
                        Some(v) => v.as_str().map(|s| Some(s.to_string())).ok_or_else(|| format!("`{clave}` de `{nombre}` debe ser un texto")),
                    }
                };
                let origen = match (texto("ruta")?, texto("git")?) {
                    (Some(r), None) => Origen::Ruta(r),
                    (None, Some(url)) => {
                        let rev = texto("rev")?;
                        // Que ni la dirección ni la rev puedan pasar por una opción de git.
                        if url.starts_with('-') || rev.as_deref().is_some_and(|r| r.starts_with('-')) {
                            return Err(format!("la dependencia `{nombre}` tiene una dirección o `rev` no válida"));
                        }
                        Origen::Git { url, rev }
                    }
                    _ => return Err(format!("la dependencia `{nombre}` necesita `ruta` o `git` (solo una de las dos)")),
                };
                dependencias.push(Dependencia { nombre: nombre.clone(), origen });
            }
        }
        Ok(Manifiesto { raiz: raiz.to_path_buf(), dependencias })
    }

    /// La carpeta de una dependencia.
    pub fn carpeta(&self, d: &Dependencia) -> PathBuf {
        match &d.origen {
            Origen::Ruta(r) => self.raiz.join(r),
            Origen::Git { .. } => self.raiz.join(".ara").join("paquetes").join(&d.nombre),
        }
    }

    /// El archivo que hay que leer para el módulo `clave` (`mates/vectores.ara`), si su primera parte
    /// es una dependencia: `mates` es la carpeta de la dependencia y el resto, la ruta dentro de ella.
    pub fn resolver(&self, clave: &str) -> Option<PathBuf> {
        let (primero, resto) = clave.split_once('/')?;
        let d = self.dependencias.iter().find(|d| d.nombre == primero)?;
        // La clave sale de nombres de identificadores, pero por si acaso: nada de salir de la carpeta.
        if resto.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
            return None;
        }
        Some(self.carpeta(d).join(resto))
    }

    /// Descarga las dependencias por git que falten. Las que ya están se dejan como están
    /// (para actualizar una, borra su carpeta de `.ara/paquetes`).
    pub fn instalar(&self, salida: &mut impl Write) -> Result<(), String> {
        let io = |e: std::io::Error| e.to_string();
        if self.dependencias.is_empty() {
            writeln!(salida, "No hay dependencias en {ARCHIVO}.").map_err(io)?;
        }
        for d in &self.dependencias {
            let destino = self.carpeta(d);
            match &d.origen {
                Origen::Ruta(r) => {
                    if !destino.is_dir() {
                        return Err(format!("la dependencia `{}` apunta a `{r}`, que no es una carpeta", d.nombre));
                    }
                    writeln!(salida, "✔ {} (ruta {r})", d.nombre).map_err(io)?;
                }
                Origen::Git { url, rev } => {
                    if destino.is_dir() {
                        writeln!(salida, "• {} ya está instalada en {}", d.nombre, destino.display()).map_err(io)?;
                        continue;
                    }
                    if let Some(padre) = destino.parent() {
                        std::fs::create_dir_all(padre).map_err(|e| format!("no se pudo crear `{}`: {e}", padre.display()))?;
                    }
                    let mut git = Command::new("git");
                    git.args(["clone", "--quiet", "--depth", "1"]);
                    if let Some(rev) = rev {
                        git.args(["--branch", rev]);
                    }
                    git.arg("--").arg(url).arg(&destino);
                    let r = git.output().map_err(|e| format!("no se pudo ejecutar `git`: {e}"))?;
                    if !r.status.success() {
                        let _ = std::fs::remove_dir_all(&destino);
                        return Err(format!("no se pudo descargar `{}` de {url}: {}", d.nombre, String::from_utf8_lossy(&r.stderr).trim()));
                    }
                    writeln!(salida, "✔ {} descargada en {}", d.nombre, destino.display()).map_err(io)?;
                }
            }
        }
        Ok(())
    }

    /// Lee el módulo `clave` de una dependencia: devuelve cómo mostrarlo y su texto.
    pub fn leer_modulo(&self, clave: &str) -> Option<(String, String)> {
        let ruta = self.resolver(clave)?;
        std::fs::read_to_string(&ruta).ok().map(|t| (ruta.display().to_string(), t))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn carpeta_temporal(nombre: &str) -> PathBuf {
        let c = std::env::temp_dir().join(format!("ara_paquetes_{}_{nombre}", std::process::id()));
        let _ = std::fs::remove_dir_all(&c);
        std::fs::create_dir_all(&c).unwrap();
        c
    }

    #[test]
    fn lee_dependencias_por_ruta_y_por_git() {
        let m = Manifiesto::leer(
            Path::new("/p"),
            "[proyecto]\nnombre = \"x\"\n\n[dependencias]\nmates = { ruta = \"../mates\" }\nutiles = { git = \"https://h/u\", rev = \"v1\" }\notra = { git = \"https://h/o\" }\n",
        )
        .unwrap();
        assert_eq!(m.dependencias.len(), 3);
        assert!(m.dependencias.contains(&Dependencia { nombre: "mates".into(), origen: Origen::Ruta("../mates".into()) }));
        assert!(m.dependencias.contains(&Dependencia { nombre: "utiles".into(), origen: Origen::Git { url: "https://h/u".into(), rev: Some("v1".into()) } }));
        let otra = m.dependencias.iter().find(|d| d.nombre == "otra").unwrap();
        assert_eq!(m.carpeta(otra), PathBuf::from("/p/.ara/paquetes/otra"));
        assert_eq!(Manifiesto::leer(Path::new("/p"), "").unwrap().dependencias.len(), 0);
    }

    #[test]
    fn rechaza_manifiestos_mal_hechos() {
        for (texto, trozo) in [
            ("[dependencias]\nm = 3\n", "debe ser"),
            ("[dependencias]\nm = { }\n", "necesita"),
            ("[dependencias]\nm = { ruta = \"a\", git = \"b\" }\n", "solo una"),
            ("[dependencias]\n\"../x\" = { ruta = \"a\" }\n", "nombre válido"),
            ("[dependencias]\nm = { git = \"--upload-pack=x\" }\n", "no válida"),
            ("[dependencias]\nm = { git = \"u\", rev = \"-x\" }\n", "no válida"),
            ("[dependencias]\nm = { ruta = 3 }\n", "debe ser un texto"),
            ("esto no es toml", "TOML"),
        ] {
            let e = Manifiesto::leer(Path::new("/p"), texto).unwrap_err();
            assert!(e.contains(trozo), "{texto}: {e}");
        }
    }

    #[test]
    fn resuelve_modulos_de_dependencias_sin_salir_de_su_carpeta() {
        let m = Manifiesto::leer(Path::new("/p"), "[dependencias]\nmates = { ruta = \"../mates\" }\n").unwrap();
        assert_eq!(m.resolver("mates/vectores.ara"), Some(PathBuf::from("/p/../mates/vectores.ara")));
        assert_eq!(m.resolver("mates/sub/x.ara"), Some(PathBuf::from("/p/../mates/sub/x.ara")));
        assert_eq!(m.resolver("otra/x.ara"), None);
        assert_eq!(m.resolver("mates.ara"), None);
        assert_eq!(m.resolver("mates/../secreto.ara"), None);
    }

    #[test]
    fn busca_el_manifiesto_en_las_carpetas_superiores() {
        let c = carpeta_temporal("buscar");
        std::fs::create_dir_all(c.join("src/hondo")).unwrap();
        std::fs::write(c.join(ARCHIVO), "[dependencias]\nm = { ruta = \"x\" }\n").unwrap();
        let m = Manifiesto::buscar(&c.join("src/hondo")).unwrap().unwrap();
        assert_eq!(m.raiz, sin_prefijo(std::fs::canonicalize(&c).unwrap()));
        std::fs::write(c.join(ARCHIVO), "[dependencias\n").unwrap();
        assert!(Manifiesto::buscar(&c).unwrap_err().contains("TOML"));
    }

    #[test]
    fn instala_desde_git_y_no_repite() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let c = carpeta_temporal("git");
        let repo = c.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(repo.join("util.ara"), "func doble(n: entero) -> entero:\n    devolver n * 2\n").unwrap();
        let git = |args: &[&str]| {
            let r = Command::new("git").current_dir(&repo).args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main"]).args(args).output().unwrap();
            assert!(r.status.success(), "{args:?}: {}", String::from_utf8_lossy(&r.stderr));
        };
        git(&["init", "--quiet"]);
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", "uno"]);
        git(&["tag", "v1"]);
        let proyecto = c.join("proyecto");
        std::fs::create_dir_all(&proyecto).unwrap();
        let toml = format!("[dependencias]\nlib = {{ git = {:?}, rev = \"v1\" }}\n", format!("file://{}", repo.display()));
        let m = Manifiesto::leer(&proyecto, &toml).unwrap();
        let mut salida = Vec::new();
        m.instalar(&mut salida).unwrap();
        assert!(String::from_utf8(salida).unwrap().contains("descargada"));
        assert!(m.leer_modulo("lib/util.ara").unwrap().1.contains("doble"));
        let mut otra = Vec::new();
        m.instalar(&mut otra).unwrap();
        assert!(String::from_utf8(otra).unwrap().contains("ya está instalada"));
        // Una dirección que no existe da un error claro y no deja carpetas a medias.
        let mala = Manifiesto::leer(&proyecto, "[dependencias]\nroto = { git = \"file:///no/existe\" }\n").unwrap();
        let e = mala.instalar(&mut Vec::new()).unwrap_err();
        assert!(e.contains("no se pudo descargar `roto`"), "{e}");
        assert!(!proyecto.join(".ara/paquetes/roto").exists());
    }

    #[test]
    fn una_ruta_inexistente_es_un_error() {
        let m = Manifiesto::leer(Path::new("/no/existe"), "[dependencias]\nm = { ruta = \"x\" }\n").unwrap();
        assert!(m.instalar(&mut Vec::new()).unwrap_err().contains("no es una carpeta"));
    }
}
