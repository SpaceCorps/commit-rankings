import { defineConfig } from "vite-plus";

// Vite+ builds the script and stylesheet. scripts/gen.mjs writes the pages around them, from the
// exported data, and can run again without rebuilding these.
export default defineConfig({
  publicDir: false,
  build: {
    outDir: "build",
    emptyOutDir: true,
    manifest: "manifest.json",
    rollupOptions: { input: "src/main.js" },
  },
});
