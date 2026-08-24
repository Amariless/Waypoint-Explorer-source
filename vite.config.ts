import { defineConfig } from "vite";

// Igual que en Sonora: puerto fijo (coincide con tauri.conf.json), no vaciar
// el output cuando Tauri hace watch, e ignorar src-tauri para no
// re-triggerear el bundler con cada `cargo build`.
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1421,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: "esnext",
    minify: "esbuild",
    sourcemap: true,
  },
});
