// Service worker mínimo: permite instalar el estudio como app en Android.
// No guarda nada en caché: el estado siempre viene en vivo del servidor.
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));
self.addEventListener("fetch", () => {});
