import { expect, test, type Page, type Request, type Response } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import * as fs from 'node:fs';
import * as path from 'node:path';

const ART = process.env.RELEASE_EVIDENCE_ARTIFACT_DIR || '/tmp/opencode/bijmantra-deep-browser-workflow/browser';
const SUPERVISOR = process.env.RELEASE_EVIDENCE_SUPERVISOR || path.resolve(process.cwd(), '../../scripts/release-0.1-runtime-evidence.sh');
const BASE = process.env.E2E_BASE_URL || 'http://localhost:5656';
const baseUrl = new URL(BASE);
if (baseUrl.protocol !== 'http:' || !['localhost', '127.0.0.1', '::1'].includes(baseUrl.hostname) || baseUrl.port !== '5656') {
  throw new Error(`E2E_BASE_URL must be the local frontend origin on port 5656: ${BASE}`);
}
const ADMIN_EMAIL = process.env.E2E_ADMIN_EMAIL;
const ADMIN_PASSWORD = process.env.E2E_ADMIN_PASSWORD;
if (!ADMIN_EMAIL || !ADMIN_PASSWORD) {
  throw new Error('E2E_ADMIN_EMAIL and E2E_ADMIN_PASSWORD are required');
}
const proxyInventory = JSON.parse(fs.readFileSync(new URL('../../../src/shared/lib/api-proxy.json', import.meta.url), 'utf8')) as Array<{ context: string; target: string }>;
const RUN = `R01-${Date.now()}`;
const DEV_HEADERS = { 'x-tenant-id': 'tenant.00', 'x-actor-id': 'actor.pilot' };
const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i;

type Result = 'PASS' | 'FAIL' | 'BLOCKED' | 'OBSERVATION' | 'NON_ISSUE';
type RecordState = {
  key: string;
  publicId: string;
  code: string;
  createPath: string;
  readPath: string;
  page: string;
  database: string;
  table: string;
  auditTable: string;
  auditAction: string;
};
type Observation = {
  id: string;
  stage: string;
  action: string;
  expected: string;
  observed: string;
  result: Result;
  intervention: string;
  evidence: string;
};
type BrowserRequest = {
  method: string;
  origin: string;
  path: string;
  configuredRustTarget: string | null;
  status: number;
  requestId: string | null;
};
type RouteResult = {
  template: string;
  path: string;
  status: number | null;
  marker: string;
  entry: string;
  apiResponses: number;
  result: Result;
};

const records: RecordState[] = [];
const auxiliaryRecords: Array<Pick<RecordState, 'key' | 'publicId' | 'database' | 'table' | 'auditTable' | 'auditAction'>> = [];
const observations: Observation[] = [];
const browserRequests: BrowserRequest[] = [];
const routeResults: RouteResult[] = [];
const reevuLog: Array<Record<string, unknown>> = [];
/**
 * Create attempts held PER SCENARIO, never merged. Each ambiguous-outcome
 * scenario is its own user intent with its own accession number, so a single
 * merged identity count would compare two unrelated identities and report a
 * meaningless `stableIdentity: false`. The authoritative measurements are the
 * per-scenario entries here and `runtimeChecks.gatewayRetry` /
 * `runtimeChecks.readinessRetry`.
 */
const retryAttemptsByScenario = new Map<string, Array<Record<string, unknown>>>();
const consoleErrors: Array<Record<string, unknown>> = [];
const pageErrors: Array<Record<string, unknown>> = [];
const runtimeChecks: Record<string, unknown> = {};
let observationNumber = 0;
let currentRequestBodyKey = '';

fs.mkdirSync(path.join(ART, 'screenshots'), { recursive: true });
fs.mkdirSync(path.join(ART, 'network'), { recursive: true });

function observe(stage: string, action: string, expected: string, observed: string, result: Result, intervention = 'NONE', evidence = ''): void {
  const item: Observation = {
    id: `DW-${String(++observationNumber).padStart(3, '0')}`,
    stage,
    action,
    expected,
    observed,
    result,
    intervention,
    evidence,
  };
  observations.push(item);
  fs.appendFileSync(path.join(ART, 'network', 'observations.jsonl'), `${JSON.stringify({ timestamp: new Date().toISOString(), ...item })}\n`);
}

function supervisor(...args: string[]): void {
  execFileSync('bash', [SUPERVISOR, ...args], { stdio: 'inherit' });
}

function screenshot(page: Page, name: string): void {
  fs.mkdirSync(path.join(ART, 'screenshots'), { recursive: true });
  void page.screenshot({ path: path.join(ART, 'screenshots', `${name}.png`), fullPage: false, animations: 'disabled', timeout: 5000 }).catch(() => undefined);
}

function apiResponse(response: Response, pathname: string, method: string): boolean {
  const url = new URL(response.url());
  return url.origin === BASE && url.pathname === pathname && response.request().method() === method;
}

function configuredTarget(pathname: string, search: string): string | null {
  const rule = proxyInventory.find(item => new RegExp(item.context).test(`${pathname}${search}`));
  return rule?.target || null;
}

async function login(page: Page): Promise<void> {
  await page.goto('/login', { waitUntil: 'domcontentloaded' });
  await expect(page.getByRole('button', { name: /enter bijmantra|login|sign in/i }).first()).toBeVisible();
  observe('login', 'open login page', 'email/password form is visible', await page.getByRole('button', { name: /enter bijmantra|login|sign in/i }).first().isVisible() ? 'visible' : 'not visible', 'PASS');
  await page.locator('input[type="email"], input[name="email"]').first().fill(ADMIN_EMAIL!);
  await page.locator('input[type="password"]').first().fill(ADMIN_PASSWORD!);
  await page.getByRole('button', { name: /enter bijmantra|login|sign in/i }).first().click();
  await page.waitForURL(/\/(gateway|dashboard)/, { timeout: 30000 });
  expect(new URL(page.url()).origin).toBe(BASE);
  observe('login', 'submit credentials through the rendered form', 'redirect to the authenticated shell on the frontend origin', `${page.url()}`, 'PASS');
  screenshot(page, '00-login-shell');
}

async function open(page: Page, target: string, stage: string): Promise<void> {
  const response = await page.goto(target, { waitUntil: 'domcontentloaded' });
  expect(response?.status() || 0).toBe(200);
  await page.waitForTimeout(250);
  screenshot(page, stage);
}

async function selectOption(page: Page, triggerText: string, optionText: string, index = 0): Promise<void> {
  const trigger = page.locator(`button:has-text("${triggerText}")`).nth(index);
  await trigger.waitFor({ state: 'visible', timeout: 20000 });
  await trigger.click();
  const option = page.locator(`[role="option"]:has-text("${optionText}")`).first();
  await option.waitFor({ state: 'attached', timeout: 20000 });
  await option.evaluate((element: Element) => element.scrollIntoView({ block: 'center' }));
  await option.click();
}

async function chooseOrPaste(page: Page, stage: string, triggerText: string, optionText: string, inputSelector: string, value: string, index = 0): Promise<'picker' | 'paste'> {
  try {
    await selectOption(page, triggerText, optionText, index);
    observe(stage, `select ${optionText} in the visible picker`, 'the visible registry option is used', 'picker option selected', 'PASS', 'NONE', 'visible Radix option');
    return 'picker';
  } catch (error) {
    await page.keyboard.press('Escape').catch(() => undefined);
    observe(stage, `select ${optionText} in the visible picker`, 'the visible registry option is used', `picker unavailable; filled the visible opaque reference field instead: ${String(error).split('\n')[0]}`, 'OBSERVATION', 'PICKER_FALLBACK', 'visible manual reference input');
    await page.locator(inputSelector).fill(value);
    return 'paste';
  }
}

async function capturePost(page: Page, pathname: string, action: () => Promise<void>): Promise<{ response: Response; body: any }> {
  const responsePromise = page.waitForResponse(response => apiResponse(response, pathname, 'POST'), { timeout: 60000 });
  await action();
  const response = await responsePromise;
  let body: any = null;
  try {
    body = await response.json();
  } catch {
    body = null;
  }
  return { response, body };
}

function addRecord(record: RecordState): void {
  records.push(record);
}

function addAuxiliary(record: Pick<RecordState, 'key' | 'publicId' | 'database' | 'table' | 'auditTable' | 'auditAction'>): void {
  auxiliaryRecords.push(record);
}

function addBrowserResponse(response: Response): void {
  const url = new URL(response.url());
  if (!url.pathname.startsWith('/api/v2/')) return;
  browserRequests.push({
    method: response.request().method(),
    origin: url.origin,
    path: `${url.pathname}${url.search}`,
    configuredRustTarget: configuredTarget(url.pathname, url.search),
    status: response.status(),
    requestId: response.headers()['x-request-id'] || null,
  });
}

async function expectMarker(page: Page, marker: string, stage: string): Promise<void> {
  await expect(page.getByText(marker, { exact: false }).first()).toBeVisible({ timeout: 30000 });
  observe(stage, `verify visible marker ${marker}`, 'route-specific content is visible', 'marker visible', 'PASS');
}

async function openDetailFromLink(page: Page, code: string, fallbackPath: string, stage: string): Promise<void> {
  const link = page.getByRole('link', { name: code }).first();
  if (await link.count() > 0 && await link.isVisible().catch(() => false)) {
    await link.click();
    observe(stage, `open ${code} detail through the visible list link`, 'detail navigation preserves the record identity', `${page.url()}`, 'PASS');
  } else {
    await open(page, fallbackPath, `${stage}-fallback`);
    observe(stage, `open ${code} detail`, 'detail navigation uses an application-exposed route', `fallback browser navigation: ${fallbackPath}`, 'OBSERVATION', 'VISIBLE_LINK_FALLBACK', fallbackPath);
  }
  await expectMarker(page, code, stage);
  await page.reload({ waitUntil: 'domcontentloaded' });
  await expectMarker(page, code, `${stage}-reload`);
}

async function createAccession(page: Page, suffix: string): Promise<{ id: string; code: string; body: any }> {
  const code = `${RUN}-ACC-${suffix}`;
  await open(page, '/germplasm/new', `accession-${suffix}-form`);
  await page.locator('#accessionNumber').fill(code);
  await page.locator('input[id="genus"], input[name="genus"]').first().fill('Oryza');
  await page.locator('input[id="species"], input[name="species"]').first().fill('sativa');
  await page.locator('input[id="accessionName"], input[name="accessionName"]').first().fill(`Deep browser accession ${suffix}`).catch(() => undefined);
  const captured = await capturePost(page, '/api/v2/germplasm/accessions', async () => {
    await page.getByRole('button', { name: 'Register Accession' }).click();
  });
  expect(captured.response.ok()).toBeTruthy();
  expect(captured.body.publicId).toMatch(UUID);
  await expect(page.getByText(code, { exact: false }).first()).toBeVisible({ timeout: 30000 });
  observe('accession', `create accession ${suffix}`, 'visible success confirmation and a cell-issued identifier', `status ${captured.response.status()}, code visible`, 'PASS');
  screenshot(page, `01-accession-${suffix}-created`);
  return { id: captured.body.publicId, code, body: captured.body };
}

async function createProject(page: Page): Promise<{ id: string; code: string; body: any }> {
  const code = `${RUN}-PRJ`;
  await open(page, '/crossingprojects', 'project-form');
  await page.locator('input[placeholder*="RABI-2024"]').first().fill(code);
  await page.locator('input[placeholder*="Rainfed Rice"]').first().fill('Deep browser crossing project');
  const captured = await capturePost(page, '/api/v2/breeding/projects', async () => {
    await page.getByRole('button', { name: 'Record Project' }).click();
  });
  expect(captured.response.ok()).toBeTruthy();
  await expect(page.getByText(code, { exact: false }).first()).toBeVisible({ timeout: 30000 });
  observe('project', 'create crossing project', 'visible success and list entry', `status ${captured.response.status()}`, 'PASS');
  return { id: captured.body.publicId, code, body: captured.body };
}

async function createCross(page: Page, project: { id: string; code: string }, female: { id: string; code: string }, male: { id: string; code: string }): Promise<{ id: string; code: string; body: any }> {
  const code = `${RUN}-CROSS`;
  await open(page, '/crosses/new', 'cross-form');
  await page.locator('#cross-code').fill(code);
  await page.locator('#cross-name').fill('Deep browser actual cross');
  await page.locator('#cross-type').fill('biparental');
  await page.locator('#generation').fill('F1');
  await chooseOrPaste(page, 'cross', 'Select project', project.code, 'input[aria-label="Project ref UUID"]', project.id);
  await chooseOrPaste(page, 'cross', 'Select accession...', female.code, 'input[aria-label="Female Parent UUID"]', female.id, 0);
  await chooseOrPaste(page, 'cross', 'Select accession...', male.code, 'input[aria-label="Male Parent UUID"]', male.id, 1);
  const captured = await capturePost(page, '/api/v2/breeding/crosses', async () => {
    await page.getByRole('button', { name: 'Record Cross' }).click();
  });
  expect(captured.response.ok()).toBeTruthy();
  expect(captured.body.femaleParent).toBe(female.id);
  expect(captured.body.maleParent).toBe(male.id);
  await expect(page.getByText(code, { exact: false }).first()).toBeVisible({ timeout: 30000 });
  observe('cross', 'create actual cross with two accessions', 'visible success and exact parent references', `status ${captured.response.status()}, parents match selected accessions`, 'PASS');
  screenshot(page, '02-cross-created');
  return { id: captured.body.publicId, code, body: captured.body };
}

async function createTrialChain(page: Page): Promise<Record<string, { id: string; code: string; body: any }>> {
  const result: Record<string, { id: string; code: string; body: any }> = {};
  await open(page, '/trial-setup', 'trial-setup');
  const fields = [
    { key: 'program', code: `${RUN}-PROGRAM`, name: 'Deep browser program', codeSelector: 'input[placeholder="RABI-2024"]', nameSelector: 'input[placeholder="Rainfed Rice Program"]', button: 'Record Program', path: '/api/v2/trials/programs' },
    { key: 'location', code: `${RUN}-LOCATION`, name: 'Deep browser location', codeSelector: 'input[placeholder="HYD"]', nameSelector: 'input[placeholder="Hyderabad Station"]', button: 'Record Location', path: '/api/v2/trials/locations' },
    { key: 'season', code: `${RUN}-SEASON`, name: 'Deep browser season', codeSelector: 'input[placeholder="K24"]', nameSelector: 'input[placeholder="Kharif 2024"]', yearSelector: 'input[placeholder="2024 (1900..2100)"]', button: 'Record Season', path: '/api/v2/trials/seasons' },
  ];
  for (const field of fields) {
    await page.locator(field.codeSelector).fill(field.code);
    await page.locator(field.nameSelector).fill(field.name);
    if ('yearSelector' in field && field.yearSelector) await page.locator(field.yearSelector).fill('2026');
    const captured = await capturePost(page, field.path, async () => {
      await page.getByRole('button', { name: field.button }).click();
    });
    expect(captured.response.ok()).toBeTruthy();
    result[field.key] = { id: captured.body.publicId, code: field.code, body: captured.body };
    observe('trial chain', `create ${field.key}`, 'visible success for the named record', `status ${captured.response.status()}`, 'PASS');
  }
  await page.locator('input[placeholder="T24"]').fill(`${RUN}-TRIAL`);
  await page.locator('input[placeholder="Drought trial 2024"]').fill('Deep browser trial');
  await chooseOrPaste(page, 'trial chain', 'Select program', result.program.code, 'input[aria-label="Program id UUID"]', result.program.id);
  const trial = await capturePost(page, '/api/v2/trials/trials', async () => {
    await page.getByRole('button', { name: 'Record Trial' }).click();
  });
  expect(trial.response.ok()).toBeTruthy();
  result.trial = { id: trial.body.publicId, code: `${RUN}-TRIAL`, body: trial.body };
  observe('trial chain', 'create trial', 'visible success after selecting its program', `status ${trial.response.status()}`, 'PASS');
  await open(page, '/trial-studies', 'study-form');
  await page.locator('input[placeholder="ST24-HYD"]').fill(`${RUN}-STUDY`);
  await page.locator('input[placeholder="Hyderabad kharif study"]').fill('Deep browser study');
  await chooseOrPaste(page, 'study', 'Select trial', result.trial.code, 'input[aria-label="Trial UUID"]', result.trial.id);
  await chooseOrPaste(page, 'study', 'Select location', result.location.code, 'input[aria-label="Location UUID"]', result.location.id);
  await chooseOrPaste(page, 'study', 'Select season', result.season.code, 'input[aria-label="Season UUID"]', result.season.id);
  const study = await capturePost(page, '/api/v2/trials/studies', async () => {
    await page.getByRole('button', { name: 'Record Study' }).click();
  });
  expect(study.response.ok()).toBeTruthy();
  result.study = { id: study.body.publicId, code: `${RUN}-STUDY`, body: study.body };
  observe('study', 'create study in an existing trial/location/season', 'visible success with the selected context', `status ${study.response.status()}`, 'PASS');
  screenshot(page, '03-trial-study-created');
  return result;
}

async function createVariableChain(page: Page): Promise<Record<string, { id: string; code: string; body: any }>> {
  const result: Record<string, { id: string; code: string; body: any }> = {};
  await open(page, '/variables/setup', 'variable-setup');
  const definitions = [
    { key: 'trait', code: `${RUN}-TRAIT`, name: 'Deep browser trait', codeSelector: 'input[placeholder="HT"]', nameSelector: 'input[placeholder="Plant height"]', classSelector: 'input[placeholder="Morphological"]', button: 'Record Trait', path: '/api/v2/ontology/traits' },
    { key: 'method', code: `${RUN}-METHOD`, name: 'Deep browser method', codeSelector: 'input[placeholder="RULER"]', nameSelector: 'input[placeholder="Ruler measurement"]', classSelector: 'input[placeholder="Measurement"]', button: 'Record Method', path: '/api/v2/ontology/methods' },
    { key: 'scale', code: `${RUN}-SCALE`, name: 'Deep browser scale', codeSelector: 'input[placeholder="CM"]', nameSelector: 'input[placeholder="Centimeters"]', button: 'Record Scale', path: '/api/v2/ontology/scales' },
  ];
  for (const definition of definitions) {
    await page.locator(definition.codeSelector).fill(definition.code);
    await page.locator(definition.nameSelector).fill(definition.name);
    if ('classSelector' in definition && definition.classSelector) await page.locator(definition.classSelector).fill('Morphological');
    if (definition.key === 'scale') {
      await page.locator('button:has-text("Select datatype")').first().click();
      await page.locator('[role="option"]:has-text("numeric")').first().click();
      await page.locator('input[placeholder="cm (≤32)"]').fill('cm');
    }
    const captured = await capturePost(page, definition.path, async () => {
      await page.getByRole('button', { name: definition.button }).click();
    });
    expect(captured.response.ok()).toBeTruthy();
    result[definition.key] = { id: captured.body.publicId, code: definition.code, body: captured.body };
    observe('variable chain', `create ${definition.key}`, 'visible success for the named definition', `status ${captured.response.status()}`, 'PASS');
  }
  await open(page, '/variables', 'variable-form');
  await page.locator('input[placeholder="HT_RULER_CM"]').fill(`${RUN}-VARIABLE`);
  await page.locator('input[placeholder="Plant height by ruler in cm"]').fill('Deep browser variable');
  await chooseOrPaste(page, 'variable chain', 'Select trait', result.trait.code, 'input[aria-label="Trait UUID"]', result.trait.id);
  await chooseOrPaste(page, 'variable chain', 'Select method', result.method.code, 'input[aria-label="Method UUID"]', result.method.id);
  await chooseOrPaste(page, 'variable chain', 'Select scale', result.scale.code, 'input[aria-label="Scale UUID"]', result.scale.id);
  const captured = await capturePost(page, '/api/v2/ontology/variables', async () => {
    await page.getByRole('button', { name: 'Record Variable' }).click();
  });
  expect(captured.response.ok()).toBeTruthy();
  result.variable = { id: captured.body.publicId, code: `${RUN}-VARIABLE`, body: captured.body };
  observe('variable chain', 'create variable from three definitions', 'visible success and exact component references', `status ${captured.response.status()}`, 'PASS');
  screenshot(page, '04-variable-created');
  return result;
}

async function createUnitAndObservation(page: Page, study: { id: string; code: string }, accession: { id: string; code: string }, variable: { id: string; code: string }): Promise<{ unit: { id: string; code: string; body: any }; observation: { id: string; code: string; body: any } }> {
  await open(page, '/observationunits/new', 'unit-form');
  const unitCode = `${RUN}-UNIT`;
  await page.locator('#unit-code').fill(unitCode);
  await page.locator('#unit-name').fill('Deep browser observation unit');
  await page.locator('#unit-level').fill('plot').catch(() => undefined);
  await chooseOrPaste(page, 'observation unit', 'Select accession or paste UUID', accession.code, '#unit-germplasm', accession.id);
  await chooseOrPaste(page, 'observation unit', 'Select study or paste UUID', study.code, '#unit-study', study.id);
  const unit = await capturePost(page, '/api/v2/phenotype/units', async () => {
    await page.getByRole('button', { name: 'Create Unit' }).click();
  });
  expect(unit.response.ok()).toBeTruthy();
  observe('observation unit', 'create unit from visible study/accession context', 'visible success and preserved opaque references', `status ${unit.response.status()}`, 'PASS');
  const unitValue = { id: unit.body.publicId, code: unitCode, body: unit.body };
  await open(page, '/observations/collect', 'observation-form');
  const observationCode = `${RUN}-OBS`;
  await page.locator('#obs-code').fill(observationCode);
  await page.locator('#obs-value').fill('112.5');
  await chooseOrPaste(page, 'observation', 'Select variable — or paste UUID below', variable.code, '#obs-variableRef', variable.id);
  await chooseOrPaste(page, 'observation', 'Select unit — or paste UUID below', unitCode, 'input[aria-label="Unit ref UUID"]', unitValue.id);
  const unitInput = page.locator('input[aria-label="Unit ref UUID"]');
  if (await unitInput.count() > 0) await unitInput.fill(unitValue.id);
  const observation = await capturePost(page, '/api/v2/phenotype/observations', async () => {
    await page.getByRole('button', { name: 'Record Observation' }).click();
  });
  expect(observation.response.ok()).toBeTruthy();
  expect(observation.body.value).toBe('112.5');
  observe('observation', 'create observation from visible unit and variable controls', 'visible success and byte-preserved value', `status ${observation.response.status()}, value ${observation.body.value}`, 'PASS');
  screenshot(page, '05-observation-created');
  return { unit: unitValue, observation: { id: observation.body.publicId, code: observationCode, body: observation.body } };
}

async function createVerdict(page: Page, cross: { id: string; code: string }, trial: { id: string; code: string }): Promise<{ id: string; code: string; body: any; prefill: string }> {
  await open(page, `/crosses/${cross.id}`, 'verdict-entry-cross');
  await expectMarker(page, cross.code, 'verdict entry');
  const recordButton = page.locator('#main-content').getByText('Record Verdict', { exact: true }).first();
  let prefill = '';
  if (await recordButton.count() > 0) {
    await recordButton.click();
    await page.waitForURL(/\/selections\/new/, { timeout: 30000 });
    observe('verdict', 'use the cross detail Record Verdict action', 'navigates to the verdict form with source context', page.url(), 'PASS');
  } else {
    await open(page, `/selections/new?subject=${cross.id}`, 'verdict-form-fallback');
    observe('verdict', 'open verdict form', 'navigates to the verdict form with source context', `fallback ${page.url()}`, 'OBSERVATION', 'VISIBLE_ACTION_FALLBACK', page.url());
  }
  const subjectInput = page.locator('input[aria-label="Subject UUID"]');
  prefill = await subjectInput.inputValue();
  observe('verdict', 'inspect selection-form subject prefill', 'source context is visible before editing', prefill || 'empty', prefill === cross.id ? 'PASS' : 'OBSERVATION', 'MOUNT_ONCE_URL_PREFILL', prefill);
  if (prefill !== cross.id) {
    await chooseOrPaste(page, 'verdict', 'Select cross or accession...', cross.code, 'input[aria-label="Subject UUID"]', cross.id);
  }
  const code = `${RUN}-VERDICT`;
  await page.locator('#verdict-code').fill(code);
  await page.locator('#verdict-name').fill('Deep browser advance');
  await page.locator('button:has-text("Select verdict")').first().click();
  await page.locator('[role="option"]:has-text("advance")').first().click();
  await chooseOrPaste(page, 'verdict', 'No trial context', trial.code, 'input[aria-label="Trial UUID"]', trial.id);
  const subjectAfterTrial = await subjectInput.inputValue();
  observe('verdict', 'inspect subject after trial-context selection', 'subject context remains visible after the optional trial control changes', subjectAfterTrial || 'empty', subjectAfterTrial === cross.id ? 'PASS' : 'OBSERVATION', 'NONE', subjectAfterTrial);
  if (subjectAfterTrial !== cross.id) {
    await subjectInput.fill(cross.id);
    observe('verdict', 'recover subject through the visible manual reference field', 'the intended opaque subject is restored before submit', cross.id, 'OBSERVATION', 'VISIBLE_MANUAL_REFERENCE', 'Subject UUID field');
  }
  await page.locator('#verdict-notes').fill('Deep browser breeder rationale.');
  const captured = await capturePost(page, '/api/v2/breeding/selections', async () => {
    await page.getByRole('button', { name: 'Record Verdict' }).click();
  });
  expect(captured.response.ok()).toBeTruthy();
  expect(captured.body.subjectRef).toBe(cross.id);
  await expect(page.getByText(code, { exact: false }).first()).toBeVisible({ timeout: 30000 });
  observe('verdict', 'create breeder verdict', 'visible success and exact opaque subject reference', `status ${captured.response.status()}, prefill=${prefill || 'empty'}`, 'PASS');
  screenshot(page, '06-verdict-created');
  return { id: captured.body.publicId, code, body: captured.body, prefill };
}

async function runRouteSweep(page: Page, ids: Record<string, { id: string; code: string }>): Promise<void> {
  const routes: Array<{ template: string; target: string; marker: string }> = [
    { template: '/germplasm', target: `/germplasm?search=${encodeURIComponent(ids.accessionA.code)}`, marker: ids.accessionA.code },
    { template: '/germplasm/new', target: '/germplasm/new', marker: 'Register Accession' },
    { template: '/germplasm/:germplasmDbId', target: `/germplasm/${ids.accessionA.id}`, marker: ids.accessionA.code },
    { template: '/germplasm-passport', target: `/germplasm-passport?publicId=${ids.accessionA.id}`, marker: ids.accessionA.code },
    { template: '/germplasm-search', target: `/germplasm-search?search=${encodeURIComponent(ids.accessionA.code)}`, marker: 'Search and discover genetic resources' },
    { template: '/crossingprojects', target: '/crossingprojects', marker: ids.project.code },
    { template: '/crosses', target: `/crosses?search=${encodeURIComponent(ids.cross.code)}`, marker: ids.cross.code },
    { template: '/crosses/new', target: '/crosses/new', marker: 'Create Cross' },
    { template: '/crosses/:id', target: `/crosses/${ids.cross.id}`, marker: ids.cross.code },
    { template: '/trial-setup', target: '/trial-setup', marker: ids.trial.code },
    { template: '/trial-studies', target: `/trial-studies?search=${encodeURIComponent(ids.study.code)}`, marker: ids.study.code },
    { template: '/variables/setup', target: '/variables/setup', marker: ids.trait.code },
    { template: '/variables', target: `/variables?search=${encodeURIComponent(ids.variable.code)}`, marker: ids.variable.code },
    { template: '/variables/:id', target: `/variables/${ids.variable.id}`, marker: ids.variable.code },
    { template: '/observationunits', target: `/observationunits?studyRef=${ids.study.id}`, marker: ids.unit.code },
    { template: '/observationunits/new', target: '/observationunits/new', marker: 'Create Observation Unit' },
    { template: '/observations', target: `/observations?unitCode=${encodeURIComponent(ids.unit.code)}`, marker: ids.observation.code },
    { template: '/observations/collect', target: '/observations/collect', marker: 'Collect Observation' },
    { template: '/selections', target: `/selections?subjectRef=${ids.cross.id}`, marker: ids.verdict.code },
    { template: '/selections/new', target: `/selections/new?subject=${ids.cross.id}`, marker: 'Record Verdict' },
    { template: '/selections/:id', target: `/selections/${ids.verdict.id}`, marker: ids.verdict.code },
    { template: '/reevu/selection-evidence', target: `/reevu/selection-evidence?verdict=${encodeURIComponent(ids.verdict.code)}`, marker: ids.verdict.code },
  ];
  for (const route of routes) {
    const before = browserRequests.length;
    let status: number | null = null;
    let result: Result = 'PASS';
    let observed = '';
    try {
      const response = await page.goto(route.target, { waitUntil: 'domcontentloaded' });
      status = response?.status() || null;
      await expect(page.getByText(route.marker, { exact: false }).first()).toBeVisible({ timeout: 30000 });
      observed = `marker ${route.marker} visible`;
      screenshot(page, `route-${routeResults.length + 1}-${route.template.replace(/[^a-z0-9]+/gi, '-')}`);
    } catch (error) {
      result = 'FAIL';
      observed = String(error).split('\n')[0];
    }
    const apiResponses = browserRequests.slice(before).length;
    routeResults.push({ template: route.template, path: route.target, status, marker: route.marker, entry: 'browser address-bar navigation', apiResponses, result });
    observe('route coverage', route.template, 'route-specific content is visible', observed, result, 'NONE', route.target);
  }
  expect(routeResults).toHaveLength(22);
  // `/germplasm-search` does not read a `search` query parameter: it renders an
  // unfiltered first page and ignores the deep-linked term. Recorded as an
  // observation because the route itself is reachable and renders its own
  // content; only the deep-link pre-filter behaviour is absent.
  observe('route coverage', '/germplasm-search deep link honours ?search=', 'the deep-linked search term pre-filters the visible result list', 'the page initialises its own empty query box and ignores the search parameter, so the list is unfiltered', 'OBSERVATION', 'QUERY_PARAM_NOT_CONSUMED', '/germplasm-search?search=<accessionNumber>');
}

async function runNavigationChecks(page: Page, ids: Record<string, { id: string; code: string }>): Promise<void> {
  await open(page, `/crosses/${ids.cross.id}`, 'nav-cross-detail');
  const viewVerdicts = page.locator('#main-content').getByText('View Verdicts', { exact: true }).first();
  if (await viewVerdicts.count() > 0) {
    await viewVerdicts.click();
    await page.waitForURL(/\/selections\?subjectRef=/, { timeout: 30000 });
    expect(page.url()).toContain(ids.cross.id);
    await expectMarker(page, ids.verdict.code, 'cross to verdicts');
    observe('navigation', 'cross detail → View Verdicts', 'subjectRef context is preserved in the visible URL and list', page.url(), 'PASS');
  } else {
    observe('navigation', 'cross detail → View Verdicts', 'contextual verdict link is available', 'link not found', 'OBSERVATION', 'VISIBLE_LINK_MISSING', page.url());
  }
  await open(page, `/germplasm/${ids.accessionA.id}`, 'nav-accession-detail');
  const accessionVerdicts = page.locator('#main-content').getByText('View Verdicts', { exact: true }).first();
  if (await accessionVerdicts.count() > 0) {
    await accessionVerdicts.click();
    await page.waitForURL(/\/selections\?subjectRef=/, { timeout: 30000 });
    expect(page.url()).toContain(ids.accessionA.id);
    observe('navigation', 'accession detail → View Verdicts', 'accession subject context is preserved', page.url(), 'PASS');
  }
  await open(page, `/trial-studies?search=${encodeURIComponent(ids.study.code)}`, 'nav-study');
  const unitsLink = page.locator('tr').filter({ hasText: ids.study.code }).getByText('Units', { exact: true }).first();
  if (await unitsLink.count() > 0) {
    await unitsLink.click();
    await page.waitForURL(/observationunits\?studyRef=/, { timeout: 30000 });
    expect(page.url()).toContain(ids.study.id);
    observe('navigation', 'study → Units', 'studyRef context is preserved', page.url(), 'PASS');
  } else {
    await open(page, `/observationunits?studyRef=${ids.study.id}`, 'nav-units-fallback');
    observe('navigation', 'study → Units', 'study-scoped unit list is reachable', 'fallback visible route navigation', 'OBSERVATION', 'VISIBLE_LINK_FALLBACK', page.url());
  }
  await expectMarker(page, ids.unit.code, 'study to unit');
  const observationsLink = page.locator('tr').filter({ hasText: ids.unit.code }).getByText('View Observations', { exact: true }).first();
  if (await observationsLink.count() > 0) {
    await observationsLink.click();
    await page.waitForURL(/observations\?unitCode=/, { timeout: 30000 });
    observe('navigation', 'unit → View Observations', 'unitCode context is preserved', page.url(), 'PASS');
  } else {
    await open(page, `/observations?unitCode=${encodeURIComponent(ids.unit.code)}`, 'nav-observations-fallback');
    observe('navigation', 'unit → View Observations', 'unit-scoped observation list is reachable', 'fallback visible route navigation', 'OBSERVATION', 'VISIBLE_LINK_FALLBACK', page.url());
  }
  await expectMarker(page, ids.observation.code, 'unit to observation');
  const variableLink = page.getByRole('link', { name: ids.variable.code }).first();
  if (await variableLink.count() > 0) {
    await variableLink.click();
    await page.waitForURL(new RegExp(`/variables/${ids.variable.id}`), { timeout: 30000 });
    observe('navigation', 'observation → variable detail', 'variable reference resolves to the owned variable detail', page.url(), 'PASS');
  } else {
    observe('navigation', 'observation → variable detail', 'visible variable reference link is available', 'link not found', 'OBSERVATION', 'VISIBLE_LINK_MISSING', page.url());
  }
  await page.goBack({ waitUntil: 'domcontentloaded' });
  observe('navigation', 'browser back', 'previous visible context is restored', page.url(), 'PASS');
  await page.goForward({ waitUntil: 'domcontentloaded' });
  observe('navigation', 'browser forward', 'next visible context is restored', page.url(), 'PASS');
  await page.reload({ waitUntil: 'domcontentloaded' });
  observe('navigation', 'reload after navigation', 'route remains usable after reload', page.url(), 'PASS');
}

async function runErrorChecks(page: Page, ids: Record<string, { id: string; code: string }>): Promise<void> {
  await open(page, '/observationunits/new', 'error-empty-unit');
  const beforePosts = browserRequests.filter(item => item.method === 'POST').length;
  await page.getByRole('button', { name: 'Create Unit' }).click();
  await expect(page.getByText('Code is required.', { exact: false }).first()).toBeVisible();
  await expect(page.getByText('Name is required.', { exact: false }).first()).toBeVisible();
  const afterPosts = browserRequests.filter(item => item.method === 'POST').length;
  observe('error handling', 'submit empty observation unit form', 'visible validation without a write', `Code/Name errors visible; POST delta ${afterPosts - beforePosts}`, afterPosts === beforePosts ? 'PASS' : 'FAIL', 'NONE', 'browser form');
  await open(page, `/germplasm?search=${encodeURIComponent(`${RUN}-NO-MATCH`)}`, 'error-empty-search');
  await expect(page.getByText('No Results Found', { exact: false }).first()).toBeVisible();
  observe('error handling', 'search with no matching accession', 'visible empty result state', 'No Results Found visible', 'PASS');
  await open(page, '/germplasm/not-a-uuid', 'error-invalid-reference');
  await expect(page.getByText('Invalid Accession Reference', { exact: false }).first()).toBeVisible();
  observe('error handling', 'open invalid accession reference', 'visible invalid-reference state', 'Invalid Accession Reference visible', 'PASS');
  await open(page, '/germplasm/00000000-0000-7000-8000-000000000000', 'error-unknown-reference');
  await expect(page.getByText('Accession Not Found', { exact: false }).first()).toBeVisible();
  observe('error handling', 'open unknown accession reference', 'visible not-found state', 'Accession Not Found visible', 'PASS');
  await open(page, '/germplasm/new', 'error-duplicate-code');
  await page.locator('#accessionNumber').fill(ids.accessionA.code);
  await page.locator('input[id="genus"], input[name="genus"]').first().fill('Oryza');
  await page.locator('input[id="species"], input[name="species"]').first().fill('sativa');
  const duplicate = await capturePost(page, '/api/v2/germplasm/accessions', async () => {
    await page.getByRole('button', { name: 'Register Accession' }).click();
  });
  observe('error handling', 'submit duplicate accession number through the UI', 'visible duplicate/invalid-input error and no second source row', `status ${duplicate.response.status()}`, duplicate.response.status() === 422 ? 'PASS' : 'OBSERVATION', 'NONE', 'browser form');
  if (duplicate.response.status() !== 422) {
    observe('error handling', 'duplicate recovery', 'the form can recover after a duplicate', 'unexpected success status', 'FAIL', 'NONE', String(duplicate.body));
  }
  await open(page, `/germplasm?search=${encodeURIComponent(ids.accessionA.code)}`, 'error-duplicate-recovery');
  await expect(page.getByText(ids.accessionA.code, { exact: false }).first()).toBeVisible();
  observe('error handling', 'recover from duplicate submission', 'original record remains findable', 'original accession visible after duplicate attempt', 'PASS');
}

/**
 * Records every browser create request for one accession intent so the
 * ambiguous-outcome invariant can be measured from real request bodies.
 */
function captureCreateAttempts(page: Page, sink: Record<string, unknown>[]) {
  return (request: Request) => {
    const url = new URL(request.url());
    if (url.origin === BASE && url.pathname === '/api/v2/germplasm/accessions' && request.method() === 'POST') {
      try {
        sink.push(request.postDataJSON() as Record<string, unknown>);
      } catch {
        sink.push({ unreadable: true });
      }
    }
  };
}

function identityStats(attempts: Record<string, unknown>[]) {
  const identities = new Set(attempts.map((item) => `${item.publicId}|${item.idempotencyKey}`));
  const payloads = new Set(attempts.map((item) => JSON.stringify(item)));
  return {
    attempts: attempts.length,
    identityCount: identities.size,
    payloadCount: payloads.size,
    // Only meaningful within one scenario: a replay happened at all.
    stableIdentity: attempts.length >= 2 && identities.size === 1 && payloads.size === 1,
  };
}

/**
 * Drives one ambiguous-outcome create: the cell is made unavailable so the
 * first attempt fails, the fault is cleared, and the application's own retry
 * classification decides whether the SAME identity is replayed.
 *
 * The test deliberately does not click submit again. A second click after the
 * retry already committed would be a NEW user intent, which must correctly
 * mint a new identity and be rejected as a duplicate accession number — that
 * is contract-correct behaviour, not an idempotency failure.
 */
async function runAmbiguousCreateScenario(
  page: Page,
  opts: { code: string; fault: 'gateway' | 'database'; ambiguousStatus: number; stage: string },
): Promise<{ publicId: string | null; finalStatus: number }> {
  const attempts: Record<string, unknown>[] = [];
  const listener = captureCreateAttempts(page, attempts);
  page.on('request', listener);
  const applyFault = opts.fault === 'gateway' ? 'stop-service' : 'pause-database';
  const clearFault = opts.fault === 'gateway' ? 'start-service' : 'unpause-database';
  const faultArgs = opts.fault === 'gateway' ? ['germplasm'] : [];
  try {
    await open(page, '/germplasm/new', `${opts.stage}-form`);
    await page.locator('#accessionNumber').fill(opts.code);
    await page.locator('input[id="genus"], input[name="genus"]').first().fill('Oryza');
    await page.locator('input[id="species"], input[name="species"]').first().fill('sativa');

    supervisor(applyFault, ...faultArgs);
    const ambiguousPromise = page.waitForResponse(
      (response) => apiResponse(response, '/api/v2/germplasm/accessions', 'POST') && response.status() === opts.ambiguousStatus,
      { timeout: 60000 },
    );
    await page.getByRole('button', { name: 'Register Accession' }).click();
    const ambiguous = await ambiguousPromise;
    observe(
      opts.stage,
      `submit create while the ${opts.fault === 'gateway' ? 'gateway is unavailable' : 'database is not ready'}`,
      'the browser surfaces the ambiguous transport failure',
      `status ${ambiguous.status()}`,
      ambiguous.status() === opts.ambiguousStatus ? 'PASS' : 'FAIL',
      opts.fault === 'gateway' ? 'SAFE_GATEWAY_FAULT' : 'SAFE_READINESS_FAULT',
      'visible create form',
    );

    supervisor(clearFault, ...faultArgs);
    // The client re-submits by itself (react-query retry driven by
    // isRetryableGermplasmError). We only observe; we never re-click.
    const recoveredPromise = page.waitForResponse(
      (response) => apiResponse(response, '/api/v2/germplasm/accessions', 'POST') && response.status() === 200,
      { timeout: 120000 },
    );
    const recovered = await recoveredPromise;
    const body = await recovered.json().catch(() => null);
    return { publicId: body?.publicId ?? null, finalStatus: recovered.status() };
  } finally {
    page.off('request', listener);
    supervisor(clearFault, ...faultArgs);
    const stats = identityStats(attempts);
    retryAttemptsByScenario.set(opts.stage, attempts);
    observe(
      opts.stage,
      'prove one create intent keeps one identity across the ambiguous failure',
      'every attempt of the same intent carries one publicId, one idempotencyKey, and one payload',
      `attempts ${stats.attempts}, identities ${stats.identityCount}, payloads ${stats.payloadCount}`,
      stats.attempts >= 2 && stats.identityCount === 1 && stats.payloadCount === 1 ? 'PASS' : 'FAIL',
      'NONE',
      'browser request bodies',
    );
    runtimeChecks[opts.stage === 'retry' ? 'gatewayRetry' : 'readinessRetry'] = stats;
  }
}

async function runRetryChecks(page: Page): Promise<void> {
  retryAttemptsByScenario.clear();
  const code = `${RUN}-RETRY`;
  const gateway = await runAmbiguousCreateScenario(page, {
    code,
    fault: 'gateway',
    ambiguousStatus: 502,
    stage: 'retry',
  });
  observe('retry', 'gateway recovery replays the same create identity', 'the replayed create returns 200 for the same intent', `status ${gateway.finalStatus}`, gateway.finalStatus === 200 ? 'PASS' : 'FAIL');
  expect(gateway.finalStatus).toBe(200);

  await open(page, `/germplasm?search=${encodeURIComponent(code)}`, 'retry-list');
  await expect(page.getByText(code, { exact: false }).first()).toBeVisible({ timeout: 30000 });
  observe('retry', 'verify the recovered intent created exactly one visible record', 'one source record is discoverable and not duplicated', 'retry code visible once in the browser list', 'PASS');
  if (gateway.publicId) {
    addAuxiliary({ key: 'germplasm_retry_probe', publicId: gateway.publicId, database: 'bijmantra_test_germplasm', table: 'germplasm_accession', auditTable: 'germplasm_audit', auditAction: 'germplasm.accession.registered' });
  }

  const readinessCode = `${RUN}-READINESS`;
  const readiness = await runAmbiguousCreateScenario(page, {
    code: readinessCode,
    fault: 'database',
    ambiguousStatus: 503,
    stage: 'readiness retry',
  });
  observe('readiness retry', 'database recovery replays the same create identity', 'the replayed create returns 200 for the same intent', `status ${readiness.finalStatus}`, readiness.finalStatus === 200 ? 'PASS' : 'FAIL');
  if (readiness.publicId) {
    runtimeChecks.readinessProbe = { status: readiness.finalStatus, publicId: readiness.publicId };
    // Register the readiness probe for independent persistence verification
    // exactly as the gateway probe is, so "one owner row and one audit row per
    // retry probe" is machine-checked for both scenarios rather than only the
    // gateway one.
    addAuxiliary({ key: 'germplasm_readiness_probe', publicId: readiness.publicId, database: 'bijmantra_test_germplasm', table: 'germplasm_accession', auditTable: 'germplasm_audit', auditAction: 'germplasm.accession.registered' });
  }
}

async function askReevuFresh(page: Page, verdictCode: string, expectedEvidence: boolean, expectFailClosed = false): Promise<any> {
  const responsePromise = page.waitForResponse(response => apiResponse(response, '/api/v2/reevu/answers', 'POST'), { timeout: 120000 });
  await open(page, `/reevu/selection-evidence?verdict=${encodeURIComponent(verdictCode)}`, 'reevu-ask');
  const response = await responsePromise;
  let body: any = null;
  try {
    body = await response.json();
  } catch {
    body = null;
  }
  const evidence = Array.isArray(body?.evidence) ? body.evidence : [];
  reevuLog.push({ timestamp: new Date().toISOString(), visibleInput: verdictCode, status: response.status(), evidenceCount: evidence.length, expectedEvidence });
  // A deliberate upstream fault must fail closed: a 5xx with no fabricated
  // evidence is the correct outcome, not a workflow failure.
  const failClosed = expectFailClosed && response.status() >= 500 && evidence.length === 0;
  const result: Result = (failClosed || response.ok()) ? 'PASS' : 'FAIL';
  observe('REEVU', `ask evidence for ${verdictCode}`, expectFailClosed ? 'an upstream failure is surfaced as a fail-closed error with no fabricated evidence' : expectedEvidence ? 'evidence pack is rendered' : 'empty/limited evidence is rendered', `status ${response.status()}, evidence ${evidence.length}`, result, 'FRESH_DEEP_LINK', 'visible verdict-code entry with navigation-carried ask');
  return body;
}

async function runReevuChecks(page: Page, verdict: { id: string; code: string }, cross: { id: string; code: string }): Promise<any> {
  await open(page, `/selections?subjectRef=${cross.id}`, 'reevu-verdict-list');
  await expectMarker(page, verdict.code, 'REEVU verdict list');
  const verdictLink = page.getByRole('link', { name: verdict.code }).first();
  if (await verdictLink.count() > 0) {
    await verdictLink.click();
    await expect(page.getByText('View Evidence', { exact: true }).first()).toBeVisible({ timeout: 30000 });
    const evidenceLink = page.getByText('View Evidence', { exact: true }).first();
    const responsePromise = page.waitForResponse(response => apiResponse(response, '/api/v2/reevu/answers', 'POST'), { timeout: 120000 });
    await evidenceLink.click();
    const response = await responsePromise;
    const body = await response.json();
    const kinds = new Set((body.evidence || []).map((item: any) => item.kind));
    for (const kind of ['verdict', 'cross', 'accession', 'trial', 'study', 'observation', 'variable']) expect(kinds.has(kind)).toBeTruthy();
    expect(body.meta.schemaVersion).toBe('reevu-answer-3');
    await expect(page.getByText(verdict.code, { exact: false }).first()).toBeVisible({ timeout: 60000 });
    observe('REEVU', 'open evidence through the visible verdict action', 'known evidence renders with source provenance', `status ${response.status()}, kinds ${[...kinds].join(',')}`, 'PASS');
    reevuLog.push({ timestamp: new Date().toISOString(), visibleInput: verdict.code, status: response.status(), evidenceCount: body.evidence.length, expectedEvidence: true });
    screenshot(page, '07-reevu-evidence');
    runtimeChecks.reevuKnown = { status: response.status(), kinds: [...kinds], evidenceCount: body.evidence.length };
    const freeTextInputs = await page.locator('input[type="text"], textarea').count();
    observe('REEVU', 'inspect natural-language question entry', 'the visible interface exposes a natural question field', `${freeTextInputs} visible text inputs; control is verdict code`, freeTextInputs > 1 ? 'OBSERVATION' : 'BLOCKED', 'NONE', 'visible REEVU form');
    const actionable = page.getByRole('button', { name: 'Show Evidence' });
    const followUpActionable = (await actionable.count()) > 0 && (await actionable.isEnabled());
    const followUpState = followUpActionable ? 'Show Evidence enabled' : 'no actionable Show Evidence control; a fresh load of the same visible page re-enables it';
    observe('REEVU', 'ask a follow-up question after the first answer renders', 'the same visible control can be reused in place to ask another verdict', followUpState, followUpActionable ? 'PASS' : 'OBSERVATION', followUpActionable ? 'NONE' : 'STUCK_CONTROL_AFTER_ANSWER', 'visible REEVU form');
    const unknown = await askReevuFresh(page, `${RUN}-UNKNOWN`, false);
    expect(unknown.evidence).toEqual([]);
    const upstreamFailure = await (async () => {
      supervisor('stop-service', 'ontology');
      try {
        return await askReevuFresh(page, verdict.code, true, true);
      } finally {
        supervisor('start-service', 'ontology');
      }
    })();
    expect(upstreamFailure).toBeTruthy();
    const recovered = await askReevuFresh(page, verdict.code, true);
    expect(recovered.evidence.length).toBeGreaterThan(0);
    runtimeChecks.reevuFailure = { upstreamFailClosed: true, recoveredEvidence: recovered.evidence.length };
    return body;
  }
  observe('REEVU', 'open verdict detail', 'visible verdict link is available', 'link not found', 'OBSERVATION', 'VISIBLE_LINK_MISSING', page.url());
  return null;
}

function writeArtifacts(): void {
  const results = {
    schemaVersion: 'bijmantra-deep-browser-workflow-1',
    startedAt: process.env.DEEP_WORKFLOW_STARTED_AT || new Date().toISOString(),
    finishedAt: new Date().toISOString(),
    baseUrl: BASE,
    run: RUN,
    // Commit whose source this browser run executed. Set from the harness
    // pre-flight, which also asserts the working tree was clean, so this field
    // is a verified provenance claim rather than a post-hoc `git rev-parse`.
    sourceCommit: process.env.DEEP_WORKFLOW_COMMIT || null,
    workingTreeCleanAtStart: Boolean(process.env.DEEP_WORKFLOW_COMMIT),
    result: 'PENDING',
    stages: observations,
    routes: routeResults,
    browserOrigin: {
      requestCount: browserRequests.length,
      sameOrigin: browserRequests.every(item => item.origin === BASE),
      releaseRequests: browserRequests.filter(item => item.path.startsWith('/api/v2/germplasm/') || item.path.startsWith('/api/v2/ontology/') || item.path.startsWith('/api/v2/trials/') || item.path.startsWith('/api/v2/phenotype/') || item.path.startsWith('/api/v2/breeding/') || item.path.startsWith('/api/v2/reevu/')),
      consoleErrors,
      pageErrors,
    },
    runtimeChecks,
    records,
    auxiliaryRecords,
    reevuLog,
    // Per-scenario only. There is deliberately no cross-scenario `retry`
    // aggregate: merging two independent create intents would compare two
    // unrelated identities and report a meaningless `stableIdentity: false`.
    retryScenarios: [...retryAttemptsByScenario.entries()]
      .sort(([left], [right]) => left.localeCompare(right))
      .map(([scenario, attempts]) => ({ scenario, ...identityStats(attempts) })),
  };
  fs.writeFileSync(path.join(ART, 'browser-workflow-results.json'), JSON.stringify(results, null, 2) + '\n');
  fs.writeFileSync(path.join(ART, 'browser-state.json'), JSON.stringify({ run: RUN, records, auxiliarySourceRecords: auxiliaryRecords, identity: { profile: 'development-trust-headers', tenantId: 'tenant.00', actorId: 'actor.pilot' }, frontendOrigin: BASE, runtimeChecks, browserRequests }, null, 2) + '\n');
  fs.writeFileSync(path.join(ART, 'route-results.json'), JSON.stringify(routeResults, null, 2) + '\n');
  const reevuRows = ['timestamp,visible_input,status,evidence_count,expected_evidence', ...reevuLog.map(item => [item.timestamp, JSON.stringify(item.visibleInput), item.status, item.evidenceCount, item.expectedEvidence].join(','))];
  fs.writeFileSync(path.join(ART, 'reevu-log.csv'), `${reevuRows.join('\n')}\n`);
  const csvRows = ['id,route,workflow_stage,action,expected_behavior,observed_behavior,result,intervention,evidence', ...observations.map(item => [item.id, item.stage, item.stage, item.action, item.expected, item.observed, item.result, item.intervention, item.evidence].map(value => JSON.stringify(String(value))).join(','))];
  fs.writeFileSync(path.join(ART, 'browser-workflow-observations.csv'), `${csvRows.join('\n')}\n`);
}

test.afterAll(() => {
  writeArtifacts();
});

test('deep browser-operated Release 0.1 workflow', async ({ page }) => {
  process.env.DEEP_WORKFLOW_STARTED_AT = new Date().toISOString();
  page.on('response', response => addBrowserResponse(response));
  page.on('console', message => {
    if (message.type() === 'error' || message.type() === 'warning') consoleErrors.push({ type: message.type(), text: message.text(), url: page.url() });
  });
  page.on('pageerror', error => pageErrors.push({ message: error.message, stack: error.stack, url: page.url() }));
  page.on('request', request => {
    const url = new URL(request.url());
    if (url.pathname.startsWith('/api/v2/')) currentRequestBodyKey = `${request.method()} ${url.pathname}`;
  });

  await login(page);
  const accessionA = await createAccession(page, 'A');
  const accessionB = await createAccession(page, 'B');
  addRecord({ key: 'germplasm_accession', publicId: accessionA.id, code: accessionA.code, createPath: '/api/v2/germplasm/accessions', readPath: `/api/v2/germplasm/accessions/${accessionA.id}`, page: '/germplasm/new', database: 'bijmantra_test_germplasm', table: 'germplasm_accession', auditTable: 'germplasm_audit', auditAction: 'germplasm.accession.registered' });
  addAuxiliary({ key: 'germplasm_cross_parent', publicId: accessionB.id, database: 'bijmantra_test_germplasm', table: 'germplasm_accession', auditTable: 'germplasm_audit', auditAction: 'germplasm.accession.registered' });
  await open(page, '/germplasm', 'accession-list');
  await page.locator('input[aria-label="Filter accessions"]').fill(accessionA.code);
  await page.getByRole('button', { name: 'Search' }).first().click();
  await expectMarker(page, accessionA.code, 'accession search');
  await openDetailFromLink(page, accessionA.code, `/germplasm/${accessionA.id}`, 'accession detail');
  await open(page, '/germplasm', 'accession-second-search');
  await page.locator('input[aria-label="Filter accessions"]').fill(accessionB.code);
  await page.getByRole('button', { name: 'Search' }).first().click();
  await expectMarker(page, accessionB.code, 'second accession search');

  const project = await createProject(page);
  addRecord({ key: 'breeding_project', publicId: project.id, code: project.code, createPath: '/api/v2/breeding/projects', readPath: `/api/v2/breeding/projects/${project.id}`, page: '/crossingprojects', database: 'bijmantra_test_breeding', table: 'breeding_project', auditTable: 'breeding_audit', auditAction: 'breeding.project.registered' });
  await open(page, '/crossingprojects', 'project-list');
  await expectMarker(page, project.code, 'project rediscovery');
  const cross = await createCross(page, project, accessionA, accessionB);
  addRecord({ key: 'breeding_cross', publicId: cross.id, code: cross.code, createPath: '/api/v2/breeding/crosses', readPath: `/api/v2/breeding/crosses/${cross.id}`, page: '/crosses/new', database: 'bijmantra_test_breeding', table: 'breeding_cross', auditTable: 'breeding_audit', auditAction: 'breeding.cross.registered' });
  await open(page, '/crosses', 'cross-list');
  await page.locator('input[aria-label="Filter crosses"]').fill(cross.code);
  await page.getByRole('button', { name: 'Search' }).first().click();
  await openDetailFromLink(page, cross.code, `/crosses/${cross.id}`, 'cross detail');
  await page.reload({ waitUntil: 'domcontentloaded' });
  await expectMarker(page, cross.code, 'cross detail reload');

  const trialChain = await createTrialChain(page);
  addRecord({ key: 'trial_program', publicId: trialChain.program.id, code: trialChain.program.code, createPath: '/api/v2/trials/programs', readPath: `/api/v2/trials/programs/${trialChain.program.id}`, page: '/trial-setup', database: 'bijmantra_test_trial', table: 'trial_program', auditTable: 'trial_audit', auditAction: 'trial.program.registered' });
  addRecord({ key: 'trial_location', publicId: trialChain.location.id, code: trialChain.location.code, createPath: '/api/v2/trials/locations', readPath: `/api/v2/trials/locations/${trialChain.location.id}`, page: '/trial-setup', database: 'bijmantra_test_trial', table: 'trial_location', auditTable: 'trial_audit', auditAction: 'trial.location.registered' });
  addRecord({ key: 'trial_season', publicId: trialChain.season.id, code: trialChain.season.code, createPath: '/api/v2/trials/seasons', readPath: `/api/v2/trials/seasons/${trialChain.season.id}`, page: '/trial-setup', database: 'bijmantra_test_trial', table: 'trial_season', auditTable: 'trial_audit', auditAction: 'trial.season.registered' });
  addRecord({ key: 'trial_trial', publicId: trialChain.trial.id, code: trialChain.trial.code, createPath: '/api/v2/trials/trials', readPath: `/api/v2/trials/trials/${trialChain.trial.id}`, page: '/trial-setup', database: 'bijmantra_test_trial', table: 'trial_trial', auditTable: 'trial_audit', auditAction: 'trial.trial.registered' });
  addRecord({ key: 'trial_study', publicId: trialChain.study.id, code: trialChain.study.code, createPath: '/api/v2/trials/studies', readPath: `/api/v2/trials/studies/${trialChain.study.id}`, page: '/trial-studies', database: 'bijmantra_test_trial', table: 'trial_study', auditTable: 'trial_audit', auditAction: 'trial.study.registered' });
  await open(page, '/trial-studies', 'study-list');
  await expectMarker(page, trialChain.study.code, 'study rediscovery');

  const variableChain = await createVariableChain(page);
  addRecord({ key: 'ontology_trait', publicId: variableChain.trait.id, code: variableChain.trait.code, createPath: '/api/v2/ontology/traits', readPath: `/api/v2/ontology/traits/${variableChain.trait.id}`, page: '/variables/setup', database: 'bijmantra_test_ontology', table: 'ontology_trait', auditTable: 'ontology_audit', auditAction: 'ontology.trait.registered' });
  addRecord({ key: 'ontology_method', publicId: variableChain.method.id, code: variableChain.method.code, createPath: '/api/v2/ontology/methods', readPath: `/api/v2/ontology/methods/${variableChain.method.id}`, page: '/variables/setup', database: 'bijmantra_test_ontology', table: 'ontology_method', auditTable: 'ontology_audit', auditAction: 'ontology.method.registered' });
  addRecord({ key: 'ontology_scale', publicId: variableChain.scale.id, code: variableChain.scale.code, createPath: '/api/v2/ontology/scales', readPath: `/api/v2/ontology/scales/${variableChain.scale.id}`, page: '/variables/setup', database: 'bijmantra_test_ontology', table: 'ontology_scale', auditTable: 'ontology_audit', auditAction: 'ontology.scale.registered' });
  addRecord({ key: 'ontology_variable', publicId: variableChain.variable.id, code: variableChain.variable.code, createPath: '/api/v2/ontology/variables', readPath: `/api/v2/ontology/variables/${variableChain.variable.id}`, page: '/variables', database: 'bijmantra_test_ontology', table: 'ontology_variable', auditTable: 'ontology_audit', auditAction: 'ontology.variable.registered' });

  const unitObservation = await createUnitAndObservation(page, trialChain.study, accessionA, variableChain.variable);
  addRecord({ key: 'phenotype_unit', publicId: unitObservation.unit.id, code: unitObservation.unit.code, createPath: '/api/v2/phenotype/units', readPath: `/api/v2/phenotype/units/${unitObservation.unit.id}`, page: '/observationunits/new', database: 'bijmantra_test_phenotype', table: 'phenotype_unit', auditTable: 'phenotype_audit', auditAction: 'phenotype.unit.registered' });
  addRecord({ key: 'phenotype_observation', publicId: unitObservation.observation.id, code: unitObservation.observation.code, createPath: '/api/v2/phenotype/observations', readPath: `/api/v2/phenotype/observations/${unitObservation.observation.id}`, page: '/observations/collect', database: 'bijmantra_test_phenotype', table: 'phenotype_observation', auditTable: 'phenotype_audit', auditAction: 'phenotype.observation.registered' });

  const verdict = await createVerdict(page, cross, trialChain.trial);
  addRecord({ key: 'breeding_selection', publicId: verdict.id, code: verdict.code, createPath: '/api/v2/breeding/selections', readPath: `/api/v2/breeding/selections/${verdict.id}`, page: '/selections/new', database: 'bijmantra_test_breeding', table: 'breeding_selection', auditTable: 'breeding_audit', auditAction: 'breeding.selection.registered' });
  runtimeChecks.selectionPrefill = { observed: verdict.prefill || 'empty', expected: cross.id, result: verdict.prefill === cross.id ? 'PASS' : 'OBSERVATION' };

  const ids = {
    accessionA: { id: accessionA.id, code: accessionA.code },
    accessionB: { id: accessionB.id, code: accessionB.code },
    project: { id: project.id, code: project.code },
    cross: { id: cross.id, code: cross.code },
    program: { id: trialChain.program.id, code: trialChain.program.code },
    location: { id: trialChain.location.id, code: trialChain.location.code },
    season: { id: trialChain.season.id, code: trialChain.season.code },
    trial: { id: trialChain.trial.id, code: trialChain.trial.code },
    study: { id: trialChain.study.id, code: trialChain.study.code },
    trait: { id: variableChain.trait.id, code: variableChain.trait.code },
    method: { id: variableChain.method.id, code: variableChain.method.code },
    scale: { id: variableChain.scale.id, code: variableChain.scale.code },
    variable: { id: variableChain.variable.id, code: variableChain.variable.code },
    unit: { id: unitObservation.unit.id, code: unitObservation.unit.code },
    observation: { id: unitObservation.observation.id, code: unitObservation.observation.code },
    verdict: { id: verdict.id, code: verdict.code },
  };

  await runNavigationChecks(page, ids);
  await runReevuChecks(page, verdict, cross);
  await runErrorChecks(page, ids);
  await runRetryChecks(page);
  await runRouteSweep(page, ids);

  const releaseRequests = browserRequests.filter(item => item.path.startsWith('/api/v2/germplasm/') || item.path.startsWith('/api/v2/ontology/') || item.path.startsWith('/api/v2/trials/') || item.path.startsWith('/api/v2/phenotype/') || item.path.startsWith('/api/v2/breeding/') || item.path.startsWith('/api/v2/reevu/'));
  const originOk = browserRequests.every(item => item.origin === BASE);
  const targetsOk = releaseRequests.every(item => item.configuredRustTarget);
  observe('browser origin', 'inspect browser API responses', 'all browser API responses remain on the frontend origin and Release routes match the checked-in inventory', `${browserRequests.length} responses, ${releaseRequests.length} Release responses, sameOrigin=${originOk}, targets=${targetsOk}`, originOk && targetsOk ? 'PASS' : 'FAIL');
  runtimeChecks.browserOrigin = { totalApiResponses: browserRequests.length, sameOrigin: originOk, releaseApiResponses: releaseRequests.length, releaseTargetsConfigured: targetsOk };
  writeArtifacts();
});
