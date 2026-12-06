import { spawn } from 'node:child_process';
import { chmod, copyFile, mkdir, rm } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
process.chdir(fileURLToPath(new URL('../', import.meta.url)));
async function run(command, args) {
  const child = spawn(command, args, { stdio: 'inherit' });
  const code = await new Promise((resolve, reject) => {
    child.once('error', reject);
    child.once('exit', (code, signal) => signal ? reject(new Error(`${command} stopped by ${signal}`)) : resolve(code));
  });
  if (code !== 0) throw new Error(`${command} exited with ${code}`);
}
await run('bash', ['scripts/native.sh', '--runtime-only']);
await run(process.execPath, ['node_modules/vite/bin/vite.js', 'build', '--outDir', 'build/app']);
await run(process.execPath, ['scripts/compile.mjs']);
await run('cargo', ['build', '--release', '--features', 'embedded-app', '--manifest-path', 'host/Cargo.toml']);
await mkdir('dist', { recursive: true });
await copyFile('host/target/release/hermes-desktop', 'dist/hermes-desktop');
await chmod('dist/hermes-desktop', 0o755);
// Remove the previous build's loose bundles; intermediates now live in build/.
for (const file of ['dist/app.js', 'dist/app.hbc']) await rm(file, { force: true });
console.log('\nBuilt dist/hermes-desktop — run it directly, with no companion files.');
