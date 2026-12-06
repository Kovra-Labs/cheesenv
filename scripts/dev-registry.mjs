#!/usr/bin/env node
// `npm run dev:registry`: runs `tauri dev` against the registry in
// registry/modules, before it is published. It signs a copy into a temp
// folder (needs the registry key, see registry/tool.mjs), serves it on
// http://127.0.0.1:8787 and builds the app with CHEESENV_REGISTRY_URL
// pointing there. registry/dist is never touched.
// In the app, press Refresh in the Module Hub once: the index is cached.
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const PORT = 8787;
const repo = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const out = path.join(os.tmpdir(), 'cheesenv-dev-registry');

fs.rmSync(out, { recursive: true, force: true });
const built = spawnSync(process.execPath, [path.join(repo, 'registry', 'tool.mjs'), 'build', '--out', out], { stdio: 'inherit' });
if (built.status !== 0) process.exit(built.status ?? 1);

const server = http.createServer((req, res) => {
  const file = path.join(out, decodeURIComponent(new URL(req.url, 'http://localhost').pathname));
  const ok = file.startsWith(out + path.sep) && fs.statSync(file, { throwIfNoEntry: false })?.isFile();
  if (!ok) return res.writeHead(404).end();
  res.writeHead(200, { 'content-type': file.endsWith('.json') ? 'application/json' : 'text/plain' });
  fs.createReadStream(file).pipe(res);
});
server.on('error', (e) => {
  console.error(`cannot serve the registry on port ${PORT}: ${e.message}`);
  process.exit(1);
});
server.listen(PORT, '127.0.0.1', () => {
  const url = `http://127.0.0.1:${PORT}`;
  console.log(`dev registry: ${url} (from ${out})`);
  // The CLI's own script, run by this Node: no shell, so arguments stay intact.
  const cli = path.join(repo, 'node_modules', '@tauri-apps', 'cli', 'tauri.js');
  const dev = spawn(process.execPath, [cli, 'dev', ...process.argv.slice(2)], {
    cwd: repo,
    stdio: 'inherit',
    env: { ...process.env, CHEESENV_REGISTRY_URL: url },
  });
  dev.on('exit', (code) => {
    server.close();
    process.exit(code ?? 0);
  });
});
