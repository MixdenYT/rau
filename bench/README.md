# Benchmarks

Programas equivalentes en Ara y Python: recursión (`fib`), bucles con llamadas (`primos`), aritmética decimal (`pi`), textos (`textos`), listas (`criba`), una estructura con listas como las de un juego (`bandada`), una lista de objetos con textos (`objetos`) y llamadas a funciones pequeñas que el optimizador sustituye por su cuerpo (`inline.ara`, solo en Ara).

```bash
cargo build --release
python3 bench/correr.py '[["python3",["python3"]],["ara",["./target/release/ara"]]]'
```

El script se queda con el mejor de 5 intentos (variable `INTENTOS`) y comprueba que las salidas coinciden.
