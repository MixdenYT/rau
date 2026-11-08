# Estudio de agentes: construye Ara, compila el servidor y el trabajador a ejecutables y los sirve con la web.
# Se construye desde la raíz del repositorio:  docker build -f estudio_agentes/Dockerfile -t estudio .
# En Railway: variable RAILWAY_DOCKERFILE_PATH=estudio_agentes/Dockerfile y un volumen montado en /data.
FROM rust:slim-bookworm AS construir
WORKDIR /ara
COPY . .
RUN cargo build --release -p ara_cli \
    && mkdir -p /estudio \
    && cd estudio_agentes \
    && ../target/release/ara compilar servidor.ara -o /estudio/servidor \
    && ../target/release/ara compilar trabajador.ara -o /estudio/trabajador

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=construir /estudio/ /app/
COPY estudio_agentes/publico /app/publico
COPY estudio_agentes/arrancar.sh /app/arrancar.sh
ENV PORT=8080 DATA_DIR=/data TRABAJADORES=4
EXPOSE 8080
CMD ["sh", "/app/arrancar.sh"]
