/**
 * Controlled pilot — automated browser execution of the frozen 7-arc
 * breeder workflow against the live pilot station (Vite :5656, PG-backed
 * gateways, tenant.00 / actor.pilot via Vite dev identity).
 *
 * RULES (frozen pilot protocol):
 * - UI performs every action under test; API/DB reads only verify results.
 * - Fresh browser context per test (no storageState); real UI login each time.
 * - Fixture accessions are created via API in beforeAll ONLY because arc 1
 *   is expected to be blocked by the capability gate (recorded finding);
 *   every action under test still goes through the UI.
 * - Assertions are not weakened to match observed behavior.
 */
import { test, expect, request } from '@playwright/test';
import * as fs from 'fs';
import * as path from 'path';
import { execSync } from 'child_process';

const ART = '/home/dennis/src/bijmantra/bijmantraorg/.ai/pilot/playwright';
const shot = (name: string) => `${ART}/screenshots/${name}.png`;
const TS = Date.now();
const P = (s: string) => `PWB-${TS}-${s}`;
const UUID_RE = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i;

const DEV_HEADERS = { 'x-tenant-id': 'tenant.00', 'x-actor-id': 'actor.pilot' };
// Base URL is parameterized so the same suite targets either the local
// development environment (:5656) or the public pilot hostname. Caddy
// overwrites the dev identity headers at the pilot boundary, so the same
// contract holds for direct-API fixture/verification calls.
const B = process.env.E2E_BASE_URL || 'http://localhost:5656';
const ADMIN_EMAIL = process.env.E2E_ADMIN_EMAIL || 'admin@bijmantra.org';
const ADMIN_PASSWORD = process.env.E2E_ADMIN_PASSWORD || 'Admin123!';

const S: Record<string, string> = {}; // shared ids across serial arcs
const STATE_FILE = `${ART}/db/pilot-state.json`;
const LOCK_FILE = `${ART}/db/pilot-run.lock`;
function saveState() {
  fs.writeFileSync(STATE_FILE, JSON.stringify({ savedAt: Date.now(), S }, null, 2));
}
function loadState(): boolean {
  try {
    const raw = JSON.parse(fs.readFileSync(STATE_FILE, 'utf-8'));
    Object.assign(S, raw.S ?? {});
    return Object.keys(S).length > 0;
  } catch {
    return false;
  }
}
function lockFresh(maxAgeMs: number): boolean {
  try {
    return Date.now() - fs.statSync(LOCK_FILE).mtimeMs < maxAgeMs;
  } catch {
    return false;
  }
}
const netlog: Array<Record<string, unknown>> = [];
function note(entry: Record<string, unknown>) {
  const line = JSON.stringify({ t: new Date().toISOString(), worker: process.pid, ...entry });
  fs.appendFileSync(`${ART}/network/requests.jsonl`, line + '\n');
}

async function loginViaUI(page: any): Promise<void> {
  await page.goto('/login', { waitUntil: 'domcontentloaded' });
  await page.locator('input[type="email"], input[name="email"]').first().fill(ADMIN_EMAIL);
  await page.locator('input[type="password"]').first().fill(ADMIN_PASSWORD);
  await page.locator('button[type="submit"], button:has-text("Login"), button:has-text("Sign in")').first().click();
  await page.waitForURL(/\/(gateway|dashboard)/, { timeout: 20000 });
}

// Direct-API calls run outside the browser, so they carry no session cookie.
// Authenticate once per context via the login endpoint and attach the
// HttpOnly session cookie, mirroring what the browser sends automatically.
async function apiSessionContext(extraHeaders: Record<string, string> = {}) {
  const loginCtx = await request.newContext();
  const loginResp = await loginCtx.post(`${B}/api/auth/login`, {
    form: { username: ADMIN_EMAIL, password: ADMIN_PASSWORD },
  });
  if (!loginResp.ok()) throw new Error(`API login failed: ${loginResp.status()}`);
  const setCookie = (await loginResp.headersArray()).find(
    (h) => h.name.toLowerCase() === 'set-cookie',
  )?.value;
  await loginCtx.dispose();
  const sessionCookie = (setCookie ?? '').split(';')[0];
  if (!sessionCookie.startsWith('bijmantra_session=')) {
    throw new Error('login did not issue a bijmantra_session cookie');
  }
  return request.newContext({
    extraHTTPHeaders: { ...DEV_HEADERS, ...extraHeaders, cookie: sessionCookie },
  });
}

async function selectOption(page: any, triggerText: string, optionText: string): Promise<void> {
  // Open the Radix portal, scroll the option into view through its own
  // scroll ancestors (Playwright's default scroll misses Radix viewports
  // in long lists), then click with full actionability checks intact.
  await page.locator(`button:has-text("${triggerText}")`).first().click();
  const opt = page.locator(`[role="option"]:has-text("${optionText}")`).first();
  await opt.waitFor({ state: 'attached', timeout: 15000 });
  await opt.evaluate((e: Element) => e.scrollIntoView({ block: 'center' }));
  await opt.click();
}

test.describe('pilot breeder journey', () => {
  // NOTE: intentionally NOT serial — arc 1 is expected to fail on the
  // capability gate and must not skip arcs 2-7. Workers=1 in the pilot
  // config keeps definition order deterministic; shared state flows via S.
  test.beforeAll(async () => {
    for (const d of ['results', 'screenshots', 'traces', 'network', 'db', 'reevu', 'report']) {
      fs.mkdirSync(`${ART}/${d}`, { recursive: true });
    }
    // Worker-proof handoff: Playwright may restart workers between tests,
    // which wipes module state. State flows through pilot-state.json;
    // fixtures are created once per run (45-min lock).
    if (loadState() && lockFresh(45 * 60 * 1000)) return;
    for (const [tag, num] of [['FA', 'PWB-FA'], ['FB', 'PWB-FB']] as const) {
      const ctx = await apiSessionContext({ 'content-type': 'application/json' });
      const r = await ctx.post(`${B}/api/v2/germplasm/accessions`, {
        data: { accessionNumber: `${num}-${TS}`, genus: 'Oryza', species: 'sativa', idempotencyKey: `pwb-fixture-${tag}-${TS}` },
      });
      if (!r.ok()) throw new Error(`fixture accession ${tag} failed: ${r.status()}`);
      const body = await r.json();
      S[`acc${tag}`] = body.publicId;
      S[`${tag}num`] = `${num}-${TS}`;
      await ctx.dispose();
    }
    S.runTS = String(TS);
    fs.writeFileSync(LOCK_FILE, String(Date.now()));
    saveState();
    fs.writeFileSync(`${ART}/db/fixtures.json`, JSON.stringify(S, null, 2));
  });

  test.afterEach(async () => {
    saveState(); // worker-proof handoff for the next arc
  });

  test('arc 0 — real UI login reaches the app shell', async ({ page }) => {
    loadState();
    await loginViaUI(page);
    expect(page.url()).toMatch(/\/(gateway|dashboard)/);
    await page.screenshot({ path: shot('arc0-logged-in') });
  });

  test('arc 1 — register accessions via UI', async ({ page }) => {
    loadState();
    await loginViaUI(page);
    await page.goto('/germplasm/new', { waitUntil: 'networkidle' });
    await page.screenshot({ path: shot('arc1-germplasm-new') });
    // Frozen expectation: the accession form renders. If the capability
    // gate denies, this fails honestly and is recorded as a finding.
    await expect(page.getByRole('button', { name: 'Register Accession' })).toBeVisible({ timeout: 15000 });
    await page.locator('#accessionNumber').fill(P('A'));
    await page.locator('input[id="genus"], input[name="genus"]').first().fill('Oryza');
    await page.locator('input[id="species"], input[name="species"]').first().fill('sativa');
    const respP = page.waitForResponse((r) => r.url().includes('/api/v2/germplasm/accessions') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Register Accession' }).click();
    const resp = await respP;
    note({ arc: 1, op: 'POST accessions', status: resp.status(), 'x-request-id': await resp.headerValue('x-request-id') });
    expect(resp.ok()).toBeTruthy();
    const body = await resp.json();
    S.accUI = body.publicId;
    S.accUInum = P('A');
    await expect(page.getByText(P('A')).first()).toBeVisible({ timeout: 15000 });
    await page.screenshot({ path: shot('arc1-accession-created') });
  });

  test('arc 2 — breeding cross via UI (project + pickers)', async ({ page }) => {
    loadState();
    await loginViaUI(page);
    await page.goto('/crossingprojects', { waitUntil: 'networkidle' });
    await page.locator('input[placeholder*="RABI-2024"]').first().fill(P('PRJ'));
    await page.locator('input[placeholder*="Rainfed Rice"]').first().fill('Pilot wiring block');
    const respP = page.waitForResponse((r) => r.url().includes('/api/v2/breeding/projects') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Project' }).click();
    const resp = await respP;
    note({ arc: 2, op: 'POST projects', status: resp.status(), 'x-request-id': await resp.headerValue('x-request-id') });
    expect(resp.ok()).toBeTruthy();
    const proj = await resp.json();
    S.proj = proj.publicId;

    await page.goto('/crosses/new', { waitUntil: 'networkidle' });
    const crossCode = P('X');
    await page.locator('input[placeholder*="IR8xPETA"]').first().fill(crossCode);
    await page.locator('input[placeholder*="IR8 x Peta"]').first().fill('Pilot A x B');
    await selectOption(page, 'Select project', P('PRJ'));
    await selectOption(page, 'Select accession...', S.FBnum);
    await page.locator('input[aria-label="Male Parent UUID"]').fill(S.accFA);
    await page.locator('input[placeholder*="biparental"]').first().fill('biparental');
    await page.locator('input[placeholder*="e.g., F1"]').first().fill('F1');
    const respC = page.waitForResponse((r) => r.url().includes('/api/v2/breeding/crosses') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Cross' }).click();
    const rc = await respC;
    note({ arc: 2, op: 'POST crosses', status: rc.status(), 'x-request-id': await rc.headerValue('x-request-id') });
    expect(rc.ok()).toBeTruthy();
    const cross = await rc.json();
    S.cross = cross.publicId;
    S.crossCode = crossCode;
    expect(cross.femaleParent).toBe(S.accFB);
    await page.screenshot({ path: shot('arc2-cross-created') });
  });

  test('arc 3 — trial chain via UI (program/location/season/trial/study)', async ({ page }) => {
    loadState();
    await loginViaUI(page);
    await page.goto('/trial-setup', { waitUntil: 'networkidle' });
    await page.locator('input[placeholder="RABI-2024"]').fill(P('PG'));
    await page.locator('input[placeholder="Rainfed Rice Program"]').fill('Pilot program');
    let rp = page.waitForResponse((r) => r.url().includes('/api/v2/trials/programs') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Program' }).click();
    let rr = await rp;
    expect(rr.ok()).toBeTruthy();
    S.prog = (await rr.json()).publicId;

    await page.locator('input[placeholder="HYD"]').fill(P('L'));
    await page.locator('input[placeholder="Hyderabad Station"]').fill('Pilot station');
    rp = page.waitForResponse((r) => r.url().includes('/api/v2/trials/locations') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Location' }).click();
    rr = await rp;
    expect(rr.ok()).toBeTruthy();
    S.loc = (await rr.json()).publicId;

    await page.locator('input[placeholder="K24"]').fill(P('SE'));
    await page.locator('input[placeholder="Kharif 2024"]').fill('Pilot season');
    await page.locator('input[placeholder="2024 (1900..2100)"]').fill('2024');
    rp = page.waitForResponse((r) => r.url().includes('/api/v2/trials/seasons') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Season' }).click();
    rr = await rp;
    expect(rr.ok()).toBeTruthy();
    S.season = (await rr.json()).publicId;

    await page.locator('input[placeholder="T24"]').fill(P('TR'));
    await page.locator('input[placeholder="Drought trial 2024"]').fill('Pilot trial');
    await selectOption(page, 'Select program', P('PG'));
    rp = page.waitForResponse((r) => r.url().includes('/api/v2/trials/trials') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Trial' }).click();
    rr = await rp;
    note({ arc: 3, op: 'POST trials chain', status: rr.status(), 'x-request-id': await rr.headerValue('x-request-id') });
    expect(rr.ok()).toBeTruthy();
    S.trial = (await rr.json()).publicId;
    await page.screenshot({ path: shot('arc3-trial-setup') });

    await page.goto('/trial-studies', { waitUntil: 'networkidle' });
    await page.locator('input[placeholder="ST24-HYD"]').fill(P('ST'));
    await page.locator('input[placeholder="Hyderabad kharif study"]').fill('Pilot study');
    await selectOption(page, 'Select trial', P('TR'));
    await selectOption(page, 'Select location', P('L'));
    await selectOption(page, 'Select season', P('SE'));
    rp = page.waitForResponse((r) => r.url().includes('/api/v2/trials/studies') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Study' }).click();
    rr = await rp;
    note({ arc: 3, op: 'POST studies', status: rr.status(), 'x-request-id': await rr.headerValue('x-request-id') });
    expect(rr.ok()).toBeTruthy();
    S.study = (await rr.json()).publicId;
    await page.screenshot({ path: shot('arc3-study-created') });
  });

  test('arc 4 — variable, unit and observation via UI pickers', async ({ page }) => {
    loadState();
    await loginViaUI(page);
    await page.goto('/variables/setup', { waitUntil: 'networkidle' });
    await page.locator('input[placeholder="HT"]').fill(P('T'));
    await page.locator('input[placeholder="Plant height"]').fill('Pilot height');
    await page.locator('input[placeholder="Morphological"]').fill('Morphological');
    let rp = page.waitForResponse((r) => r.url().includes('/api/v2/ontology/traits') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Trait' }).click();
    let rr = await rp;
    expect(rr.ok()).toBeTruthy();
    const traitId = (await rr.json()).publicId;
    await page.locator('input[placeholder="RULER"]').fill(P('M'));
    await page.locator('input[placeholder="Ruler measurement"]').fill('Pilot ruler');
    await page.locator('input[placeholder="Measurement"]').fill('Measurement');
    rp = page.waitForResponse((r) => r.url().includes('/api/v2/ontology/methods') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Method' }).click();
    rr = await rp;
    expect(rr.ok()).toBeTruthy();
    const methodId = (await rr.json()).publicId;
    await page.locator('input[placeholder="CM"]').fill(P('S'));
    await page.locator('input[placeholder="Centimeters"]').fill('Pilot cm');
    await page.locator('button:has-text("Select datatype")').first().click();
    await page.locator('[role="option"]:has-text("numeric")').first().click();
    await page.locator('input[placeholder="cm (≤32)"]').fill('cm');
    rp = page.waitForResponse((r) => r.url().includes('/api/v2/ontology/scales') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Scale' }).click();
    rr = await rp;
    expect(rr.ok()).toBeTruthy();
    const scaleId = (await rr.json()).publicId;

    await page.goto('/variables', { waitUntil: 'networkidle' });
    await page.locator('input[placeholder="HT_RULER_CM"]').fill(P('V'));
    await page.locator('input[placeholder="Plant height by ruler in cm"]').fill('Pilot height var');
    await selectOption(page, 'Select trait', P('T'));
    await selectOption(page, 'Select method', P('M'));
    await selectOption(page, 'Select scale', P('S'));
    rp = page.waitForResponse((r) => r.url().includes('/api/v2/ontology/variables') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Variable' }).click();
    rr = await rp;
    note({ arc: 4, op: 'POST variables chain', status: rr.status(), 'x-request-id': await rr.headerValue('x-request-id') });
    expect(rr.ok()).toBeTruthy();
    const variable = await rr.json();
    S.variable = variable.publicId;
    expect([variable.traitId, variable.methodId, variable.scaleId]).toEqual([traitId, methodId, scaleId]);
    await page.screenshot({ path: shot('arc4-variable-created') });

    await page.goto('/observationunits/new', { waitUntil: 'networkidle' });
    const unitCode = P('U');
    await page.locator('#unit-code').fill(unitCode);
    await page.locator('#unit-name').fill('Pilot plot 1');
    // No study picker on the unit form (recorded UX finding): paste applies.
    await page.locator('#unit-study').fill(S.study);
    await page.locator('#unit-germplasm').fill(S.accFA);
    rp = page.waitForResponse((r) => r.url().includes('/api/v2/phenotype/units') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Create Unit' }).click();
    rr = await rp;
    note({ arc: 4, op: 'POST units', status: rr.status(), 'x-request-id': await rr.headerValue('x-request-id') });
    expect(rr.ok()).toBeTruthy();
    const unit = await rr.json();
    S.unit = unit.publicId;
    S.unitCode = unitCode;
    expect(unit.studyRef).toBe(S.study);

    await page.goto('/observations/collect', { waitUntil: 'networkidle' });
    await page.locator('#obs-code').fill(P('O'));
    await selectOption(page, 'Select variable — or paste UUID below', P('V'));
    await selectOption(page, 'Select unit — or paste UUID below', P('U'));
    await page.locator('#obs-value').fill('112.5');
    rp = page.waitForResponse((r) => r.url().includes('/api/v2/phenotype/observations') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Observation' }).click();
    rr = await rp;
    note({ arc: 4, op: 'POST observations', status: rr.status(), 'x-request-id': await rr.headerValue('x-request-id') });
    expect(rr.ok()).toBeTruthy();
    const obs = await rr.json();
    expect(obs.value).toBe('112.5');
    expect(obs.variableRef).toBe(S.variable);
    S.obs = obs.publicId;
    await page.screenshot({ path: shot('arc4-observation-recorded') });
  });

  test('arc 5 — selection verdict via UI subject picker', async ({ page }) => {
    loadState();
    await loginViaUI(page);
    await page.goto('/selections/new', { waitUntil: 'networkidle' });
    const vdCode = P('VD');
    await page.locator('#verdict-code').fill(vdCode);
    await page.locator('input[placeholder*="Rabi shortlist"]').first().fill('Pilot advance');
    await selectOption(page, 'Select cross or accession...', S.crossCode);
    await expect(page.locator('input[aria-label="Subject UUID"]')).toHaveValue(S.cross, { timeout: 15000 });
    await page.locator('button:has-text("Select verdict")').first().click();
    await page.locator('[role="option"]:has-text("advance")').first().click();
    await page.locator('#verdict-notes').fill('Vigorous pilot stand.');
    const rp = page.waitForResponse((r) => r.url().includes('/api/v2/breeding/selections') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Verdict' }).click();
    const rr = await rp;
    note({ arc: 5, op: 'POST selections', status: rr.status(), 'x-request-id': await rr.headerValue('x-request-id') });
    expect(rr.ok()).toBeTruthy();
    const verdict = await rr.json();
    S.verdict = verdict.publicId;
    S.vdCode = vdCode;
    expect(verdict.subjectRef).toBe(S.cross);
    expect(verdict.decision).toBe('advance');
    await page.screenshot({ path: shot('arc5-verdict-recorded') });
  });

  test('arc 5b — verdict via paste fallback (chain continuity; picker failure stands)', async ({ page }) => {
    loadState();
    if (S.verdict) return; // picker path already succeeded
    loadState();
    await loginViaUI(page);
    await page.goto('/selections/new', { waitUntil: 'networkidle' });
    const vdCode = P('VD');
    await page.locator('#verdict-code').fill(vdCode);
    await page.locator('input[placeholder*="Rabi shortlist"]').first().fill('Pilot advance');
    await page.locator('input[aria-label="Subject UUID"]').fill(S.cross);
    await page.locator('button:has-text("Select verdict")').first().click();
    await page.locator('[role="option"]:has-text("advance")').first().click();
    await page.locator('#verdict-notes').fill('Vigorous pilot stand.');
    const rp = page.waitForResponse((r) => r.url().includes('/api/v2/breeding/selections') && r.request().method() === 'POST', { timeout: 30000 });
    await page.getByRole('button', { name: 'Record Verdict' }).click();
    const rr = await rp;
    note({ arc: '5b', op: 'POST selections (paste fallback)', status: rr.status(), 'x-request-id': await rr.headerValue('x-request-id') });
    expect(rr.ok()).toBeTruthy();
    const verdict = await rr.json();
    S.verdict = verdict.publicId;
    S.vdCode = vdCode;
    S.verdictVia = 'paste-fallback';
    expect(verdict.subjectRef).toBe(S.cross);
    await page.screenshot({ path: shot('arc5b-verdict-paste-fallback') });
  });

  test('arc 6 — REEVU evidence via UI (auto-ask) + export', async ({ page }) => {
    loadState();
    loadState();
    await loginViaUI(page);
    const rp = page.waitForResponse((r) => r.url().includes('/api/v2/reevu/answers') && r.request().method() === 'POST', { timeout: 120000 });
    await page.goto(`/reevu/selection-evidence?verdict=${S.vdCode}`, { waitUntil: 'domcontentloaded' });
    const rr = await rp;
    note({ arc: 6, op: 'POST reevu answers', status: rr.status(), 'x-request-id': await rr.headerValue('x-request-id') });
    expect(rr.ok()).toBeTruthy();
    const answer = await rr.json();
    fs.writeFileSync(`${ART}/reevu/last-answer.json`, JSON.stringify(answer, null, 2));
    const evid = answer.evidence ?? [];
    const kinds = new Set(evid.map((e: any) => e.kind));
    // Frozen scenario records the verdict WITHOUT trial context, so the
    // lawful pack is verdict + subject cross + parent accessions (the
    // trialless degradation proven in validation-2). Trial/study/observation
    // kinds require the optional trialRef, which the scenario does not set.
    for (const k of ['verdict', 'cross', 'accession']) {
      expect(kinds.has(k)).toBeTruthy();
    }
    const verdictRow = evid.find((e: any) => e.kind === 'verdict');
    expect(verdictRow?.code).toBe(S.vdCode);
    expect(verdictRow?.decision).toBe('advance');
    expect(evid.filter((e: any) => e.unresolved).length).toBe(0);
    fs.writeFileSync(`${ART}/reevu/pilot-answer.json`, JSON.stringify(answer, null, 2));
    // Read-back path (session preservation proof).
    const answerId = (answer as any).answerId ?? (answer as any).publicId;
    const ctx = await apiSessionContext();
    const rb = await ctx.get(`${B}/api/v2/reevu/answers/${answerId}`);
    expect(rb.ok()).toBeTruthy();
    await ctx.dispose();
    await expect(page.getByText(S.vdCode).first()).toBeVisible({ timeout: 30000 });
    await page.screenshot({ path: shot('arc6-reevu-pack') });
  });

  test('arc 7 — rediscovery from cross detail through UI links', async ({ page }) => {
    loadState();
    await loginViaUI(page);
    await page.goto(`/crosses/${S.cross}`, { waitUntil: 'networkidle' });
    await expect(page.getByText(S.crossCode).first()).toBeVisible({ timeout: 20000 });
    await page.screenshot({ path: shot('arc7-cross-detail') });
    await page.getByRole('link', { name: 'View Verdicts' }).click();
    await page.waitForURL(/\/selections\?subjectRef=/, { timeout: 45000 });
    expect(page.url()).toContain(S.cross);
    await expect(page.getByText(S.vdCode).first()).toBeVisible({ timeout: 20000 });
    await page.screenshot({ path: shot('arc7-filtered-verdicts') });
    await page.getByRole('link', { name: S.vdCode }).first().click();
    await expect(page.getByText('Related Verdicts')).toBeVisible({ timeout: 20000 });
    await page.getByRole('link', { name: 'View Evidence' }).click();
    await page.waitForURL(/\/reevu\/selection-evidence\?verdict=/, { timeout: 20000 });
    await expect(page.getByText(S.vdCode).first()).toBeVisible({ timeout: 60000 });
    await page.screenshot({ path: shot('arc7-evidence-rediscovered') });
  });

  test.afterAll(async () => {
    // Independent persistence + attribution verification (inspection only).
    loadState();
    const ctx = await apiSessionContext();
    const checks: Array<Record<string, unknown>> = [];
    const get = async (label: string, url: string) => {
      const r = await ctx.get(url);
      checks.push({ label, status: r.status(), 'x-request-id': r.headers()['x-request-id'] ?? null });
      return r;
    };
    const cross = await (await get('cross', `${B}/api/v2/breeding/crosses/${S.cross}`)).json();
    checks.push({ crossParents: [cross.femaleParent === S.accFB, cross.maleParent === S.accFA] });
    const verdicts = await (await get('verdicts-by-subject', `${B}/api/v2/breeding/selections?subjectRef=${S.cross}`)).json();
    checks.push({ verdictCodes: verdicts.data.map((v: any) => v.code) });
    const obs = await (await get('observations-by-unit', `${B}/api/v2/phenotype/observations?unitCode=${S.unitCode}`)).json();
    checks.push({ obsValues: obs.data.map((o: any) => o.value) });
    await ctx.dispose();
    const audit = execSync(
      `podman exec bijmantra-seedlot-postgres psql -U seedlot_app -d breeding -tc "SET app.tenant_id='tenant.00'; select code, actor_id from breeding_selection where code = '${S.vdCode}';"`,
    ).toString();
    checks.push({ auditVerdictCode: S.vdCode });
    checks.push({ audit });
    fs.writeFileSync(`${ART}/db/verification.json`, JSON.stringify(checks, null, 2));
  });
});
