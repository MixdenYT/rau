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

1. **Biblioteca matemática gráfica**: vectores 2D/3D, matrices 4x4, transformaciones y utilidades de color. Primer módulo: `bibliotecas/graficos.ara`.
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

## Próximas fases

- **ARA-GFX-01**: primitivas matemáticas gráficas en Ara (vectores, matrices, transformaciones).
- **ARA-MEM-02**: buffers tipados y vistas de memoria aptas para FFI/GPU.
- **ARA-FFI-03**: ABI y FFI multiplataforma con pruebas nativas.
- **ARA-GPU-04**: capa gráfica de comandos y bindings nativos.
- **ARA-ENGINE-05**: trasladar propiedad del mundo, escenas y bucle principal desde JS a Ara.
- **ARA-ENGINE-06**: física 3D, animación, recursos y renderizado controlados por Ara.

Las fases son incrementales: no se sustituye una ruta existente hasta que la ruta Ara equivalente esté probada y el rendimiento medido.
