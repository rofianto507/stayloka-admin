import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  server: {
    // Harus sama dengan CMS_ORIGIN di server/.env.
    port: 5173,
    strictPort: true,
    // Satu origin dengan API, sama seperti di produksi lewat reverse proxy.
    proxy: {
      "/api": "http://127.0.0.1:8080",
      "/uploads": "http://127.0.0.1:8080",
      "/media": "http://127.0.0.1:8080",
    },
  },
});
