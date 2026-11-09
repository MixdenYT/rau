# {NOMBRE}

{RESUMEN}

## Cómo se trabaja en este repositorio

Lo lleva el **Estudio de agentes**: cada tarea del equipo es una rama `estudio/…` y una Pull Request.

1. Un agente hace la tarea y la sube como Pull Request.
2. GitHub Actions ejecuta `.estudio/capturar.sh`, que compila, ejecuta y saca capturas, y las comenta en la PR (las imágenes quedan en la rama `capturas`).
3. El QA del estudio revisa el código y las capturas. Si hay fallos, el agente los corrige en la misma PR.
4. Cuando el QA aprueba, la PR se fusiona sola en `main`.

- `docs/` — diseño, guion, investigación y demás documentos del equipo
- `.estudio/capturar.sh` — cómo compilar, ejecutar y capturar el proyecto
