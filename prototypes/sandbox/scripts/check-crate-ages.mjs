#!/usr/bin/env node
// Fails if Cargo.lock has a crate version published less than 15 days ago.
// Cargo on Rust 1.99 can't do this by itself (docs/TECH-STACK.md, section 8).
// Usage: node check-crate-ages.mjs [Cargo.lock]
import { readFileSync } from 'node:fs';

const DAYS = 15;
const limit = Date.now() - DAYS * 24 * 60 * 60 * 1000;
const lock = readFileSync(process.argv[2] ?? 'Cargo.lock', 'utf8');
const crates = lock
  .split('[[package]]')
  .slice(1)
  .filter((entry) => entry.includes('source = "registry+'))
  .map((entry) => ({ name: /name = "(.+)"/.exec(entry)[1], version: /version = "(.+)"/.exec(entry)[1] }));

// Where the registry index keeps each crate: https://doc.rust-lang.org/cargo/reference/registry-index.html
function indexPath(name) {
  if (name.length <= 2) return `${name.length}/${name}`;
  if (name.length === 3) return `3/${name[0]}/${name}`;
  return `${name.slice(0, 2)}/${name.slice(2, 4)}/${name}`;
}

async function check({ name, version }) {
  const response = await fetch(`https://index.crates.io/${indexPath(name.toLowerCase())}`);
  if (!response.ok) return `${name}: the registry answered ${response.status}`;
  const releases = (await response.text()).trim().split('\n').map((line) => JSON.parse(line));
  const used = releases.find((release) => release.vers === version);
  if (!used?.pubtime) return `${name} ${version}: publish date unknown`;
  if (used.yanked) return `${name} ${version}: withdrawn by its authors`;
  if (Date.parse(used.pubtime) <= limit) return null;
  const older = releases.filter((r) => !r.yanked && !r.vers.includes('-') && Date.parse(r.pubtime) <= limit);
  return `${name} ${version}: published ${used.pubtime.slice(0, 10)}. Newest allowed: ${older.at(-1)?.vers ?? 'none'}`;
}

const problems = [];
const queue = [...crates];
await Promise.all(
  Array.from({ length: 8 }, async () => {
    for (let crate; (crate = queue.shift()); ) {
      const problem = await check(crate);
      if (problem) problems.push(problem);
    }
  }),
);
console.log(problems.sort().join('\n') || `all ${crates.length} crates are at least ${DAYS} days old`);
process.exitCode = problems.length ? 1 : 0;
