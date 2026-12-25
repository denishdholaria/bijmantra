#!/usr/bin/env node
import { readFileSync, readdirSync, statSync } from 'fs';
import { join, relative } from 'path';
const ROOT = 'src';
const DEEP_RE = /from\s+["']@\/capabilities\/([^/]+)\/(domain|data|state|ui|routes|application)\/[^"']*["']/g;
const CAP_RE = /from\s+["']@\/capabilities\/([^"']+)["']/g;
function collectFiles(dir, out=[]) {
  for (const e of readdirSync(dir)) {
    const p = join(dir,e);
    const s = statSync(p);
    if (s.isDirectory()) {
      if (e === 'node_modules' || e === 'dist' || e.startsWith('.')) continue;
      collectFiles(p,out);
    } else if (/\.(ts|tsx)$/.test(e)) out.push(p);
  }
  return out;
}
function stripComments(txt) {
  return txt.replace(/\/\*[\s\S]*?\*\//g, '').replace(/\/\/.*$/gm, '');
}
const files = collectFiles(ROOT);
let violations = [];
const legacyShimPrefixes = ['src/pages/', 'src/components/', 'src/lib/', 'src/divisions/', 'src/routes/', 'src/hooks/', 'src/store/', 'src/services/'];
function isLegacyShim(file) { return legacyShimPrefixes.some(p => file.startsWith(p)); }
for (const f of files) {
  const raw = readFileSync(f,'utf8');
  const txt = stripComments(raw);
  if (isLegacyShim(f)) continue;
  const isChecked = f.includes('/capabilities/') || f.includes('/app/') || f.includes('/platform/') || f.includes('/shared/');
  if (!isChecked) continue;
  const srcCapMatch = f.match(/capabilities\/([^/]+)/);
  const srcCap = srcCapMatch ? srcCapMatch[1] : null;
  let m;
  const re = new RegExp(DEEP_RE.source, 'g');
  while ((m = re.exec(txt)) !== null) {
    const importedCap = m[1];
    if (srcCap === importedCap) continue;
    violations.push({ type: 'deep-import', file: relative('.', f), import: m[0], importedCap });
  }
}
for (const f of files.filter(f => f.includes('/shared/'))) {
  const txt = stripComments(readFileSync(f,'utf8'));
  if ([...txt.matchAll(CAP_RE)].length > 0) violations.push({ type: 'shared-depends-on-capability', file: relative('.', f) });
}
let capGraph = {};
for (const f of files.filter(f => f.includes('/capabilities/'))) {
  const srcCap = f.match(/capabilities\/([^/]+)/)?.[1];
  if (!srcCap) continue;
  const txt = stripComments(readFileSync(f,'utf8'));
  for (const m of txt.matchAll(CAP_RE)) {
    const tgt = m[1];
    if (tgt === srcCap) continue;
    capGraph[srcCap] = capGraph[srcCap] || new Set();
    capGraph[srcCap].add(tgt);
  }
}
function hasCycle(graph) {
  const visited = new Set(), rec = new Set();
  const path = [];
  function dfs(node) {
    visited.add(node); rec.add(node); path.push(node);
    for (const n of graph[node] || []) {
      if (!visited.has(n) && dfs(n)) return true;
      if (rec.has(n)) { violations.push({ type: 'cycle', cycle: [...path, n].join(' -> ') }); return true; }
    }
    rec.delete(node); path.pop(); return false;
  }
  for (const n of Object.keys(graph)) if (!visited.has(n)) dfs(n);
}
hasCycle(capGraph);
// Ratchet: capability data services must not depend on the legacy apiClient
// service-registry singleton. Existing importers are grandfathered; new
// capability-owned data services must inject ApiClientCore instead. The
// importer count in this list must only decrease over time.
const API_CLIENT_RE = /from\s+['"]@\/lib\/api-client['"]|import\s*\(\s*['"]@\/lib\/api-client['"]\s*\)/g;
const apiClientGrandfathered = new Set([
  'src/capabilities/plant-breeding/phenotyping/data/phenomicUploadService.ts',
  // Dynamic await import() of the hub; migrate to injected ApiClientCore in a later slice.
  'src/capabilities/plant-breeding/genotyping/data/genotyping.ts',
]);
for (const f of files.filter((f) => f.includes('/capabilities/') && f.includes('/data/') && !/\.test\.[jt]sx?$/.test(f))) {
  const txt = stripComments(readFileSync(f,'utf8'));
  if ([...txt.matchAll(API_CLIENT_RE)].length === 0) continue;
  if (apiClientGrandfathered.has(relative('.', f))) continue;
  violations.push({ type: 'capability-data-depends-on-apiclient-hub', file: relative('.', f) });
}
// Ratchet: the legacy apiClient.trialService registry was retired — Trial
// reads go through the public trials capability contract. Any remaining
// reference is either a regression or a missed consumer.
const TRIAL_SERVICE_RE = /apiClient\s*\.\s*trialService/g;
for (const f of files) {
  if (!f.endsWith('.ts') && !f.endsWith('.tsx')) continue;
  const txt = stripComments(readFileSync(f,'utf8'));
  if ([...txt.matchAll(TRIAL_SERVICE_RE)].length === 0) continue;
  violations.push({ type: 'legacy-apiclient-trialservice', file: relative('.', f) });
}
// Ratchet: the legacy apiClient.studyService registry was retired — Study
// reads go through the public breeding capability contract. Any remaining
// reference is either a regression or a missed consumer.
const STUDY_SERVICE_RE = /apiClient\s*\.\s*studyService/g;
for (const f of files) {
  if (!f.endsWith('.ts') && !f.endsWith('.tsx')) continue;
  const txt = stripComments(readFileSync(f,'utf8'));
  if ([...txt.matchAll(STUDY_SERVICE_RE)].length === 0) continue;
  violations.push({ type: 'legacy-apiclient-studyservice', file: relative('.', f) });
}
if (violations.length) { console.error('❌ violations'); for (const v of violations) console.error(v); process.exit(1); } else console.log('✅ No capability boundary violations');
