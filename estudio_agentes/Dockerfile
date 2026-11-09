# Estudio de agentes: construye Ara, compila el servidor, el trabajador y el gitero a ejecutables y los sirve con la web.
# Se construye desde la raíz del repositorio:  docker build -f estudio_agentes/Dockerfile -t estudio .
# En Railway: variable RAILWAY_DOCKERFILE_PATH=estudio_agentes/Dockerfile y un volumen montado en /data.
FROM rust:slim-bookworm AS construir
WORKDIR /ara
COPY . .
RUN cargo build --release -p ara_cli \
    && mkdir -p /estudio \
    && cd estudio_agentes \
    && ../target/release/ara compilar servidor.ara -o /estudio/servidor \
    && ../target/release/ara compilar trabajador.ara -o /estudio/trabajador \
    && ../target/release/ara compilar gitero.ara -o /estudio/gitero

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl jq procps zstd && rm -rf /var/lib/apt/lists/*
# Claude Code (para el modo «Claude Code en el servidor»: los agentes trabajan con la suscripción del dueño)
RUN curl -fsSL https://claude.ai/install.sh | bash \
    && cp -L /root/.local/bin/claude /usr/local/bin/claude \
    && claude --version
ENV DISABLE_AUTOUPDATER=1
# La IA propia del servidor: Ollama (solo CPU; las librerías de GPU no hacen falta y se quitan para aligerar)
RUN curl -fsSL https://ollama.com/install.sh | sh \
    && rm -rf /usr/local/lib/ollama/cuda_* /usr/local/lib/ollama/rocm* /usr/lib/ollama/cuda_* /usr/lib/ollama/rocm* \
    && ollama --version || true
WORKDIR /app
COPY --from=construir /estudio/ /app/
COPY estudio_agentes/publico /app/publico
COPY estudio_agentes/plantillas /app/plantillas
COPY estudio_agentes/arrancar.sh /app/arrancar.sh
COPY estudio_agentes/trabajador-claude.sh /app/trabajador-claude.sh
COPY estudio_agentes/trabajador-local.sh /app/trabajador-local.sh
ENV PORT=8080 DATA_DIR=/data TRABAJADORES=4
EXPOSE 8080
CMD ["sh", "/app/arrancar.sh"]
