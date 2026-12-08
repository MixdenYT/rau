# Web de Rau

Sitio estático generado a partir de los documentos del repositorio (`docs/GUIA.md`, `docs/ESPECIFICACION.md`, `docs/INVESTIGACION.md` y `ROADMAP.md`) más una página de inicio.

```bash
rau web/construir.rau               # escribe web/sitio/
python3 -m http.server -d web/sitio # para verlo en http://localhost:8000
```

El generador está escrito en Rau (convierte él mismo el Markdown, sin dependencias). Resalta el código Rau, reescribe los enlaces entre documentos y comprueba que todos los enlaces internos (páginas y anclas) existen: si alguno está roto, falla. Tema claro y oscuro (sigue al sistema y se puede cambiar), sin JavaScript ni fuentes externas. El flujo `.github/workflows/web.yml` lo publica en GitHub Pages al subir cambios a `main` (hay que activar Pages con la fuente «GitHub Actions» en los ajustes del repositorio; el flujo nunca se ha ejecutado de verdad).

La mascota (el guacamayo) todavía no está en la web: el logotipo es un emoji y el icono, una «R» geométrica. Cuando haya arte definitivo, basta con añadirlo a `construir.rau`.
