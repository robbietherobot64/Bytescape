import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  base: "/app/",
  build: {
    // Don't add crossorigin to scripts - breaks basic auth credential forwarding
    modulePreload: false,
  },
  server: {
    port: 1420,
    strictPort: true,
  },
});
