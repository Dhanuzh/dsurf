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
      input: {
        settings: "src/settings/main.ts",
        start: "src/start/main.ts",
        pick: "src/pick/main.ts",
        menu: "src/menu/main.ts",
        bookmarks: "src/bookmarks/main.ts",
        boost: "src/boost/main.ts",
        calendar: "src/calendar/main.ts",
        welcome: "src/welcome/main.ts",
        hub: "src/hub/main.ts",
        library: "src/library/main.ts",
        work: "src/work/main.ts",
        agents: "src/agents/main.ts",
        notes: "src/notes/main.ts",
        agent: "src/agent/main.ts",
        tasks: "src/tasks/main.ts",
        whatsnew: "src/whatsnew/main.ts",
        warn: "src/warn/main.ts",
        tools: "src/tools/main.ts",
        float: "src/float/main.ts",
        app: "src/side/main.ts",
      },
      output: {
        format: "es",
        entryFileNames: "[name].js",
        chunkFileNames: "[name].js",
        assetFileNames: "[name][extname]",
        // Fixed chunk names: dsurf lists each file it serves (browser.rs).
        manualChunks(id) {
          // Svelte and src/lib in one file every screen loads.
          if (id.includes("node_modules") || id.includes("/src/lib/")) return "shared";
          return undefined;
        },
      },
    },
  },
});
