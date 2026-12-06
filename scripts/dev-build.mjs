import { build } from 'esbuild';
import { transformAsync } from '@babel/core';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { resolve, relative } from 'node:path';
const require = createRequire(import.meta.url);
const common = {
  bundle: true, write: false, format: 'iife', platform: 'neutral', target: 'es2017',
  mainFields: ['module', 'main'],
  jsx: 'automatic', sourcemap: 'inline', sourcesContent: true,
  define: { 'process.env.NODE_ENV': '"development"', global: 'globalThis', __DEV__: 'true' },
  logLevel: 'silent',
};
export async function buildRuntime(port = 8081) {
  const result = await build({ ...common, entryPoints: ['src/dev-entry.ts'] });
  return result.outputFiles[0].text + `\n//# sourceURL=http://127.0.0.1:${port}/runtime.js\n`;
}
export async function buildApp(version = 0, port = 8081) {
  const result = await build({ ...common, entryPoints: ['src/main.tsx'], plugins: [{
    name: 'native-fast-refresh',
    setup(builder) {
      builder.onResolve({ filter: /^(react(?:\/jsx-runtime)?|.*\/renderer(?:\.tsx)?|.*\/platform(?:\.ts)?)$/ }, args => {
        const name = args.path === 'react' ? 'react' : args.path === 'react/jsx-runtime' ? 'jsx' : /renderer/.test(args.path) ? 'renderer' : 'platform';
        return { path: name, namespace: 'native-runtime' };
      });
      builder.onLoad({ filter: /.*/, namespace: 'native-runtime' }, args => {
        if (args.path === 'platform') return { contents: '' };
        const names = args.path === 'renderer' ? ['View', 'Text', 'Button', 'render'] : Object.keys(require(args.path === 'jsx' ? 'react/jsx-runtime' : 'react')).filter(name => name !== 'default' && /^[a-zA-Z_$][\w$]*$/.test(name));
        return { contents: `const module = globalThis.__devModules.${args.path}; export default module;\n` + names.map(name => `export const ${name} = module.${name};`).join('\n') };
      });
      builder.onLoad({ filter: /\.[jt]sx?$/ }, async args => {
        if (!args.path.startsWith(resolve('src') + '/')) return;
        const original = await readFile(args.path, 'utf8');
        const id = relative(process.cwd(), args.path);
        const prefix = `function $RefreshReg$(type, name) { globalThis.__refresh.register(type, ${JSON.stringify(id + ' ')} + name); }\nfunction $RefreshSig$() { return globalThis.__refresh.createSignatureFunctionForTransform(); }\n`;
        const transformed = await transformAsync(original, {
          filename: args.path, babelrc: false, configFile: false, sourceMaps: 'inline',
          plugins: [
            [require.resolve('@babel/plugin-transform-typescript'), { isTSX: /x$/.test(args.path), allExtensions: true }],
            [require.resolve('react-refresh/babel'), { skipEnvCheck: true }],
            ({ template }) => ({ visitor: { Program: { exit(path) { path.unshiftContainer('body', template.statements.ast(prefix)); } } } }),
          ],
        });
        return { contents: transformed.code, loader: 'jsx', resolveDir: resolve(args.path, '..') };
      });
    },
  }] });
  return result.outputFiles[0].text + `\n//# sourceURL=http://127.0.0.1:${port}/app.js?v=${version}\n`;
}
