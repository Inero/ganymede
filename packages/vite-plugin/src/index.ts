import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { resolve } from "node:path";
import { build, type Plugin } from "vite";

const exec = promisify(execFile);

type GanymedeOptions  ={
  entry?: string;
  outDir?: string;
  hermesc?: string;
  bytecode?: boolean;
}

const ganymede =({entry = "./index.ts", outDir = "dist", hermesc = "hermesc", bytecode = true }: GanymedeOptions): Plugin => {
  const bundleName = "index.bundle.js";
  const bundlePath = `/${bundleName}`;

  let root: string;
  let outputDir: string;
  let production = false;

  return {
    name: "ganymede",

    config(_, { command, mode }) {
      production =
        command === "build" && mode === "production";

      return {
        appType: "custom",

        oxc: {
          jsx: {
            runtime: "automatic",
          },
        },

        define: {
          "process.env.NODE_ENV": JSON.stringify(
            production ? "production" : "development",
          ),
          __DEV__: JSON.stringify(!production),
        },

        build: {
          target: "es2020",
          outDir,
          minify: production,
          sourcemap: production ? true : "inline",
          modulePreload: false,
          reportCompressedSize: false,

          rolldownOptions: {
            input: entry,

            output: {
              format: "iife",
              name: "GanymedeApp",
              entryFileNames: bundleName,
              codeSplitting: false,
            },
          },
        },
      };
    },

    configResolved(config) {
      root = config.root;
      outputDir = resolve(root, config.build.outDir);
    },

    async configureServer(server) {
      let bundle: string | undefined;
      let pendingBundle: string | undefined;
      let revision = 0;

      // Serve the latest successful bundle.
      server.middlewares.use(bundlePath, (_, res) => {
        if (bundle === undefined) {
          res.statusCode = 503;
          res.end("Bundle not ready");
          return;
        }

        res.setHeader(
          "Content-Type",
          "application/javascript; charset=utf-8",
        );

        res.setHeader("Cache-Control", "no-store");
        res.setHeader("X-Ganymede-Revision", revision);

        res.end(bundle);
      });

      // Use Vite's own Rolldown build watcher.
      const watcher = await build({
        root,
        configFile: server.config.configFile ?? false,
        mode: "development",

        plugins: [
          {
            name: "ganymede:dev-bundle",
            enforce: "post",

            generateBundle(_, output) {
              const chunk = Object.values(output).find(
                (item) =>
                  item.type === "chunk" && item.isEntry,
              );

              if (!chunk || chunk.type !== "chunk") {
                this.error("Missing application bundle");
              }

              pendingBundle = chunk.code;
            },
          },
        ],

        build: {
          write: false,
          watch: {},
          minify: false,
          sourcemap: "inline",
          emptyOutDir: false,
          copyPublicDir: false,
        },
      });

      if (!("on" in watcher)) {
        throw new Error("Expected a Vite build watcher");
      }

      watcher.on("event", (event) => {
        switch (event.code) {
          case "BUNDLE_START": {
            pendingBundle = undefined;
            break;
          }

          case "BUNDLE_END": {
            if (pendingBundle === undefined) break;

            bundle = pendingBundle;
            pendingBundle = undefined;
            revision++;

            server.ws.send({
              type: "custom",
              event: "ganymede:update",
              data: {
                revision,
                url: bundlePath,
              },
            });

            server.config.logger.info(
              `[ganymede] Bundle ${revision} ready`,
            );

            break;
          }

          case "ERROR": {
            pendingBundle = undefined;

            server.config.logger.error(
              `[ganymede] ${event.error.message}`,
            );

            server.ws.send({
              type: "custom",
              event: "ganymede:error",
              data: {
                message: event.error.message,
              },
            });

            break;
          }
        }
      });

      server.httpServer?.once("close", () => {
        void watcher.close();
      });
    },

    // Compile the production bundle to Hermes bytecode.
    async writeBundle() {
      if (!production || !bytecode) return;

      const input = resolve(outputDir, bundleName);
      const output = resolve(outputDir, "app.hbc");

      await exec(hermesc, [
        "-O",
        "-emit-binary",
        `-out=${output}`,
        input,
      ]);

      console.log(
        "[ganymede] Hermes bytecode compiled",
      );
    },
  };
}

export { ganymede }
