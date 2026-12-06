import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { cp, mkdir, readFile, symlink, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { WebSocket } from 'ws';
import { createServer } from 'node:http';
const todo = { id: 1, title: 'Inspect this native request', completed: false };
const api = createServer((request, response) => {
  if (request.url === '/drop') { request.socket.destroy(); return; }
  response.setHeader('content-type', 'application/json');
  if (request.url === '/missing') { response.statusCode = 404; response.end('{"error":"missing"}'); }
  else response.end(JSON.stringify(todo));
});
await new Promise(resolve => api.listen(0, '127.0.0.1', resolve));
const apiURL = `http://127.0.0.1:${api.address().port}`;
const root = resolve('.');
const fixture = resolve('build/dev-server-test');
await mkdir(fixture, { recursive: true });
for (const name of ['src', 'scripts']) await cp(resolve(name), resolve(fixture, name), { recursive: true, force: true });
const appPath = resolve(fixture, 'src/main.tsx');
await writeFile(appPath, (await readFile(appPath, 'utf8')).replace('https://jsonplaceholder.typicode.com/todos/1', `${apiURL}/todo`));
await cp(resolve('hermes-version.json'), resolve(fixture, 'hermes-version.json'));
for (const name of ['node_modules', 'host']) {
  try { await symlink(resolve(name), resolve(fixture, name), 'dir'); } catch (e) { if (e.code !== 'EEXIST') throw e; }
}
await mkdir(resolve(fixture, 'build'), { recursive: true });
try { await symlink(resolve('build/native-v1'), resolve(fixture, 'build/native-v1'), 'dir'); } catch (e) { if (e.code !== 'EEXIST') throw e; }
const port = 18081;
const server = spawn(process.execPath, ['scripts/dev.mjs', '--headless'], { cwd: fixture, env: { ...process.env, DEV_PORT: String(port) }, stdio: ['ignore', 'pipe', 'pipe'] });
let output = '';
for (const stream of [server.stdout, server.stderr]) stream.on('data', data => { output = (output + data).slice(-20000); });
async function until(check) {
  const deadline = Date.now() + 15000;
  while (Date.now() < deadline) { if (await check()) return; await delay(20); }
  throw new Error('Timed out:\n' + output);
}
let socket, id = 0;
const pending = new Map();
const networkEvents = [];
async function connect() {
  socket = new WebSocket(`ws://127.0.0.1:${port}/inspector`);
  socket.on('message', data => { const m = JSON.parse(data); if (m.method?.startsWith('Network.')) networkEvents.push(m); if (m.id) { pending.get(m.id)?.(m); pending.delete(m.id); } });
  await new Promise((resolve, reject) => { socket.once('open', resolve); socket.once('error', reject); });
}
async function protocol(method, params = {}) {
  const request = ++id;
  const promise = new Promise((resolve, reject) => {
    const timer = setTimeout(() => { pending.delete(request); reject(new Error('Inspector evaluation timed out')); }, 4000);
    pending.set(request, result => { clearTimeout(timer); resolve(result); });
  });
  socket.send(JSON.stringify({ id: request, method, params }));
  const reply = await promise;
  assert.ok(!reply.error, JSON.stringify(reply.error));
  return reply.result;
}
async function evaluate(expression) {
  const result = await protocol('Runtime.evaluate', { expression, returnByValue: true });
  assert.ok(!result.exceptionDetails, JSON.stringify(result.exceptionDetails));
  return result.result.value;
}
try {
  await until(() => output.includes('[native] Ready'));
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  assert.equal(targets[0].webSocketDebuggerUrl, `ws://127.0.0.1:${port}/inspector`);
  await connect();
  await protocol('Network.enable');
  await until(() => networkEvents.some(event => event.method === 'Network.loadingFinished'));
  const request = networkEvents.find(event => event.method === 'Network.requestWillBeSent');
  assert.equal(request.params.request.url, `${apiURL}/todo`);
  const body = await protocol('Network.getResponseBody', { requestId: request.params.requestId });
  assert.deepEqual(JSON.parse(body.body), todo);
  await until(async () => (await evaluate('__tree')).includes(todo.title));
  const previous = networkEvents.length;
  await evaluate('function findFetch(n) { return n.text === "Fetch again" ? n : n.children.map(findFetch).find(Boolean); } __click(findFetch(JSON.parse(__tree)).id)');
  await until(() => networkEvents.slice(previous).some(event => event.method === 'Network.loadingFinished'));
  console.log('PASS useEffect and Fetch again make native HTTP requests visible with response bodies in Network');
  await evaluate(`globalThis.__httpResult = null; fetch(${JSON.stringify(apiURL + '/missing')}).then(async r => { __httpResult = {status:r.status, ok:r.ok, body:await r.json()}; })`);
  await until(async () => await evaluate('__httpResult !== null'));
  assert.deepEqual(JSON.parse(await evaluate('JSON.stringify(__httpResult)')), { status: 404, ok: false, body: { error: 'missing' } });
  const failed = networkEvents.length;
  await evaluate(`globalThis.__fetchRejected = false; fetch(${JSON.stringify(apiURL + '/drop')}).catch(() => { __fetchRejected = true; })`);
  await until(async () => await evaluate('__fetchRejected'));
  await until(() => networkEvents.slice(failed).some(event => event.method === 'Network.loadingFailed'));
  console.log('PASS HTTP errors resolve with status and transport errors reject with Network failure events');
  await evaluate('function find(n) { return n.type === "button" ? n : n.children.map(find).find(Boolean); } __click(find(JSON.parse(__tree)).id)');
  assert.ok((await evaluate('__tree')).includes('Count: 1'));
  const source = await readFile(resolve(fixture, 'src/main.tsx'), 'utf8');
  await writeFile(resolve(fixture, 'src/main.tsx'), source.replace('Count: ', 'Live count: '));
  await until(async () => (await evaluate('__tree')).includes('Live count: 1'));
  console.log('PASS file watcher hot-reloads TSX while preserving state');
  await writeFile(resolve(fixture, 'src/main.tsx'), source + '\n<<< syntax error');
  await until(() => output.includes('[build] Fix the error'));
  assert.ok((await evaluate('__tree')).includes('Live count: 1'));
  await writeFile(resolve(fixture, 'src/main.tsx'), source.replace('Count: ', 'Recovered count: '));
  await until(async () => (await evaluate('__tree')).includes('Recovered count: 1'));
  console.log('PASS syntax errors retain the running app and recover on save');
  const disconnected = new Promise(resolve => socket.once('close', resolve));
  const platformPath = resolve(fixture, 'src/platform.ts');
  await writeFile(platformPath, await readFile(platformPath, 'utf8') + '\n// full reload test\n');
  await disconnected;
  await until(() => output.includes('[reload] New JavaScript runtime'));
  await connect();
  await until(async () => (await evaluate('__tree')).includes('Recovered count: 0'));
  console.log('PASS runtime edits trigger a full reload and inspector reconnection');
} finally {
  socket?.close();
  const stopped = new Promise(resolve => server.once('exit', resolve));
  server.kill('SIGTERM');
  const timer = setTimeout(() => server.kill('SIGKILL'), 2000);
  await stopped;
  clearTimeout(timer);
  api.closeAllConnections();
  await new Promise(resolve => api.close(resolve));
}
