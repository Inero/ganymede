import { spawnSync } from 'node:child_process';
// Always use the compiler built with the embedded V1 runtime. Never discover a
// legacy compiler from another build directory.
const compiler = process.env.HERMESC || 'build/native-v1/bin/hermesc';
const input = process.argv[2] || 'build/app/app.js';
const output = process.argv[3] || 'build/app/app.hbc';
const result = spawnSync(compiler, ['-O','-include-globals=native/host-globals.js','-emit-binary',`-out=${output}`,input], {stdio:'inherit'});
if (result.error) throw result.error;
process.exit(result.status ?? 1);
