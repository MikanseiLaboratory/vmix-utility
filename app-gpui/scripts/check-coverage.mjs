#!/usr/bin/env bun
/**
 * Verify that the v3 (GPUI) coverage matrix accounts for every v2 feature
 * that can be extracted mechanically from the Tauri app:
 *
 * - all #[tauri::command] functions in app/src-tauri/src/commands.rs
 * - navigation pages in app/src/components/Layout.tsx
 * - Tauri plugins in app/src-tauri/Cargo.toml
 * - HTTP routes in app/src-tauri/src/web_server.rs
 *
 * Run from the repository root:
 *   bun app-gpui/scripts/check-coverage.mjs
 */

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const read = (relative) => readFileSync(join(repo, relative), 'utf8');

const commandsSource = read('app/src-tauri/src/commands.rs');
const coverageSource = read('app-gpui/COVERAGE.md');
const layoutSource = read('app/src/components/Layout.tsx');
const cargoSource = read('app/src-tauri/Cargo.toml');
const serverSource = read('app/src-tauri/src/web_server.rs');

// --- v2 commands ------------------------------------------------------------
const commandLines = commandsSource.split(/\r?\n/);
const v2Commands = [];
for (let i = 0; i < commandLines.length; i += 1) {
  if (!commandLines[i].includes('#[tauri::command]')) {
    continue;
  }
  for (let j = i + 1; j < Math.min(i + 6, commandLines.length); j += 1) {
    const match = commandLines[j].match(/pub\s+(?:async\s+)?fn\s+(\w+)/);
    if (match) {
      v2Commands.push(match[1]);
      break;
    }
  }
}

// --- commands listed in COVERAGE.md ----------------------------------------
const commandSection = coverageSource.split('## 2. Tauri commands')[1]?.split('## 3.')[0] ?? '';
const coveredCommands = [...commandSection.matchAll(/^\|\s*`([^`]+)`\s*\|/gm)].map((m) => m[1]);

const missingCommands = v2Commands.filter((name) => !coveredCommands.includes(name));
const extraCommands = coveredCommands.filter((name) => !v2Commands.includes(name));

// --- navigation pages ------------------------------------------------------
const navPages = [...layoutSource.matchAll(/Page:\s*(\w+)/g)]
  .map((m) => m[1])
  .filter((name) => name !== 'LazyExoticComponent');

// --- Tauri plugins ---------------------------------------------------------
const plugins = [...cargoSource.matchAll(/tauri-plugin-([a-z0-9-]+)/g)]
  .map((m) => m[1])
  .filter((name, index, all) => all.indexOf(name) === index)
  .sort();

// --- HTTP routes -----------------------------------------------------------
const routes = [...serverSource.matchAll(/\.route\("([^"]+)"/g)].map((m) => m[1]);

// --- report ----------------------------------------------------------------
console.log('v2 command inventory :', v2Commands.length);
console.log('COVERAGE.md commands  :', coveredCommands.length);
console.log('missing in coverage   :', missingCommands.length ? missingCommands.join(', ') : 'none');
console.log('extra in coverage     :', extraCommands.length ? extraCommands.join(', ') : 'none');
console.log('navigation pages      :', navPages.length, `(${navPages.join(', ')})`);
console.log('Tauri plugins         :', plugins.length, `(${plugins.join(', ')})`);
console.log('HTTP routes           :', routes.length, `(${routes.join(', ')})`);

const navExpected = 10;
const pluginExpected = 5;
const routeExpected = 3;
const problems = [];
if (v2Commands.length !== coveredCommands.length || missingCommands.length || extraCommands.length) {
  problems.push('COVERAGE.md command list does not match commands.rs');
}
if (navPages.length !== navExpected) {
  problems.push(`expected ${navExpected} navigation pages, found ${navPages.length}`);
}
if (plugins.length !== pluginExpected) {
  problems.push(`expected ${pluginExpected} Tauri plugins, found ${plugins.length}`);
}
if (routes.length !== routeExpected) {
  problems.push(`expected ${routeExpected} HTTP routes, found ${routes.length}`);
}

if (problems.length) {
  console.error('\ncoverage check FAILED');
  for (const problem of problems) {
    console.error('-', problem);
  }
  process.exit(1);
}

console.log('\ncoverage inventory OK');
