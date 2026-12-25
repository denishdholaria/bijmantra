import { execFileSync } from 'node:child_process'
import { expect, type APIRequestContext, type Page } from '@playwright/test'

export function postgres(statement: string): string {
  const url = new URL(process.env.SEEDBANK_PILOT_DATABASE_URL ?? '')
  const database = decodeURIComponent(url.pathname.slice(1))
  if (!['127.0.0.1', 'localhost'].includes(url.hostname) || !/^aum_seedbank_pilot_[a-z0-9_]+$/.test(database)) {
    throw new Error('Seed Bank pilot tests require a dedicated local aum_seedbank_pilot_* PostgreSQL database.')
  }
  return execFileSync('psql', ['-XqAt', '-v', 'ON_ERROR_STOP=1'], {
    input: statement,
    encoding: 'utf8',
    env: {
      // Do not let an inherited PGHOSTADDR or service override the loopback check.
      PATH: process.env.PATH,
      PGCLIENTENCODING: 'UTF8',
      PGHOST: url.hostname,
      PGPORT: url.port || '5432',
      PGDATABASE: database,
      PGUSER: decodeURIComponent(url.username),
      PGPASSWORD: decodeURIComponent(url.password),
    },
  }).trim()
}

export async function credentials(request: APIRequestContext, email: string, password: string) {
  const response = await request.post('/api/auth/login', { form: { username: email, password } })
  expect(response.ok()).toBeTruthy()
  const { access_token } = await response.json()
  return { Authorization: `Bearer ${access_token}` }
}

export async function signIn(page: Page, email: string, password: string) {
  await page.goto('/login')
  await page.locator('input[type=email]').fill(email)
  await page.locator('input[type=password]').fill(password)
  const login = page.waitForResponse(response =>
    new URL(response.url()).pathname === '/api/auth/login' && response.request().method() === 'POST',
  )
  await page.locator('button[type=submit]').click()
  expect((await login).ok()).toBeTruthy()
  await page.waitForURL(/\/(gateway|dashboard)(?:[/?#]|$)/)
}

export function checkReadReceipt(receipt: string | undefined, tenant: string, actor: string, source: string, ids: string[]) {
  if (!receipt || !/^[0-9a-f-]{36}$/.test(receipt)) throw new Error('Expected a passport read receipt ID')
  expect(postgres(`BEGIN; SET LOCAL app.current_tenant='${tenant}';
    SELECT r.source, r.actor_issuer, r.actor_subject=u.id::text, r.recorded_at <= clock_timestamp(),
      array_to_string(r.accession_ids, ',')
    FROM accession_passport_reads r CROSS JOIN users u WHERE r.id='${receipt}' AND u.email='${actor}';
    ROLLBACK;`)).toBe(`${source}|local|t|t|${ids.join(',')}`)
  return receipt
}
