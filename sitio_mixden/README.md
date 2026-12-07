# Web de Mixden, servida por un programa en Rau

`servidor.rau` es un servidor HTTP escrito en Rau (usa las funciones `tcp_*` y `entorno` de la biblioteca estándar). Sirve cualquier archivo de `publico/` (páginas, estilos, scripts, datos e imágenes, con su tipo y su `Content-Length`; `/tienda` encuentra `tienda.html`). Trae una web de ejemplo (inicio, proyectos, tienda y 404, con tema negro, verde y morado): para servir otra, basta con cambiar el contenido de `publico/`.

```bash
rau sitio_mixden/servidor.rau                    # desde esta carpeta: cd sitio_mixden && rau servidor.rau
rau compilar servidor.rau -o mixden && ./mixden  # o como ejecutable independiente
PORT=3000 ./mixden                               # el puerto sale de PORT (8080 por defecto)
```

El servidor debe ejecutarse desde la carpeta que contiene `publico/`.

## Despliegue

El `Dockerfile` construye Rau con Rau (`sh herramientas/construir.sh`, desde la `rau` de partida del repositorio, sin instalar nada), compila el servidor a un ejecutable y lo empaqueta con `publico/`. Escucha en `$PORT`, así que sirve para Railway, Fly.io o cualquier plataforma con contenedores:

```bash
docker build -f sitio_mixden/Dockerfile -t mixden .   # desde la raíz del repositorio
docker run -p 8080:8080 mixden
```

## Límites (es una prueba)

- Un solo hilo con `tcp_esperar`: lee y envía a varias conexiones a la vez sin bloquearse, así que un cliente lento no frena a los demás (se abandona tras 2 segundos sin avanzar). No es para tráfico alto: todo pasa por un solo núcleo.
- Solo HTTP, sin TLS: la plataforma de despliegue debe poner el HTTPS delante.
- Solo `GET` y `HEAD`, una conexión por petición (sin keep-alive), sin compresión y sin rangos. Las páginas HTML se revalidan siempre y el resto se guarda una hora.
- Rutas seguras: se rechazan `..`, los archivos que empiezan por punto, `//`, `\\` y `%` (no se decodifican porcentajes).
- El logotipo es una «M» geométrica provisional (no está el logo del canal ni el guacamayo).
- La tienda aún no tiene enlace (Spreadshop) y no hay portal privado: ambos necesitan decisiones tuyas.
- El `Dockerfile` no se ha podido probar en este entorno; el servidor sí se probó con `curl`.
