import { defineConfig } from "vite";

export default defineConfig({
  root: "web",
  base: "./",
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1"
  }
});
