import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtemp, readFile, writeFile, chmod, mkdir, rm } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const root = await mkdtemp(join(tmpdir(), 'hermes-launcher-'));
const servers = [];
try {
  const bin = join(root, 'bin');
  const runtime = join(root, 'runtime');
  await mkdir(bin);
  await mkdir(runtime);
  const app = join(bin, 'app');
  await writeFile(app, '#!/bin/bash\nprintf "%s\\n" "${WAYLAND_DISPLAY:-}" "${DISPLAY:-}" "${XAUTHORITY:-}" "$@"\n');
  await chmod(app, 0o755);
  await writeFile(join(bin, 'systemctl'), '#!/bin/bash\nprintf "%s\\n" "${TEST_SESSION_ENV:-}"\n');
  await chmod(join(bin, 'systemctl'), 0o755);
  const source = await readFile(new URL('../scripts/desktop-launcher.sh', import.meta.url), 'utf8');
  const launcher = join(root, 'launcher');
  await writeFile(launcher, source.replace('/usr/lib/hermes-desktop/hermes-desktop', app));
  function run(env = {}, args = []) {
    return spawnSync('/bin/bash', [launcher, ...args], {
      encoding: 'utf8',
      env: { PATH: `${bin}:/usr/bin:/bin`, XDG_RUNTIME_DIR: runtime, ...env },
    });
  }
  async function socket(name) {
    const server = createServer();
    servers.push(server);
    await new Promise((resolve, reject) => {
      server.once('error', reject);
      server.listen(join(runtime, name), resolve);
    });
  }

  let result = run();
  assert.equal(result.status, 1);
  assert.match(result.stderr, /Log in to the desktop/);
  result = run({}, ['--headless', 'bundle with spaces.hbc']);
  assert.equal(result.status, 0);
  assert.match(result.stdout, /--headless\nbundle with spaces.hbc\n$/);
  result = run({ DISPLAY: 'localhost:10.0', XAUTHORITY: '/tmp/ssh auth' });
  assert.equal(result.stdout, '\nlocalhost:10.0\n/tmp/ssh auth\n');
  result = run({ WAYLAND_DISPLAY: 'custom-display' });
  assert.equal(result.stdout, 'custom-display\n\n\n');
  result = run({ TEST_SESSION_ENV: 'DISPLAY=:2\nXAUTHORITY=/tmp/desktop auth' });
  assert.equal(result.stdout, '\n:2\n/tmp/desktop auth\n');
  await socket('wayland-7');
  result = run({}, ['--dev', 'bundle with spaces.hbc']);
  assert.equal(result.stdout, 'wayland-7\n\n\n--dev\nbundle with spaces.hbc\n');
  await socket('wayland-9');
  assert.equal(run().status, 1, 'multiple desktops require a selection');
  result = run({ TEST_SESSION_ENV: 'WAYLAND_DISPLAY=wayland-9\nDISPLAY=:2' });
  assert.equal(result.stdout, 'wayland-9\n\n\n');
  result = run({ TEST_SESSION_ENV: `WAYLAND_DISPLAY=${runtime}/wayland-7` });
  assert.equal(result.stdout, `${runtime}/wayland-7\n\n\n`);
  assert.equal(run({ TEST_SESSION_ENV: 'WAYLAND_DISPLAY=wayland-missing' }).status, 1);
  console.log('Desktop launcher checks passed.');
} finally {
  await Promise.all(servers.map(server => new Promise(resolve => server.close(resolve))));
  await rm(root, { recursive: true, force: true });
}
