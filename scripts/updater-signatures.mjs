#!/usr/bin/env node
// Replaces the updater signatures in latest.json for files that were changed
// after the build (Windows installers signed by SignPath): every platform
// entry whose download has a `<file>.sig` in <dir> gets that signature.
//   node scripts/updater-signatures.mjs <latest.json> <dir>
import fs from 'node:fs';
import path from 'node:path';

const [latestPath, dir] = process.argv.slice(2);
if (!latestPath || !dir) {
  console.error('usage: node scripts/updater-signatures.mjs <latest.json> <dir>');
  process.exit(1);
}

const latest = JSON.parse(fs.readFileSync(latestPath, 'utf8'));
let updated = 0;
for (const [platform, entry] of Object.entries(latest.platforms ?? {})) {
  const file = decodeURIComponent(path.posix.basename(new URL(entry.url).pathname));
  const sig = path.join(dir, `${file}.sig`);
  if (!fs.existsSync(sig)) continue;
  entry.signature = fs.readFileSync(sig, 'utf8').trim();
  console.log(`${platform}: ${file}`);
  updated++;
}
if (!updated) {
  console.error('no platform entry matched the signed files');
  process.exit(1);
}
fs.writeFileSync(latestPath, JSON.stringify(latest, null, 2) + '\n');
