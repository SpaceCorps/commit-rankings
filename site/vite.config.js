import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite-plus";

// Vite+ builds two things. `vp build --ssr` bundles the pages' React components, so that
// scripts/gen.mjs can render them to plain HTML without node_modules. `vp build` then makes the
// script and stylesheet, with the classes found in that bundle (src/site.css), so it runs second.
export default defineConfig(({ isSsrBuild }) => ({
  publicDir: false,
  plugins: isSsrBuild ? [] : [tailwindcss()],
  oxc: { jsx: { runtime: "automatic" } },
  resolve: { dedupe: ["react", "react-dom"] },
  define: isSsrBuild ? { "process.env.NODE_ENV": '"production"' } : {},
  ssr: { noExternal: true },
  build: isSsrBuild
    ? {
        outDir: "build/server",
        emptyOutDir: true,
        rollupOptions: {
          input: "src/pages.jsx",
          // Only the components the pages use, so the stylesheet stays small too.
          treeshake: {
            moduleSideEffects: false,
            propertyWriteSideEffects: false,
            manualPureFunctions: ["React", "React$1", "forwardRef", "memo", "createContext", "cva"],
          },
          // "use client" means nothing here.
          onwarn: (warning, warn) => warning.code !== "MODULE_LEVEL_DIRECTIVE" && warn(warning),
        },
      }
    : {
        outDir: "build/client",
        emptyOutDir: true,
        manifest: "manifest.json",
        rollupOptions: { input: "src/main.js" },
      },
}));
