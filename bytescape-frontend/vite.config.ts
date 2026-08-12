import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  appType: "spa",
  server: {
    port: 1420,
    strictPort: true,
    proxy: {
      "/api": "http://localhost:8080",
      "/xrpc": "http://localhost:8080",
      "/oauth": "http://localhost:8080",
      "/.well-known": "http://localhost:8080",
      "/uploads": "http://localhost:8080",
    },
  },
});
