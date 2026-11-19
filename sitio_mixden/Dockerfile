# Construye el servidor (Ara compila el programa a un ejecutable) y lo sirve junto a la carpeta publico/.
# Se construye desde la raíz del repositorio:  docker build -f sitio_mixden/Dockerfile -t mixden .
FROM rust:slim-bookworm AS construir
WORKDIR /ara
COPY . .
RUN cargo build --release -p ara_cli \
    && ./target/release/ara compilar sitio_mixden/servidor.ara -o /mixden

FROM debian:bookworm-slim
RUN useradd --system --create-home mixden
WORKDIR /app
COPY --from=construir /mixden /app/mixden
COPY sitio_mixden/publico /app/publico
USER mixden
ENV PORT=8080
EXPOSE 8080
CMD ["/app/mixden"]
