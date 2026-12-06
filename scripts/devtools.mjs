import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
const require = createRequire(import.meta.url);
// Bun can skip dependency install scripts. Install Electron explicitly only
// when the standalone debugger is requested, then use our pinned Electron.
try { require('electron'); }
catch {
  console.log('Installing the standalone React DevTools runtime…');
  const installer = spawn(process.execPath, [require.resolve('electron/install.js')], { stdio: 'inherit' });
  const code = await new Promise(resolve => installer.on('exit', resolve));
  if (code !== 0) process.exit(code || 1);
}
const child = spawn(require('electron'), [require.resolve('react-devtools/app.js')], { stdio: 'inherit' });
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => child.kill(signal));
child.on('error', error => { console.error(error); process.exitCode = 1; });
child.on('exit', code => { process.exitCode = code || 0; });
