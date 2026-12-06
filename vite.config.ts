import { defineConfig } from 'vite';
export default defineConfig({
  esbuild: { jsx: 'automatic' },
  define: { 'process.env.NODE_ENV': JSON.stringify('production') },
  build: { target: 'es2017', minify: false, modulePreload: false,
    lib: { entry: 'src/main.tsx', name: 'DesktopApp', formats: ['iife'], fileName: () => 'app.js' },
    outDir: 'dist', emptyOutDir: false }
});
