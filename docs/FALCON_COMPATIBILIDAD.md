# Ara para Falcon Engine: compatibilidad y hoja de ruta

## Principio rector

Falcon Engine se desarrollará en Ara siempre que la capacidad pueda implementarse en el lenguaje o en sus bibliotecas. Ara conserva su identidad: lenguaje en español, sintaxis por sangría inspirada en Python, tipado estático inferido y compilación a código nativo/WebAssembly.

JavaScript no es una segunda implementación del motor. Solo podrá actuar como anfitrión de APIs externas que Ara no pueda invocar directamente en el destino elegido (por ejemplo, DOM/Web APIs en navegador o APIs de Electron). Cada uso debe tener una razón técnica documentada, una frontera pequeña y pruebas.

## Reparto de responsabilidades

| Área | Implementación objetivo |
|---|---|
| Estado del mundo, escenas y nodos | Ara |
| Transformaciones, vectores, matrices y geometría | Ara |
| Física 2D/3D, colisiones y consultas espaciales | Ara |
| Animación, partículas, navegación e IA | Ara |
| Recursos, serialización y lógica de importación | Ara |
| Renderizador, comandos de dibujo y gestión de GPU | Ara |
| API específica de plataforma (ventana, superficie, presentación, entrada/audio del sistema) | Ara mediante FFI cuando sea posible |
| Editor visual y paneles de interfaz | DOM/JS permitido como aplicación de escritorio, no como núcleo del motor |
| Adaptador de navegador/Electron | JS solo cuando la API anfitriona lo exija |

## Capacidades que Ara debe ampliar

1. **Biblioteca matemática gráfica**: vectores 2D/3D/4D, matrices 4x4, coordenadas homogéneas, cámaras, proyecciones, cuaterniones y utilidades de color. Primer módulo: `bibliotecas/graficos.ara`.
2. **Memoria y datos de GPU**: buffers tipados, alineación, vistas de memoria y conversión segura a bytes para FFI.
3. **FFI multiplataforma**: ampliar más allá de Windows x64; definir ABI, punteros, estructuras y callbacks con reglas seguras.
4. **Concurrencia y trabajos**: tareas paralelas deterministas para preparación de recursos, animación y simulación.
5. **API gráfica de bajo nivel**: bindings en Ara para OpenGL/Vulkan/Direct3D según backend y plataforma; el backend nativo debe permanecer en Ara.
6. **Recursos y formatos**: lectura/escritura binaria eficiente, imágenes, mallas, shaders y paquetes.
7. **Diagnóstico**: perfilador, temporizadores de alta resolución, trazas y estadísticas accesibles desde Ara.

## Reglas para aceptar código JS

- JS solo puede ser un adaptador de API que no esté disponible en Ara para el destino actual.
- La lógica, estado y decisiones del motor no se duplican en JS.
- El adaptador no debe ser propietario de la simulación ni de los datos de escena.
- Toda frontera Ara↔JS se mide y se minimizan los cruces mediante lotes/buffers.
- Cada adaptador tiene una interfaz Ara estable y pruebas de equivalencia.
- Si Ara incorpora la capacidad necesaria, se elimina el adaptador JS correspondiente.

## Verificación

- Cada biblioteca nueva incluye ejemplos ejecutables en Ara y pruebas automatizadas.
- Las implementaciones Ara se comparan con una referencia matemática independiente para matrices, vectores y transformaciones.
- Los destinos JIT, nativo y WebAssembly deben conservar los mismos resultados dentro de las tolerancias definidas.
- No se declara una capacidad como compatible hasta que CI la compile y pruebe.



## ARA-MEM-02: primer bloque de buffers de malla

La rama `codex/ara-buffers-gpu` añade `bibliotecas/buffers.ara` con `BufferMalla`, cuyo estado y operaciones son Ara:

- Flujo por vértice con posición XYZ, normal XYZ, UV y color RGBA (12 valores), más generación procedural de cubos, planos y rejillas de terreno indexados con normales y UV correctos.
- Índices de triángulos con comprobación de rango.
- Lectura y actualización de posición, normal, UV y color por vértice.
- Validación de longitud, triángulos e índices.
- Cálculo del tamaño de destino al convertir a `Float32Array` y `Uint32Array`.

El adaptador de GPU seguirá convirtiendo los datos de Ara a los tipos que exige WebGL/WebGPU y subiéndolos al dispositivo. No se ha fingido que una lista de Ara sea ya memoria GPU ni se ha añadido una dependencia de JavaScript al módulo. Esta es la primera capa de datos; quedan pendientes las vistas binarias, alineación, subrangos, reutilización de memoria y sincronización con recursos GPU.

## Auditoría del Falcon Engine existente

La inspección del repositorio `MixdenYT/Falcon-engine` confirma que ya hay una migración parcial a Ara, pero todavía no cumple el objetivo de que el núcleo sea Ara:

- `src/motor/ara/fisica2d.ara` contiene el cálculo de física 2D y se compara paso a paso con la implementación anterior.
- `src/motor/ara/espacio3d.ara` contiene rayos AABB y búsqueda A*; sus pruebas comparan resultados con Three.js/JavaScript.
- `src/motor/ara/nucleo.ara` expone clases finas para cargar el núcleo WebAssembly desde el anfitrión.
- `src/ara/motor.ara` describe la API que los scripts de juego usan para acceder a nodos y eventos.
- Sin embargo, `src/motor/mundo.js` todavía posee el árbol de nodos, el ciclo de vida y parte de la simulación; `src/motor/mundo3d.js` todavía resuelve en JavaScript el movimiento de personajes, la caída de cuerpos empujables y las colisiones 3D. La escena y la presentación dependen de Three.js.

Por tanto, no se debe confundir «los scripts del juego ya se escriben en Ara» con «el motor ya está implementado en Ara». La segunda afirmación aún sería falsa.

### Orden de migración del núcleo

1. Llevar a Ara el solucionador de movimiento y colisiones 3D, manteniendo Three.js únicamente como proveedor de geometrías y cajas de colisión.
2. Trasladar a Ara la propiedad del estado del mundo, nodos, jerarquía, eventos y ciclo de simulación; el anfitrión solo sincronizará entrada, ventana y presentación.
3. Convertir el renderizador en una API de comandos y recursos controlada por Ara. El adaptador WebGL/WebGPU o el backend nativo ejecutará esos comandos, sin decidir qué debe dibujarse.
4. Mover animación, navegación, IA y sistemas de partículas a módulos Ara, con pruebas de equivalencia y rendimiento antes de retirar cada ruta antigua.

### Límites actuales del lenguaje y del anfitrión

- En WebAssembly, las declaraciones `externa` permiten importar funciones del anfitrión. En el destino web, el pequeño adaptador JavaScript seguirá siendo necesario para acceder a Canvas, WebGL/WebGPU, DOM y APIs del navegador.
- La FFI nativa documentada actualmente se centra en DLL de Windows x64; el acceso directo a memoria y las llamadas indirectas a punteros también están documentados para ese destino.
- El ejemplo `ejemplos/ventana_cubo.ara` demuestra que Ara ya puede crear una ventana Win32 y llamar a OpenGL moderno mediante punteros de función, sin alojar el bucle del motor en JavaScript.
- Antes de prometer Vulkan, Direct3D 12, Linux o macOS como backends nativos, deben añadirse sus bindings, ABI y pruebas específicas. No se consideran compatibles solo por existir una FFI genérica.

## Próximas fases

- **ARA-GFX-01**: implementación en PR #1; vectores 2D/3D/4D, matrices 4×4, coordenadas homogéneas, traslación, escala, rotaciones, perspectiva, ortográfica, vista, transposición y cuaterniones. Falta completar la matriz CI de la última revisión.
- **ARA-MEM-02**: primer buffer de malla en PR #2; faltan vistas binarias, alineación, subrangos, memoria reutilizable y sincronización GPU.
- **ARA-FFI-03**: ABI y FFI multiplataforma con pruebas nativas.
- **ARA-GPU-04**: capa gráfica de comandos y bindings nativos.
- **ARA-ENGINE-05**: trasladar propiedad del mundo, escenas y bucle principal desde JS a Ara.
- **ARA-ENGINE-06**: física 3D, animación, recursos y renderizado controlados por Ara.

Las fases son incrementales: no se sustituye una ruta existente hasta que la ruta Ara equivalente esté probada y el rendimiento medido.
