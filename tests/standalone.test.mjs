import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { createInterface } from 'node:readline';
import { chmod, copyFile, mkdtemp, readdir, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { resolve, join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
const executable = resolve('dist/hermes-desktop');
if (process.platform === 'darwin') {
  const libraries = execFileSync('otool', ['-L', executable], { encoding: 'utf8' }).trim().split('\n').slice(1);
  for (const line of libraries) {
    const path = line.trim().split(' (')[0];
    assert.ok(path.startsWith('/System/Library/') || path.startsWith('/usr/lib/'), `Non-system dylib dependency: ${path}`);
  }
  console.log('PASS executable links only macOS system libraries');
}
const directory = await mkdtemp(join(tmpdir(), 'hermes-standalone-'));
let child;
try {
  const copy = join(directory, 'hermes-desktop');
  await copyFile(executable, copy);
  await chmod(copy, 0o755);
  assert.deepEqual(await readdir(directory), ['hermes-desktop']);
  const env = { ...process.env, PATH: '/usr/bin:/bin' };
  for (const key of Object.keys(env)) if (key.startsWith('DYLD_') || key.startsWith('LD_')) delete env[key];
  // No bundle argument, shell wrapper, Node, Bun, project working directory,
  // or library-path overrides. --dev only exposes the native test protocol.
  child = spawn(copy, ['--headless', '--dev'], { cwd: directory, env, stdio: ['pipe', 'pipe', 'pipe'] });
  const events = [];
  let errors = '', exited = false;
  child.stderr.on('data', data => { errors = (errors + data).slice(-6000); });
  child.on('exit', () => { exited = true; });
  createInterface({ input: child.stdout }).on('line', line => { try { events.push(JSON.parse(line)); } catch {} });
  async function waitFor(predicate) {
    const deadline = Date.now() + 15000;
    while (Date.now() < deadline) {
      const event = events.find(predicate);
      if (event) return event;
      if (exited) throw new Error('Standalone executable exited: ' + errors);
      await delay(10);
    }
    throw new Error('Standalone executable timed out: ' + errors);
  }
  const flatten = n => [n, ...n.children.flatMap(flatten)];
  await waitFor(event => event.type === 'ready');
  const first = await waitFor(event => event.type === 'tree' && flatten(event.tree).some(n => n.text === 'Count: 0'));
  const increment = flatten(first.tree).find(n => n.type === 'button' && n.text === 'Increment');
  assert.ok(increment, 'Embedded app must include its native button');
  child.stdin.write(JSON.stringify({ type: 'click', id: increment.id }) + '\n');
  await waitFor(event => event.type === 'tree' && flatten(event.tree).some(n => n.text === 'Count: 1'));
  assert.equal(events.find(event => event.type === 'error'), undefined);
  console.log('PASS copied executable loads embedded bytecode and handles counter clicks from an otherwise empty directory');
} finally {
  if (child && child.exitCode === null) {
    const stopped = new Promise(resolve => child.once('exit', resolve));
    child.stdin.end(JSON.stringify({ type: 'shutdown' }) + '\n');
    const timer = setTimeout(() => child.kill('SIGKILL'), 2000);
    await stopped;
    clearTimeout(timer);
  }
  await rm(directory, { recursive: true, force: true });
}
