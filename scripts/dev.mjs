import { buildApp, buildRuntime } from './dev-build.mjs';
import { NetworkInspector } from './network-inspector.mjs';
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { createInterface, emitKeypressEvents } from 'node:readline';
import { existsSync, watch, readFileSync } from 'node:fs';
import { mkdir, writeFile } from 'node:fs/promises';
import { WebSocket, WebSocketServer } from 'ws';

const engine = JSON.parse(readFileSync(new URL('../hermes-version.json', import.meta.url), 'utf8'));
const port = Number(process.env.DEV_PORT || 8081);
if (!existsSync('host/target/debug/hermes-desktop')) throw new Error('Run bun run native first');
if (!existsSync('build/native-v1/engine.json') || JSON.parse(readFileSync('build/native-v1/engine.json', 'utf8')).revision !== engine.revision) {
  throw new Error('Build the pinned Hermes V1 runtime first: bun run native');
}
await mkdir('build/dev', { recursive: true });
let version = 0, child, app, runtime, shuttingDown = false, restarting = false;
let devtoolsSocket, retryTimer;
let fastRefresh = true;
const debuggers = new Set();
const network = new NetworkInspector();
const target = () => ({ id: 'hermes-gpui', type: 'page', title: 'Hermes × React × GPUI', description: 'Native Hermes JavaScript runtime', webSocketDebuggerUrl: `ws://127.0.0.1:${port}/inspector`, devtoolsFrontendUrl: `devtools://devtools/bundled/inspector.html?experiments=true&ws=127.0.0.1:${port}/inspector` });
const server = createServer((request, response) => {
  response.setHeader('Access-Control-Allow-Origin', '*');
  const path = new URL(request.url, `http://127.0.0.1:${port}`).pathname;
  if (['/json', '/json/list'].includes(path)) {
    response.setHeader('Content-Type', 'application/json'); response.end(JSON.stringify(child ? [target()] : []));
  } else if (path === '/json/version') {
    response.setHeader('Content-Type', 'application/json'); response.end(JSON.stringify({ Browser: `Hermes/${engine.release}`, 'Protocol-Version': '1.3' }));
  } else if (path === '/app.js' || path === '/runtime.js') {
    response.setHeader('Content-Type', 'application/javascript'); response.end(path === '/app.js' ? app : runtime);
  } else { response.statusCode = 404; response.end('Use chrome://inspect → Configure → 127.0.0.1:' + port); }
});
const wss = new WebSocketServer({ server, path: '/inspector' });
wss.on('error', error => console.error('[inspector]', error.message));
const send = message => { if (child?.stdin.writable) child.stdin.write(JSON.stringify(message) + '\n'); };
wss.on('connection', socket => {
  // Hermes supports one inspector client for this target.
  for (const previous of debuggers) previous.close(1000, 'Another debugger attached');
  debuggers.add(socket);
  socket.on('message', data => {
    const message = data.toString();
    let command; try { command = JSON.parse(message); } catch { return; }
    if (network.handle(socket, command)) return;
    if (command.method === 'Page.reload') { reload().catch(console.error); socket.send(JSON.stringify({ id: command.id, result: {} })); }
    else send({ type: 'cdp', message });
  });
  socket.on('close', () => {
    debuggers.delete(socket);
    if (!debuggers.size) {
      send({ type: 'cdp', message: JSON.stringify({ id: -1, method: 'Debugger.resume' }) });
      send({ type: 'cdp', message: JSON.stringify({ id: -2, method: 'Debugger.disable' }) });
      send({ type: 'cdp', message: JSON.stringify({ id: -3, method: 'Runtime.disable' }) });
    }
  });
});
function connectReactDevtools() {
  if (shuttingDown) return;
  devtoolsSocket = new WebSocket('ws://127.0.0.1:8097');
  devtoolsSocket.on('error', () => {});
  devtoolsSocket.on('open', () => send({ type: 'eval', source: 'globalThis.__connectDevtools()', url: 'react-devtools-connect' }));
  devtoolsSocket.on('message', data => {
    try {
      const message = JSON.parse(data.toString());
      send({ type: 'eval', source: `globalThis.__receiveDevtools(${JSON.stringify(message)})`, url: 'react-devtools' });
    } catch (error) { console.error('[React DevTools]', error.message); }
  });
  devtoolsSocket.on('close', () => { retryTimer = setTimeout(connectReactDevtools, 1000); });
}
async function launch() {
  network.reset();
  await writeFile('build/dev/entry.js', runtime + `\nglobalThis.__applyUpdate(${JSON.stringify(app)});\n`);
  const args = ['scripts/run.sh', 'build/dev/entry.js', '--dev'];
  if (process.argv.includes('--headless')) args.push('--headless');
  child = spawn('bash', args, { stdio: ['pipe', 'pipe', 'inherit'] });
  const current = child;
  child.stdin.on('error', error => { if (error.code !== 'EPIPE') console.error(error); });
  createInterface({ input: child.stdout }).on('line', line => {
    if (child !== current) return;
    let event; try { event = JSON.parse(line); } catch { console.log(line); return; }
    if (event.type === 'cdp') for (const socket of debuggers) if (socket.readyState === WebSocket.OPEN) socket.send(event.message);
    if (event.type === 'network') network.observe(event, debuggers);
    if (event.type === 'react-devtools' && devtoolsSocket?.readyState === WebSocket.OPEN) devtoolsSocket.send(event.message);
    if (event.type === 'error') console.error('[Hermes]', event.message);
    if (event.type === 'ready') console.log('[native] Ready');
  });
  child.on('exit', (code, signal) => {
    if (child === current) child = undefined;
    if (!shuttingDown && !restarting) console.log(`[native] Exited (${signal || code}). Press r to relaunch.`);
  });
  if (devtoolsSocket?.readyState === WebSocket.OPEN) devtoolsSocket.close();
}
async function reload() {
  const nextRuntime = await buildRuntime(port);
  const nextApp = await buildApp(++version, port);
  restarting = true;
  try {
    if (child) {
      const previous = child;
      const exited = new Promise(resolve => previous.once('exit', resolve));
      previous.kill();
      await exited;
    }
    for (const socket of debuggers) socket.close(1012, 'Runtime reloaded; reconnect the inspector');
    runtime = nextRuntime;
    app = nextApp;
    await launch();
    console.log('[reload] New JavaScript runtime; state reset');
  } finally { restarting = false; }
}
await new Promise((resolve, reject) => { server.once('error', reject); server.listen(port, '127.0.0.1', resolve); });
try {
  runtime = await buildRuntime(port);
  app = await buildApp(++version, port);
  await launch();
} catch (error) { console.error(error); server.close(); process.exit(1); }
connectReactDevtools();
console.log(`\nNative development server: http://127.0.0.1:${port}\nChrome: chrome://inspect → Configure → 127.0.0.1:${port}\nReact Components/Profiler: bun run devtools\n\nr reload · j open JS debugger · d open React DevTools · f toggle Fast Refresh · q quit\n`);
let dirty = false, building = false, timer;
const coreFiles = new Set(['renderer.tsx', 'platform.ts', 'fetch.ts', 'devtools.ts', 'dev-entry.ts']);
let resetRuntime = false;
async function rebuild() {
  if (building) { dirty = true; return; }
  building = true;
  do {
    dirty = false;
    const reset = resetRuntime || !fastRefresh || !child;
    resetRuntime = false;
    try {
      if (reset) await reload();
      else {
        app = await buildApp(++version, port);
        send({ type: 'eval', source: `globalThis.__applyUpdate(${JSON.stringify(app)})`, url: 'fast-refresh' });
        console.log('[Fast Refresh] Updated');
      }
    } catch (error) { console.error('[build] Fix the error and save again:\n' + (error.errors?.map(e => `${e.location?.file}:${e.location?.line} ${e.text}`).join('\n') || error.message)); }
  } while (dirty);
  building = false;
}
const watcher = watch('src', { recursive: true }, (_, filename) => {
  if (!filename || !/\.[jt]sx?$/.test(filename)) return;
  if (coreFiles.has(filename)) resetRuntime = true;
  clearTimeout(timer); timer = setTimeout(rebuild, 80);
});
function open(command, args) { const p = spawn(command, args, { stdio: 'ignore' }); p.on('error', e => console.error(e.message)); }
async function shutdown() {
  if (shuttingDown) return;
  shuttingDown = true;
  clearTimeout(timer); clearTimeout(retryTimer); watcher.close();
  devtoolsSocket?.removeAllListeners('close'); devtoolsSocket?.terminate();
  for (const socket of debuggers) socket.terminate();
  child?.kill();
  wss.close(); server.close();
  if (process.stdin.isTTY) process.stdin.setRawMode(false);
  process.exit(0);
}
if (process.stdin.isTTY) {
  emitKeypressEvents(process.stdin); process.stdin.setRawMode(true); process.stdin.resume();
  process.stdin.on('keypress', (_, key) => {
    if (key.ctrl && key.name === 'c' || key.name === 'q') shutdown();
    else if (key.name === 'r') { resetRuntime = true; rebuild(); }
    else if (key.name === 'f') { fastRefresh = !fastRefresh; console.log(`Fast Refresh ${fastRefresh ? 'enabled' : 'disabled'}`); }
    else if (key.name === 'j') process.platform === 'darwin' ? open('open', ['-a', 'Google Chrome', target().devtoolsFrontendUrl]) : console.log(target().devtoolsFrontendUrl);
    else if (key.name === 'd') open(process.execPath, ['scripts/devtools.mjs']);
  });
}
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, shutdown);
