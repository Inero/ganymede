import { rolldown } from "rolldown";
import { defineConfig, type Plugin } from "vite";

const moduleType = "application/vnd.ganymede.module+json";

function hermesModules(): Plugin {
  return {
    name: "ganymede-modules",
    configureServer(server) {
      server.middlewares.use(async (req, res, next) => {
        if (req.method !== "GET" || req.headers.accept !== moduleType || !req.url) return next();
        try {
          const transformed = await server.transformRequest(req.url);
          if (!transformed) return next();

          // Compile only the requested module. Vite already resolved its imports.
          const entry = "\0ganymede-entry";
          const bundle = await rolldown({
            input: entry,
            external: (id) => id !== entry,
            plugins: [{
              name: "ganymede-entry",
              resolveId: (id) => id === entry ? id : null,
              load: (id) => id === entry ? transformed.code : null,
            }],
          });
          try {
            const { output: [chunk] } = await bundle.generate({ format: "cjs" });
            if (!chunk || chunk.type !== "chunk" || chunk.dynamicImports.length) {
              throw new Error("Hermes development loading requires static imports");
            }
            res.setHeader("Content-Type", moduleType);
            res.setHeader("Cache-Control", "no-store");
            res.end(JSON.stringify({ code: chunk.code, imports: chunk.imports }));
          } finally {
            await bundle.close();
          }
        } catch (error) {
          server.config.logger.error(String(error));
          res.statusCode = 500;
          res.end(String(error));
        }
      });
    },
  };
}

export default defineConfig({
  plugins: [hermesModules()],
  oxc: { jsx: { runtime: "automatic" } },
  define: { "process.env.NODE_ENV": JSON.stringify("production") },
  build: {
    target: "es2017",
    minify: false,
    modulePreload: false,
    lib: {
      entry: "index.ts",
      name: "GanymedeApp",
      formats: ["iife"],
      fileName: () => "ganymede.js",
    },
    outDir: "dist",
    emptyOutDir: false,
  },
});
