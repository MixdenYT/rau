# Un servidor web escrito en Rau

`servidor.rau` es un servidor HTTP hecho con las funciones `tcp_*` y `entorno` de la biblioteca. Sirve cualquier archivo de `publico/` (páginas, estilos, scripts, datos e imágenes, con su tipo y su `Content-Length`; `/pagina` encuentra `pagina.html`, y si existe `publico/404.html` es la página de «no encontrado»).

```bash
cd ejemplos/servidor
rau servidor.rau                                     # http://localhost:8080
rau compilar servidor.rau -o servidor && ./servidor  # o como ejecutable independiente
PORT=3000 ./servidor                                 # el puerto sale de PORT (8080 por defecto)
```

Debe ejecutarse desde la carpeta que contiene `publico/`.

## Límites

- Un solo hilo con `tcp_esperar`: atiende varias conexiones a la vez sin bloquearse (un cliente lento se abandona tras 2 segundos sin avanzar), pero todo pasa por un solo núcleo.
- Solo HTTP, sin TLS: para publicarlo hace falta algo delante que ponga el HTTPS.
- Solo `GET` y `HEAD`, una conexión por petición (sin keep-alive), sin compresión y sin rangos.
- Rutas seguras: se rechazan `..`, los archivos que empiezan por punto, `//`, `\` y `%` (no se decodifican porcentajes).
