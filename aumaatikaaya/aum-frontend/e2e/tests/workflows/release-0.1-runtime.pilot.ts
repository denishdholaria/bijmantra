import { expect, request, test, type APIRequestContext, type Page, type Response } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import * as fs from 'node:fs';
import * as path from 'node:path';

const rustApiProxy = JSON.parse(fs.readFileSync(new URL('../../../src/shared/lib/api-proxy.json', import.meta.url), 'utf8')) as Array<{ context: string; target: string }>;

const ART = process.env.RELEASE_EVIDENCE_ARTIFACT_DIR || '/tmp/opencode/release-0.1-browser';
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
const RUN = `R01-${Date.now()}`;
const DEV_HEADERS = { 'x-tenant-id': 'tenant.00', 'x-actor-id': 'actor.pilot' };
const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i;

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

const records: RecordState[] = [];

function uuid7() {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  const now = BigInt(Date.now());
  bytes[0] = Number((now >> 40n) & 0xffn);
  bytes[1] = Number((now >> 32n) & 0xffn);
  bytes[2] = Number((now >> 24n) & 0xffn);
  bytes[3] = Number((now >> 16n) & 0xffn);
  bytes[4] = Number((now >> 8n) & 0xffn);
  bytes[5] = Number(now & 0xffn);
  bytes[6] = (bytes[6] & 0x0f) | 0x70;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, value => value.toString(16).padStart(2, '0')).join('');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

function supervisor(...args: string[]) {
  execFileSync('bash', [SUPERVISOR, ...args], { stdio: 'inherit' });
}

function matchesApiResponse(response: Response, pathname: string, method: string) {
  const url = new URL(response.url());
  return url.origin === BASE && url.pathname === pathname && response.request().method() === method;
}

async function login(page: Page) {
  await page.goto('/login', { waitUntil: 'domcontentloaded' });
  await page.locator('input[type="email"], input[name="email"]').first().fill(ADMIN_EMAIL!);
  await page.locator('input[type="password"]').first().fill(ADMIN_PASSWORD!);
  await page.locator('button[type="submit"], button:has-text("Login"), button:has-text("Sign in")').first().click();
  await page.waitForURL(/\/(gateway|dashboard)/, { timeout: 30000 });
}

async function selectOption(page: Page, triggerText: string, optionText: string) {
  await page.locator(`button:has-text("${triggerText}")`).first().click();
  const option = page.locator(`[role="option"]:has-text("${optionText}")`).first();
  await option.waitFor({ state: 'attached', timeout: 20000 });
  await option.evaluate((element: Element) => element.scrollIntoView({ block: 'center' }));
  await option.click();
}

async function capturePost(page: Page, path: string, action: () => Promise<void>) {
  const responsePromise = page.waitForResponse(
    response => matchesApiResponse(response, path, 'POST'),
    { timeout: 60000 },
  );
  await action();
  const response = await responsePromise;
  const body = await response.json();
  expect(response.ok(), `${path} returned ${response.status()}: ${JSON.stringify(body)}`).toBeTruthy();
  return { body, request: response.request().postDataJSON() as Record<string, unknown> };
}

function addRecord(record: RecordState) {
  records.push(record);
}

async function apiContext(extraHeaders: Record<string, string> = {}): Promise<APIRequestContext> {
  return request.newContext({ baseURL: BASE, extraHTTPHeaders: { ...DEV_HEADERS, ...extraHeaders } });
}

async function assertDeniedResponses(publicId: string) {
  const anonymous = await request.newContext({ baseURL: BASE });
  const missingRead = await anonymous.get(`/api/v2/germplasm/accessions/${publicId}`);
  expect(missingRead.status()).toBe(401);
  const missingWrite = await anonymous.post('/api/v2/germplasm/accessions', {
    data: {
      publicId: uuid7(),
      accessionNumber: `${RUN}-DENIED`,
      genus: 'Oryza',
      species: 'sativa',
      idempotencyKey: `${RUN}-denied`,
    },
  });
  expect(missingWrite.status()).toBe(401);
  const missing = { read: missingRead.status(), write: missingWrite.status() };
  await anonymous.dispose();

  const foreign = await apiContext({ 'x-tenant-id': 'tenant.99', 'x-actor-id': 'actor.foreign' });
  const foreignRead = await foreign.get(`/api/v2/germplasm/accessions/${publicId}`);
  expect(foreignRead.status()).toBe(403);
  const foreignWrite = await foreign.post('/api/v2/germplasm/accessions', {
    data: {
      publicId: uuid7(),
      accessionNumber: `${RUN}-FOREIGN`,
      genus: 'Oryza',
      species: 'sativa',
      idempotencyKey: `${RUN}-foreign`,
    },
  });
  expect(foreignWrite.status()).toBe(403);
  const foreignTenant = { read: foreignRead.status(), write: foreignWrite.status() };
  await foreign.dispose();

  const invalid = await request.newContext({
    baseURL: BASE,
    extraHTTPHeaders: { 'x-tenant-id': 'tenant.00' },
  });
  const invalidIdentity = await invalid.get(`/api/v2/germplasm/accessions/${publicId}`);
  expect(invalidIdentity.status()).toBe(401);
  await invalid.dispose();
  return { missing, foreignTenant, invalid: invalidIdentity.status() };
}

test('Plant Sciences Release 0.1 runtime spine', async ({ page }) => {
  fs.mkdirSync(ART, { recursive: true });
  const browserRequests: Array<Record<string, unknown>> = [];
  page.on('response', response => {
    const url = new URL(response.url());
    if (url.pathname.startsWith('/api/v2/')) {
      const proxyRule = (rustApiProxy as Array<{ context: string; target: string }>).find(rule => new RegExp(rule.context).test(`${url.pathname}${url.search}`));
      browserRequests.push({
        method: response.request().method(),
        origin: url.origin,
        path: `${url.pathname}${url.search}`,
        configuredRustTarget: proxyRule?.target || null,
        status: response.status(),
        requestId: response.headers()['x-request-id'] || null,
      });
    }
  });

  const runtimeChecks: Record<string, unknown> = {};

  await test.step('login and create two accessions through the UI', async () => {
    await login(page);
    for (const suffix of ['A', 'B']) {
      const code = `${RUN}-ACC-${suffix}`;
      await page.goto('/germplasm/new', { waitUntil: 'networkidle' });
      await page.locator('#accessionNumber').fill(code);
      await page.locator('input[id="genus"], input[name="genus"]').first().fill('Oryza');
      await page.locator('input[id="species"], input[name="species"]').first().fill('sativa');
      const result = await capturePost(page, '/api/v2/germplasm/accessions', async () => {
        await page.getByRole('button', { name: 'Register Accession' }).click();
      });
      expect(result.body.publicId).toMatch(UUID);
      await expect(page.getByRole('status')).toContainText(code);
      if (suffix === 'A') {
        addRecord({
          key: 'germplasm_accession',
          publicId: result.body.publicId,
          code,
          createPath: '/api/v2/germplasm/accessions',
          readPath: `/api/v2/germplasm/accessions/${result.body.publicId}`,
          page: '/germplasm/new',
          database: 'bijmantra_test_germplasm',
          table: 'germplasm_accession',
          auditTable: 'germplasm_audit',
          auditAction: 'germplasm.accession.registered',
        });
      }
      if (suffix === 'A') {
        fs.writeFileSync(path.join(ART, 'primary-accession.json'), JSON.stringify(result.body, null, 2));
      } else {
        fs.writeFileSync(path.join(ART, 'second-accession.json'), JSON.stringify(result.body, null, 2));
      }
    }
  });

  const primaryAccession = JSON.parse(fs.readFileSync(path.join(ART, 'primary-accession.json'), 'utf8'));
  const secondAccession = JSON.parse(fs.readFileSync(path.join(ART, 'second-accession.json'), 'utf8'));

  await test.step('create project and actual cross through the UI', async () => {
    await page.goto('/crossingprojects', { waitUntil: 'networkidle' });
    const code = `${RUN}-PRJ`;
    await page.locator('input[placeholder*="RABI-2024"]').first().fill(code);
    await page.locator('input[placeholder*="Rainfed Rice"]').first().fill('Release evidence project');
    const project = await capturePost(page, '/api/v2/breeding/projects', async () => {
      await page.getByRole('button', { name: 'Record Project' }).click();
    });
    addRecord({
      key: 'breeding_project',
      publicId: project.body.publicId,
      code,
      createPath: '/api/v2/breeding/projects',
      readPath: `/api/v2/breeding/projects/${project.body.publicId}`,
      page: '/crossingprojects',
      database: 'bijmantra_test_breeding',
      table: 'breeding_project',
      auditTable: 'breeding_audit',
      auditAction: 'breeding.project.registered',
    });

    await page.goto('/crosses/new', { waitUntil: 'networkidle' });
    const crossCode = `${RUN}-CROSS`;
    await page.locator('input[placeholder*="IR8xPETA"]').first().fill(crossCode);
    await page.locator('input[placeholder*="IR8 x Peta"]').first().fill('Release evidence cross');
    await selectOption(page, 'Select project', code);
    await selectOption(page, 'Select accession...', primaryAccession.accessionNumber);
    await page.locator('input[aria-label="Male Parent UUID"]').fill(secondAccession.publicId);
    await page.locator('input[placeholder*="biparental"]').first().fill('biparental');
    await page.locator('input[placeholder*="e.g., F1"]').first().fill('F1');
    const cross = await capturePost(page, '/api/v2/breeding/crosses', async () => {
      await page.getByRole('button', { name: 'Record Cross' }).click();
    });
    expect(cross.body.femaleParent).toBe(primaryAccession.publicId);
    expect(cross.body.maleParent).toBe(secondAccession.publicId);
    addRecord({
      key: 'breeding_cross',
      publicId: cross.body.publicId,
      code: crossCode,
      createPath: '/api/v2/breeding/crosses',
      readPath: `/api/v2/breeding/crosses/${cross.body.publicId}`,
      page: '/crosses/new',
      database: 'bijmantra_test_breeding',
      table: 'breeding_cross',
      auditTable: 'breeding_audit',
      auditAction: 'breeding.cross.registered',
    });
    fs.writeFileSync(path.join(ART, 'cross.json'), JSON.stringify(cross.body, null, 2));
  });

  const cross = JSON.parse(fs.readFileSync(path.join(ART, 'cross.json'), 'utf8'));

  await test.step('create the trial chain through the UI', async () => {
    await page.goto('/trial-setup', { waitUntil: 'networkidle' });
    const rows: Array<[string, string, string, string, string]> = [
      ['program', 'RABI-2024', 'Rainfed Rice Program', 'Record Program', 'trial_program'],
      ['location', 'HYD', 'Hyderabad Station', 'Record Location', 'trial_location'],
      ['season', 'K24', 'Kharif 2024', 'Record Season', 'trial_season'],
    ];
    for (const [key, codePrefix, name, button, table] of rows) {
      const code = `${RUN}-${key.toUpperCase()}`;
      await page.locator(`input[placeholder="${codePrefix}"]`).fill(code);
      await page.locator(`input[placeholder="${name}"]`).fill(`Release evidence ${key}`);
      if (key === 'season') await page.locator('input[placeholder="2024 (1900..2100)"]').fill('2026');
      const result = await capturePost(page, `/api/v2/trials/${key === 'program' ? 'programs' : `${key}s`}`, async () => {
        await page.getByRole('button', { name: button }).click();
      });
      addRecord({
        key: table,
        publicId: result.body.publicId,
        code,
        createPath: `/api/v2/trials/${key === 'program' ? 'programs' : `${key}s`}`,
        readPath: `/api/v2/trials/${key === 'program' ? 'programs' : `${key}s`}/${result.body.publicId}`,
        page: '/trial-setup',
        database: 'bijmantra_test_trial',
        table,
        auditTable: 'trial_audit',
        auditAction: `trial.${key}.registered`,
      });
    }
    const program = records.find(record => record.key === 'trial_program')!;
    const trialCode = `${RUN}-TRIAL`;
    await page.locator('input[placeholder="T24"]').fill(trialCode);
    await page.locator('input[placeholder="Drought trial 2024"]').fill('Release evidence trial');
    await selectOption(page, 'Select program', program.code);
    const trial = await capturePost(page, '/api/v2/trials/trials', async () => {
      await page.getByRole('button', { name: 'Record Trial' }).click();
    });
    addRecord({
      key: 'trial_trial',
      publicId: trial.body.publicId,
      code: trialCode,
      createPath: '/api/v2/trials/trials',
      readPath: `/api/v2/trials/trials/${trial.body.publicId}`,
      page: '/trial-setup',
      database: 'bijmantra_test_trial',
      table: 'trial_trial',
      auditTable: 'trial_audit',
      auditAction: 'trial.trial.registered',
    });

    await page.goto('/trial-studies', { waitUntil: 'networkidle' });
    const studyCode = `${RUN}-STUDY`;
    await page.locator('input[placeholder="ST24-HYD"]').fill(studyCode);
    await page.locator('input[placeholder="Hyderabad kharif study"]').fill('Release evidence study');
    await selectOption(page, 'Select trial', trialCode);
    const location = records.find(record => record.key === 'trial_location')!;
    const season = records.find(record => record.key === 'trial_season')!;
    await selectOption(page, 'Select location', location.code);
    await selectOption(page, 'Select season', season.code);
    const study = await capturePost(page, '/api/v2/trials/studies', async () => {
      await page.getByRole('button', { name: 'Record Study' }).click();
    });
    addRecord({
      key: 'trial_study',
      publicId: study.body.publicId,
      code: studyCode,
      createPath: '/api/v2/trials/studies',
      readPath: `/api/v2/trials/studies/${study.body.publicId}`,
      page: '/trial-studies',
      database: 'bijmantra_test_trial',
      table: 'trial_study',
      auditTable: 'trial_audit',
      auditAction: 'trial.study.registered',
    });
    fs.writeFileSync(path.join(ART, 'trial.json'), JSON.stringify(trial.body, null, 2));
    fs.writeFileSync(path.join(ART, 'study.json'), JSON.stringify(study.body, null, 2));
  });

  const trial = JSON.parse(fs.readFileSync(path.join(ART, 'trial.json'), 'utf8'));
  const study = JSON.parse(fs.readFileSync(path.join(ART, 'study.json'), 'utf8'));

  await test.step('create ontology, observation unit, and observation through the UI', async () => {
    await page.goto('/variables/setup', { waitUntil: 'networkidle' });
    const definitions: Array<[string, string, string, string, string, string]> = [
      ['trait', 'HT', 'Plant height', 'Morphological', 'Record Trait', 'ontology_trait'],
      ['method', 'RULER', 'Ruler measurement', 'Measurement', 'Record Method', 'ontology_method'],
      ['scale', 'CM', 'Centimeters', 'numeric', 'Record Scale', 'ontology_scale'],
    ];
    for (const [key, codeValue, name, classification, button, table] of definitions) {
      const code = `${RUN}-${key.toUpperCase()}`;
      await page.locator(`input[placeholder="${codeValue}"]`).fill(code);
      await page.locator(`input[placeholder="${name}"]`).fill(`Release evidence ${key}`);
      if (key === 'trait') await page.locator('input[placeholder="Morphological"]').fill(classification);
      if (key === 'method') await page.locator('input[placeholder="Measurement"]').fill(classification);
      if (key === 'scale') {
        await page.locator('button:has-text("Select datatype")').first().click();
        await page.locator('[role="option"]:has-text("numeric")').first().click();
        await page.locator('input[placeholder="cm (≤32)"]').fill('cm');
      }
      const result = await capturePost(page, `/api/v2/ontology/${key === 'trait' ? 'traits' : `${key}s`}`, async () => {
        await page.getByRole('button', { name: button }).click();
      });
      addRecord({
        key: table,
        publicId: result.body.publicId,
        code,
        createPath: `/api/v2/ontology/${key === 'trait' ? 'traits' : `${key}s`}`,
        readPath: `/api/v2/ontology/${key === 'trait' ? 'traits' : `${key}s`}/${result.body.publicId}`,
        page: '/variables/setup',
        database: 'bijmantra_test_ontology',
        table,
        auditTable: 'ontology_audit',
        auditAction: `ontology.${key}.registered`,
      });
    }

    await page.goto('/variables', { waitUntil: 'networkidle' });
    const variableCode = `${RUN}-VARIABLE`;
    await page.locator('input[placeholder="HT_RULER_CM"]').fill(variableCode);
    await page.locator('input[placeholder="Plant height by ruler in cm"]').fill('Release evidence variable');
    const trait = records.find(record => record.key === 'ontology_trait')!;
    const method = records.find(record => record.key === 'ontology_method')!;
    const scale = records.find(record => record.key === 'ontology_scale')!;
    await selectOption(page, 'Select trait', trait.code);
    await selectOption(page, 'Select method', method.code);
    await selectOption(page, 'Select scale', scale.code);
    const variable = await capturePost(page, '/api/v2/ontology/variables', async () => {
      await page.getByRole('button', { name: 'Record Variable' }).click();
    });
    addRecord({
      key: 'ontology_variable',
      publicId: variable.body.publicId,
      code: variableCode,
      createPath: '/api/v2/ontology/variables',
      readPath: `/api/v2/ontology/variables/${variable.body.publicId}`,
      page: '/variables',
      database: 'bijmantra_test_ontology',
      table: 'ontology_variable',
      auditTable: 'ontology_audit',
      auditAction: 'ontology.variable.registered',
    });

    await page.goto('/observationunits/new', { waitUntil: 'networkidle' });
    const unitCode = `${RUN}-UNIT`;
    await page.locator('#unit-code').fill(unitCode);
    await page.locator('#unit-name').fill('Release evidence plot');
    await page.locator('#unit-study').fill(study.publicId);
    await page.locator('#unit-germplasm').fill(primaryAccession.publicId);
    const unit = await capturePost(page, '/api/v2/phenotype/units', async () => {
      await page.getByRole('button', { name: 'Create Unit' }).click();
    });
    addRecord({
      key: 'phenotype_unit',
      publicId: unit.body.publicId,
      code: unitCode,
      createPath: '/api/v2/phenotype/units',
      readPath: `/api/v2/phenotype/units/${unit.body.publicId}`,
      page: '/observationunits/new',
      database: 'bijmantra_test_phenotype',
      table: 'phenotype_unit',
      auditTable: 'phenotype_audit',
      auditAction: 'phenotype.unit.registered',
    });

    await page.goto('/observations/collect', { waitUntil: 'networkidle' });
    const observationCode = `${RUN}-OBS`;
    await page.locator('#obs-code').fill(observationCode);
    await selectOption(page, 'Select variable — or paste UUID below', variableCode);
    await selectOption(page, 'Select unit — or paste UUID below', unitCode);
    await page.locator('#obs-value').fill('112.5');
    const observation = await capturePost(page, '/api/v2/phenotype/observations', async () => {
      await page.getByRole('button', { name: 'Record Observation' }).click();
    });
    expect(observation.body.value).toBe('112.5');
    addRecord({
      key: 'phenotype_observation',
      publicId: observation.body.publicId,
      code: observationCode,
      createPath: '/api/v2/phenotype/observations',
      readPath: `/api/v2/phenotype/observations/${observation.body.publicId}`,
      page: '/observations/collect',
      database: 'bijmantra_test_phenotype',
      table: 'phenotype_observation',
      auditTable: 'phenotype_audit',
      auditAction: 'phenotype.observation.registered',
    });
    fs.writeFileSync(path.join(ART, 'variable.json'), JSON.stringify(variable.body, null, 2));
    fs.writeFileSync(path.join(ART, 'unit.json'), JSON.stringify(unit.body, null, 2));
  });

  const variable = JSON.parse(fs.readFileSync(path.join(ART, 'variable.json'), 'utf8'));

  await test.step('create verdict with trial context and ask REEVU through the UI', async () => {
    const verdictCode = `${RUN}-VERDICT`;
    await page.goto('/selections/new', { waitUntil: 'networkidle' });
    await selectOption(page, 'Select cross or accession...', cross.code);
    await expect(page.locator('input[aria-label="Subject UUID"]')).toHaveValue(cross.publicId);
    await page.locator('input[aria-label="Trial UUID"]').fill(trial.publicId);
    await page.locator('#verdict-code').fill(verdictCode);
    await page.locator('#verdict-name').fill('Release evidence advance');
    await selectOption(page, 'Select verdict', 'advance');
    await page.locator('#verdict-notes').fill('Release runtime evidence verdict.');
    const verdict = await capturePost(page, '/api/v2/breeding/selections', async () => {
      await page.getByRole('button', { name: 'Record Verdict' }).click();
    });
    expect(verdict.body.trialRef).toBe(trial.publicId);
    addRecord({
      key: 'breeding_selection',
      publicId: verdict.body.publicId,
      code: verdictCode,
      createPath: '/api/v2/breeding/selections',
      readPath: `/api/v2/breeding/selections/${verdict.body.publicId}`,
      page: '/selections/new',
      database: 'bijmantra_test_breeding',
      table: 'breeding_selection',
      auditTable: 'breeding_audit',
      auditAction: 'breeding.selection.registered',
    });

    const responsePromise = page.waitForResponse(
      response => matchesApiResponse(response, '/api/v2/reevu/answers', 'POST'),
      { timeout: 120000 },
    );
    await page.goto(`/reevu/selection-evidence?verdict=${verdictCode}`, { waitUntil: 'domcontentloaded' });
    const response = await responsePromise;
    expect(response.ok()).toBeTruthy();
    const answer = await response.json();
    const kinds = new Set(answer.evidence.map((item: { kind: string }) => item.kind));
    for (const kind of ['verdict', 'cross', 'accession', 'trial', 'study', 'observation', 'variable']) {
      expect(kinds.has(kind), `missing ${kind}`).toBeTruthy();
    }
    expect(answer.evidence.every((item: { unresolved?: boolean }) => !item.unresolved)).toBeTruthy();
    expect(answer.meta.schemaVersion).toBe('reevu-answer-3');
    fs.writeFileSync(path.join(ART, 'reevu-before.json'), JSON.stringify(answer, null, 2));
    fs.writeFileSync(path.join(ART, 'verdict.json'), JSON.stringify(verdict.body, null, 2));
    fs.writeFileSync(path.join(ART, 'verdict-request.json'), JSON.stringify(verdict.request, null, 2));
  });

  await test.step('verify REEVU missing evidence and upstream failure behavior', async () => {
    const context = await apiContext();
    const unknown = await context.post('/api/v2/reevu/answers', {
      data: { question: `What evidence bears on selection verdict ${RUN}-UNKNOWN?` },
    });
    expect(unknown.status()).toBe(200);
    const unknownBody = await unknown.json();
    expect(unknownBody.evidence).toEqual([]);
    expect(unknownBody.answer).toContain(`no selection verdict with code ${RUN}-UNKNOWN`);

    const question = `What evidence bears on selection verdict ${RUN}-VERDICT?`;
    supervisor('stop-service', 'ontology');
    let unavailableStatus = 0;
    let unavailableCode = '';
    try {
      const unavailable = await context.post('/api/v2/reevu/answers', { data: { question } });
      unavailableStatus = unavailable.status();
      const unavailableBody = await unavailable.json();
      unavailableCode = unavailableBody.error?.code || '';
    } finally {
      supervisor('start-service', 'ontology');
    }
    expect(unavailableStatus).toBe(503);
    expect(unavailableCode).toBe('storage_unavailable');

    const recovered = await context.post('/api/v2/reevu/answers', { data: { question } });
    expect(recovered.status()).toBe(200);
    const recoveredBody = await recovered.json();
    expect(recoveredBody.evidence.length).toBeGreaterThan(0);
    await context.dispose();
    runtimeChecks.reevuFailure = {
      unknownVerdictStatus: unknown.status(),
      unknownVerdictEvidenceCount: unknownBody.evidence.length,
      upstreamFailureStatus: unavailableStatus,
      upstreamFailureCode: unavailableCode,
      recoveredStatus: recovered.status(),
      recoveredEvidenceCount: recoveredBody.evidence.length,
    };
  });

  await test.step('verify identity and exact replay/conflict at the frontend origin', async () => {
    runtimeChecks.identity = await assertDeniedResponses(primaryAccession.publicId);
    const verdict = JSON.parse(fs.readFileSync(path.join(ART, 'verdict.json'), 'utf8'));
    const originalBody = JSON.parse(fs.readFileSync(path.join(ART, 'verdict-request.json'), 'utf8'));
    const exactContext = await apiContext();
    const exact = await exactContext.post('/api/v2/breeding/selections', { data: originalBody });
    expect(exact.status()).toBe(200);
    const exactBody = await exact.json();
    expect(exactBody.publicId).toBe(verdict.publicId);
    expect(exactBody.replayed).toBe(true);
    const conflict = await exactContext.post('/api/v2/breeding/selections', {
      data: { ...originalBody, name: 'Conflicting payload' },
    });
    expect(conflict.status()).toBe(409);
    const conflictBody = await conflict.json();
    expect(conflictBody.error.code).toBe('idempotency_conflict');
    runtimeChecks.replay = {
      exactStatus: exact.status(),
      exactPublicId: exactBody.publicId,
      exactReplayed: exactBody.replayed,
      conflictStatus: conflict.status(),
      conflictCode: conflictBody.error.code,
    };
    await exactContext.dispose();
  });

  let retryRequest: Record<string, unknown> | null = null;
  await test.step('exercise client retry identity through transport and readiness failures', async () => {
    await page.goto('/germplasm/new', { waitUntil: 'networkidle' });
    const retryCode = `${RUN}-RETRY`;
    await page.locator('#accessionNumber').fill(retryCode);
    await page.locator('input[id="genus"], input[name="genus"]').first().fill('Oryza');
    await page.locator('input[id="species"], input[name="species"]').first().fill('sativa');
    const registerButton = page.getByRole('button', { name: 'Register Accession' });
    const retryAttempts: Array<Record<string, unknown>> = [];
    const collectRetryAttempt = (request: import('@playwright/test').Request) => {
      const url = new URL(request.url());
      if (url.pathname === '/api/v2/germplasm/accessions' && request.method() === 'POST') {
        retryAttempts.push(request.postDataJSON() as Record<string, unknown>);
      }
    };
    page.on('request', collectRetryAttempt);

    supervisor('stop-service', 'germplasm');
    const transportPromise = page.waitForResponse(
      response => matchesApiResponse(response, '/api/v2/germplasm/accessions', 'POST'),
      { timeout: 30000 },
    );
    await page.getByRole('button', { name: 'Register Accession' }).click();
    const transport = await transportPromise;
    expect(transport.status()).toBe(502);
    const transportBody = transport.request().postDataJSON() as Record<string, unknown>;
    await expect(registerButton).toBeEnabled({ timeout: 30000 });

    supervisor('start-service', 'germplasm');
    supervisor('pause-database');
    let readinessStatus = 0;
    try {
      const readinessPromise = page.waitForResponse(
        response => matchesApiResponse(response, '/api/v2/germplasm/accessions', 'POST'),
        { timeout: 30000 },
      );
      await page.getByRole('button', { name: 'Register Accession' }).click();
      const readiness = await readinessPromise;
      readinessStatus = readiness.status();
      expect(readinessStatus).toBe(503);
      const readinessBody = readiness.request().postDataJSON() as Record<string, unknown>;
      expect(readinessBody.publicId).toBe(transportBody.publicId);
      expect(readinessBody.idempotencyKey).toBe(transportBody.idempotencyKey);
      const recoveredPromise = page.waitForResponse(
        response => matchesApiResponse(response, '/api/v2/germplasm/accessions', 'POST'),
        { timeout: 60000 },
      );
      supervisor('unpause-database');
      const success = await recoveredPromise;
      expect(success.status()).toBe(200);
      const successBody = await success.json();
      retryRequest = success.request().postDataJSON() as Record<string, unknown>;
      expect(successBody.publicId).toBe(retryRequest.publicId);
      expect(successBody.accessionNumber).toBe(retryRequest.accessionNumber);
      expect(successBody.replayed).toBe(false);
      fs.writeFileSync(path.join(ART, 'retry-response.json'), JSON.stringify(successBody, null, 2));
      expect(retryRequest.publicId).toBe(transportBody.publicId);
      expect(retryRequest.idempotencyKey).toBe(transportBody.idempotencyKey);
      page.off('request', collectRetryAttempt);
      const identities = new Set(retryAttempts.map(attempt => `${attempt.publicId}|${attempt.idempotencyKey}`));
      const payloads = new Set(retryAttempts.map(attempt => JSON.stringify(attempt)));
      const stableAcrossAllAttempts = retryAttempts.length >= 3 && identities.size === 1 && payloads.size === 1;
      expect(stableAcrossAllAttempts).toBe(true);
      runtimeChecks.retryIdentity = {
        transportStatus: transport.status(),
        readinessStatus,
        successStatus: success.status(),
        publicId: retryRequest.publicId,
        idempotencyKey: retryRequest.idempotencyKey,
        attemptCount: retryAttempts.length,
        stableAcrossAllAttempts,
      };
    } finally {
      supervisor('unpause-database');
    }
    fs.writeFileSync(path.join(ART, 'retry-request.json'), JSON.stringify(retryRequest, null, 2));
  });

  await test.step('exercise an independent store-not-ready create intent for a persisted readiness probe', async () => {
    await page.goto('/germplasm/new', { waitUntil: 'networkidle' });
    const readinessCode = `${RUN}-READINESS`;
    await page.locator('#accessionNumber').fill(readinessCode);
    await page.locator('input[id="genus"], input[name="genus"]').first().fill('Oryza');
    await page.locator('input[id="species"], input[name="species"]').first().fill('sativa');
    const readinessAttempts: Array<Record<string, unknown>> = [];
    const collectReadinessAttempt = (request: import('@playwright/test').Request) => {
      const url = new URL(request.url());
      if (url.pathname === '/api/v2/germplasm/accessions' && request.method() === 'POST') {
        readinessAttempts.push(request.postDataJSON() as Record<string, unknown>);
      }
    };
    page.on('request', collectReadinessAttempt);

    // Store-not-ready only: the gateway stays up and the database is paused, so
    // the ambiguous outcome is a 503. This is a SEPARATE user intent from the
    // 502-then-503 intent above, with its own accession number and therefore its
    // own create identity and its own persisted row. The combined scenario above
    // stays exactly as it is; this step adds a second, independently auditable
    // probe rather than splitting or weakening that claim.
    supervisor('pause-database');
    let readinessStatus = 0;
    let readinessBody: Record<string, unknown> | null = null;
    let readinessRequest: Record<string, unknown> | null = null;
    try {
      const ambiguousPromise = page.waitForResponse(
        response => matchesApiResponse(response, '/api/v2/germplasm/accessions', 'POST') && response.status() === 503,
        { timeout: 60000 },
      );
      // One submit only. The application's own retry classification performs the
      // replay, so the test never re-clicks submit and the second observed
      // attempt is evidence the client reused the same identity.
      await page.getByRole('button', { name: 'Register Accession' }).click();
      const ambiguous = await ambiguousPromise;
      readinessStatus = ambiguous.status();
      expect(readinessStatus).toBe(503);

      const recoveredPromise = page.waitForResponse(
        response => matchesApiResponse(response, '/api/v2/germplasm/accessions', 'POST') && response.status() === 200,
        { timeout: 120000 },
      );
      supervisor('unpause-database');
      const recovered = await recoveredPromise;
      readinessBody = await recovered.json() as Record<string, unknown>;
      readinessRequest = recovered.request().postDataJSON() as Record<string, unknown>;
    } finally {
      supervisor('unpause-database');
      page.off('request', collectReadinessAttempt);
    }
    expect(readinessBody).toBeTruthy();
    expect(readinessRequest).toBeTruthy();
    expect(readinessBody!.publicId).toBe(readinessRequest!.publicId);
    expect(readinessBody!.accessionNumber).toBe(readinessCode);
    expect(readinessBody!.replayed).toBe(false);
    const identities = new Set(readinessAttempts.map(attempt => `${attempt.publicId}|${attempt.idempotencyKey}`));
    const payloads = new Set(readinessAttempts.map(attempt => JSON.stringify(attempt)));
    expect(readinessAttempts.length).toBeGreaterThanOrEqual(2);
    expect(identities.size).toBe(1);
    expect(payloads.size).toBe(1);
    fs.writeFileSync(path.join(ART, 'readiness-response.json'), JSON.stringify(readinessBody, null, 2));
    runtimeChecks.readinessIdentity = {
      readinessStatus,
      successStatus: 200,
      publicId: readinessBody!.publicId,
      attemptCount: readinessAttempts.length,
      stableAcrossAllAttempts: identities.size === 1 && payloads.size === 1,
    };
  });

  await test.step('verify included page success, empty, invalid, and route coverage states', async () => {
    await page.route('**/api/v2/trials/trials**', async route => {
      await new Promise(resolve => setTimeout(resolve, 1500));
      await route.continue();
    });
    const delayedTrialResponse = page.waitForResponse(
      response => matchesApiResponse(response, '/api/v2/trials/trials', 'GET'),
      { timeout: 30000 },
    );
    await page.goto('/selections/new', { waitUntil: 'domcontentloaded' });
    await expect(page.getByText(/Loading (subjects|trials)/).first()).toBeVisible();
    await delayedTrialResponse;
    await page.unroute('**/api/v2/trials/trials**');
    await expect(page.getByRole('button', { name: 'Record Verdict' })).toBeVisible({ timeout: 30000 });

    const verdict = JSON.parse(fs.readFileSync(path.join(ART, 'verdict.json'), 'utf8'));
    const project = records.find(record => record.key === 'breeding_project')!;
    const trial = records.find(record => record.key === 'trial_trial')!;
    const study = records.find(record => record.key === 'trial_study')!;
    const trait = records.find(record => record.key === 'ontology_trait')!;
    const unit = records.find(record => record.key === 'phenotype_unit')!;
    const observation = records.find(record => record.key === 'phenotype_observation')!;
    const routes = [
      { path: '/germplasm', marker: primaryAccession.accessionNumber },
      { path: '/germplasm/new', marker: 'Register Accession' },
      { path: `/germplasm/${primaryAccession.publicId}`, marker: primaryAccession.accessionNumber },
      { path: `/germplasm-passport?publicId=${primaryAccession.publicId}`, marker: primaryAccession.accessionNumber },
      { path: '/germplasm-search', marker: primaryAccession.accessionNumber },
      { path: '/crossingprojects', marker: project.code },
      { path: '/crosses', marker: cross.code },
      { path: '/crosses/new', marker: 'Create Cross' },
      { path: `/crosses/${cross.publicId}`, marker: cross.code },
      { path: '/trial-setup', marker: trial.code },
      { path: '/trial-studies', marker: study.code },
      { path: '/variables/setup', marker: trait.code },
      { path: '/variables', marker: variable.code },
      { path: `/variables/${variable.publicId}`, marker: variable.code },
      { path: '/observationunits', marker: unit.code },
      { path: '/observationunits/new', marker: 'Create Observation Unit' },
      { path: '/observations', marker: observation.code },
      { path: '/observations/collect', marker: 'Collect Observation' },
      { path: '/selections', marker: verdict.code },
      { path: '/selections/new', marker: 'Record Verdict' },
      { path: `/selections/${verdict.publicId}`, marker: verdict.code },
      { path: `/reevu/selection-evidence?verdict=${verdict.code}`, marker: verdict.code },
    ];
    const routeResults: Array<{ path: string; status: number | null; marker: string }> = [];
    for (const route of routes) {
      const response = await page.goto(route.path, { waitUntil: 'domcontentloaded' });
      const status = response?.status() || null;
      expect(status, route.path).toBe(200);
      await expect(page.getByText(route.marker).first()).toBeVisible({ timeout: 30000 });
      routeResults.push({ path: route.path, status, marker: route.marker });
    }
    expect(routeResults).toHaveLength(22);

    await page.goto(`/germplasm?search=${RUN}-NO-MATCH`, { waitUntil: 'networkidle' });
    await expect(page.getByText('No Results Found')).toBeVisible();

    await page.goto('/observationunits/new', { waitUntil: 'networkidle' });
    await page.getByRole('button', { name: 'Create Unit' }).click();
    await expect(page.getByText('Code is required.')).toBeVisible();
    await expect(page.getByText('Name is required.')).toBeVisible();

    const detail = records.find(record => record.key === 'germplasm_accession')!;
    supervisor('stop-service', 'germplasm');
    await page.goto(`/germplasm/${detail.publicId}`, { waitUntil: 'domcontentloaded' });
    await expect(page.getByText('Error Loading Accession')).toBeVisible();
    supervisor('start-service', 'germplasm');
    await page.goto(`/germplasm/${detail.publicId}`, { waitUntil: 'networkidle' });
    await expect(page.getByText(primaryAccession.accessionNumber).first()).toBeVisible();

    runtimeChecks.frontend = {
      routes: routeResults,
      success: true,
      loading: true,
      empty: true,
      invalidInput: true,
      transportFailure: true,
    };
    fs.writeFileSync(path.join(ART, 'route-results.json'), JSON.stringify(routeResults, null, 2));
  });

  expect(records).toHaveLength(15);
  const retryResponse = JSON.parse(fs.readFileSync(path.join(ART, 'retry-response.json'), 'utf8'));
  const readinessResponse = JSON.parse(fs.readFileSync(path.join(ART, 'readiness-response.json'), 'utf8'));
  fs.writeFileSync(path.join(ART, 'browser-state.json'), JSON.stringify({
    run: RUN,
    records,
    auxiliarySourceRecords: [
      {
        key: 'germplasm_cross_parent',
        publicId: secondAccession.publicId,
        database: 'bijmantra_test_germplasm',
        table: 'germplasm_accession',
        auditTable: 'germplasm_audit',
        auditAction: 'germplasm.accession.registered',
      },
      {
        key: 'germplasm_retry_probe',
        publicId: retryResponse.publicId,
        database: 'bijmantra_test_germplasm',
        table: 'germplasm_accession',
        auditTable: 'germplasm_audit',
        auditAction: 'germplasm.accession.registered',
      },
      {
        key: 'germplasm_readiness_probe',
        publicId: readinessResponse.publicId,
        database: 'bijmantra_test_germplasm',
        table: 'germplasm_accession',
        auditTable: 'germplasm_audit',
        auditAction: 'germplasm.accession.registered',
      },
    ],
    identity: { profile: 'development-trust-headers', tenantId: 'tenant.00', actorId: 'actor.pilot' },
    frontendOrigin: BASE,
    runtimeChecks,
    browserRequests,
  }, null, 2));
});
