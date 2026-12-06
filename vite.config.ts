import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { resolve } from "path";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: "chrome105",
    rollupOptions: {
      input: {
        settings: resolve(__dirname, "settings.html"),
        popup: resolve(__dirname, "popup.html"),
        fixbutton: resolve(__dirname, "fixbutton.html"),
        toast: resolve(__dirname, "toast.html"),
      },
    },
  },
});
