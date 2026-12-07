# Construye el servidor (Rau compila el programa a un ejecutable) y lo sirve junto a la carpeta publico/.
# Se construye desde la raíz del repositorio:  docker build -f sitio_mixden/Dockerfile -t mixden .
# No hay que instalar nada: la `rau` de partida del repositorio (`semilla/`) rehace la orden desde sus fuentes.
FROM debian:bookworm-slim AS construir
WORKDIR /rau
COPY . .
RUN sh herramientas/construir.sh \
    && target/rau-propio/rau compilar sitio_mixden/servidor.rau -o /mixden

FROM debian:bookworm-slim
RUN useradd --system --create-home mixden
WORKDIR /app
COPY --from=construir /mixden /app/mixden
COPY sitio_mixden/publico /app/publico
USER mixden
ENV PORT=8080
EXPOSE 8080
CMD ["/app/mixden"]
