import { defineConfig } from "vite";
import { ganymede } from "@ganymede/vite-plugin";

export default defineConfig({
  plugins: [ganymede({})],
});
