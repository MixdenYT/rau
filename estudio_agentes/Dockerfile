# Estudio de agentes: construye Rau, compila el servidor, el trabajador y el gitero a ejecutables y los sirve con la web.
# Se construye desde la raíz del repositorio:  docker build -f estudio_agentes/Dockerfile -t estudio .
# En Railway: variable RAILWAY_DOCKERFILE_PATH=estudio_agentes/Dockerfile y un volumen montado en /data.
# (Sin compilar Rust, cuando haya una publicación con `rau-propio-linux-x86_64`: en esta primera etapa basta una
# `debian:bookworm-slim` con curl, `RAU_DESTINO=/usr/local/bin sh instalar.sh` y las mismas tres órdenes
# `rau compilar`; ver `sitio_mixden/Dockerfile.sin-rust`.)
FROM rust:slim-bookworm AS construir
WORKDIR /rau
COPY . .
RUN cargo build --release -p rau_cli \
    && mkdir -p /estudio \
    && cd estudio_agentes \
    && ../target/release/rau compilar servidor.rau -o /estudio/servidor \
    && ../target/release/rau compilar trabajador.rau -o /estudio/trabajador \
    && ../target/release/rau compilar gitero.rau -o /estudio/gitero

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl jq procps zstd \
        git python3 python3-pil python3-numpy unzip fontconfig imagemagick ffmpeg \
        xvfb xauth libgl1 libgl1-mesa-dri libglu1-mesa libxcursor1 libxinerama1 libxi6 libxrandr2 \
        xz-utils libxrender1 libxkbcommon0 libsm6 libxxf86vm1 libxfixes3 libegl1 \
    && rm -rf /var/lib/apt/lists/*
# Los agentes con Claude Code trabajan como este usuario sin privilegios: no ven /data (tokens y estado del estudio)
RUN useradd -m -s /bin/bash agente
# Godot 4 (sin pantalla) para que los agentes comprueben que el juego importa y compila antes de entregar
ARG GODOT_VERSION=4.6
RUN curl -fsSL -o /tmp/godot.zip "https://github.com/godotengine/godot/releases/download/${GODOT_VERSION}-stable/Godot_v${GODOT_VERSION}-stable_linux.x86_64.zip" \
    && unzip -q /tmp/godot.zip -d /tmp/godot \
    && mv /tmp/godot/Godot_v${GODOT_VERSION}-stable_linux.x86_64 /usr/local/bin/godot \
    && chmod 755 /usr/local/bin/godot && rm -rf /tmp/godot /tmp/godot.zip \
    && godot --headless --version || echo "Godot no se pudo instalar: los agentes trabajarán sin él"
# Blender (sin pantalla) para modelar y animar en 3D por script: la última versión de la serie elegida
ARG BLENDER_SERIE=5.1
RUN v=$(curl -fsSL "https://download.blender.org/release/Blender${BLENDER_SERIE}/" | grep -o "blender-${BLENDER_SERIE}\.[0-9]*-linux-x64\.tar\.xz" | sort -uV | tail -1) \
    && curl -fsSL "https://download.blender.org/release/Blender${BLENDER_SERIE}/$v" | tar -xJ -C /opt \
    && ln -sf /opt/blender-${BLENDER_SERIE}*-linux-x64/blender /usr/local/bin/blender \
    && blender -b --version | head -1 || echo "Blender no se pudo instalar: el modelado 3D irá sin él"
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
