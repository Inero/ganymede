import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { mkdir, writeFile } from 'node:fs/promises';
import { setTimeout as delay } from 'node:timers/promises';
import { TraceMap, originalPositionFor } from '@jridgewell/trace-mapping';
import { readFile } from 'node:fs/promises';
import { buildApp, buildRuntime } from '../scripts/dev-build.mjs';

await mkdir('build/dev-test', { recursive: true });
const runtime = await buildRuntime();
const app = await buildApp();
const engine = JSON.parse(await readFile(new URL('../hermes-version.json', import.meta.url), 'utf8'));
const map = new TraceMap(JSON.parse(Buffer.from(app.match(/sourceMappingURL=data:application\/json;base64,([^\n]+)/)[1], 'base64')));
const lines = app.split('\n');
const line = lines.findIndex(line => line.includes('const [count, setCount] = useState(0)'));
const original = originalPositionFor(map, { line: line + 1, column: lines[line].indexOf('useState(0)') });
const source = await readFile('src/main.tsx', 'utf8');
assert.ok(original.source.endsWith('src/main.tsx'));
assert.equal(original.line, source.split('\n').findIndex(line => line.includes('useState(0)')) + 1);
console.log('PASS source maps resolve generated hook calls to original TSX');
await writeFile('build/dev-test/entry.js', runtime + `\n__applyUpdate(${JSON.stringify(app)});`);
const child = spawn('bash', ['scripts/run.sh', 'build/dev-test/entry.js', '--dev', '--headless'], { stdio: ['pipe', 'pipe', 'pipe'] });
const events = [];
let stderr = '', exited = false;
child.stderr.on('data', data => { stderr = (stderr + data).slice(-10000); });
child.on('exit', () => { exited = true; });
createInterface({ input: child.stdout }).on('line', line => {
  const event = JSON.parse(line);
  if (event.type === 'cdp') events.push({ type: 'cdp', ...JSON.parse(event.message) });
  else events.push(event);
});
const send = message => child.stdin.write(JSON.stringify(message) + '\n');
async function waitFor(predicate, start = 0) {
  const deadline = Date.now() + 15000;
  while (Date.now() < deadline) {
    const event = events.slice(start).find(predicate);
    if (event) return event;
    if (exited) throw new Error('Native host exited:\n' + stderr);
    await delay(10);
  }
  throw new Error('Timed out waiting for native event:\n' + stderr);
}
let id = 0;
async function cdp(method, params = {}) {
  const request = ++id;
  send({ type: 'cdp', message: JSON.stringify({ id: request, method, params }) });
  const reply = await waitFor(event => event.type === 'cdp' && event.id === request);
  assert.ok(!reply.error, JSON.stringify(reply.error));
  return reply.result;
}
async function evaluate(expression) {
  const response = await cdp('Runtime.evaluate', { expression, returnByValue: true });
  assert.ok(!response.exceptionDetails, JSON.stringify(response.exceptionDetails));
  return response.result.value;
}
const flatten = n => [n, ...n.children.flatMap(flatten)];
async function tree() { return flatten(JSON.parse(await evaluate('__tree'))); }
async function count(expected) { assert.ok((await tree()).some(n => n.text === `Count: ${expected}`)); }
try {
  await waitFor(event => event.type === 'ready');
  assert.equal(events.find(event => event.type === 'error'), undefined, stderr);
  await cdp('Runtime.enable');
  await cdp('Debugger.enable');
  const properties = JSON.parse(await evaluate('JSON.stringify(HermesInternal.getRuntimeProperties())'));
  assert.equal(properties['Static Hermes'], true, 'The embedded runtime must be Hermes V1/static_h');
  assert.equal(properties['Bytecode Version'], engine.bytecodeVersion);
  assert.equal(properties['OSS Release Version'], engine.release);
  console.log(`PASS embedded Hermes V1 ${engine.release}, bytecode ${engine.bytecodeVersion}`);
  await count(0);
  const button = (await tree()).find(n => n.kind === 'button' || n.type === 'button');
  send({ type: 'click', id: button.id });
  await waitFor(event => event.type === 'tree' && flatten(event.tree).some(n => n.text === 'Count: 1'));
  await count(1);
  const updated = app.replace('Count: ', 'Updated count: ');
  await evaluate(`__applyUpdate(${JSON.stringify(updated)})`);
  assert.ok((await tree()).some(n => n.text === 'Updated count: 1'), 'Fast Refresh must preserve useState');
  console.log('PASS Fast Refresh preserves state and updates rendered content');
  await evaluate('globalThis.__asyncValue = 0; setTimeout(() => { __asyncValue = 42; }, 25)');
  await delay(100);
  assert.equal(await evaluate('__asyncValue'), 42);
  console.log('PASS timers run while native UI is idle');
  const start = events.length;
  send({ type: 'eval', source: 'function debugProbe() { let local = 123; debugger; globalThis.__probe = local; } debugProbe();', url: 'debug-probe.js' });
  const paused = await waitFor(event => event.method === 'Debugger.paused', start);
  assert.ok(paused.params.callFrames.length > 0);
  const local = await cdp('Debugger.evaluateOnCallFrame', { callFrameId: paused.params.callFrames[0].callFrameId, expression: 'local', returnByValue: true });
  assert.equal(local.result.value, 123);
  await cdp('Debugger.resume');
  assert.equal(await evaluate('__probe'), 123);
  console.log('PASS Hermes breakpoint, paused scope evaluation and resume');
  const messages = events.length;
  await evaluate('console.log("debug-console", { answer: 42 })');
  const log = await waitFor(event => event.method === 'Runtime.consoleAPICalled', messages);
  assert.equal(log.params.args[0].value, 'debug-console');
  assert.ok(log.params.args[1].objectId, 'Console objects must be inspectable');
  console.log('PASS inspector console and object inspection');
  assert.equal(await evaluate('__REACT_DEVTOOLS_GLOBAL_HOOK__.renderers.size'), 1);
  const protocolStart = events.length;
  await evaluate('__connectDevtools()');
  await evaluate('__receiveDevtools({event:"getBridgeProtocol"})');
  await waitFor(event => event.type === 'react-devtools' && JSON.parse(event.message).event === 'bridgeProtocol', protocolStart);
  const appId = await evaluate('Array.from({length: 100}, (_, id) => id).find(id => { const r = __REACT_DEVTOOLS_GLOBAL_HOOK__.rendererInterfaces.get(1); return r.hasElementWithId(id) && r.getDisplayNameForElementID(id) === "App"; })');
  assert.ok(appId, 'React DevTools must discover App');
  const inspectionStart = events.length;
  await evaluate(`__receiveDevtools({event:"inspectElement",payload:{rendererID:1,id:${appId},requestID:1,path:null,forceFullData:true}})`);
  const inspected = JSON.parse((await waitFor(event => event.type === 'react-devtools' && JSON.parse(event.message).event === 'inspectedElement', inspectionStart)).message).payload;
  assert.equal(inspected.type, 'full-data');
  assert.ok(inspected.value.props, 'Props must be inspectable');
  assert.ok(inspected.value.hooks, 'Hook data must be inspectable');
  console.log('PASS React DevTools discovers App and inspects its props and hooks');
  const failures = events.length;
  send({ type: 'eval', source: 'throw new Error("recoverable update")', url: 'bad-update.js' });
  await waitFor(event => event.type === 'error' && event.message.includes('recoverable update'), failures);
  assert.equal(await evaluate('6 * 7'), 42);
  console.log('PASS runtime errors leave the inspector usable');
} finally {
  const stopped = new Promise(resolve => child.once('exit', resolve));
  send({ type: 'shutdown' });
  const timeout = setTimeout(() => child.kill('SIGKILL'), 2000);
  await stopped;
  clearTimeout(timeout);
}
