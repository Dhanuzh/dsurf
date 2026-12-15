// Builds each screen into one script + one stylesheet in ../ui/gen, which
// dsurf serves like its other UI files (include_bytes! in browser.rs).
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

export default defineConfig({
  plugins: [svelte()],
  build: {
    outDir: "../ui/gen",
    emptyOutDir: true,
    target: "chrome120",
    cssCodeSplit: true,
    minify: true,
    sourcemap: false,
    rollupOptions: {
      input: { settings: "src/settings/main.ts" },
      output: {
        format: "es",
        entryFileNames: "[name].js",
        chunkFileNames: "[name].js",
        assetFileNames: "[name][extname]",
      },
    },
  },
});
