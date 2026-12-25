import { chromium } from '@playwright/test';

const route = process.argv[2] || '/traits';
const browser = await chromium.launch();
const page = await browser.newPage();

page.on('console', (m) => {
  if (m.type() === 'error') console.log('[console.error]', m.text().slice(0, 600));
});
page.on('pageerror', (e) => {
  console.log('[pageerror]', e.message);
  console.log(e.stack?.split('\n').slice(0, 12).join('\n'));
});

await page.addInitScript(() => {
  window.localStorage.setItem('bijmantra-auth', JSON.stringify({
    state: { token: 'e2e-local-dev-token', user: { id: 1, email: 'demo@bijmantra.org', full_name: 'E2E Demo User', organization_id: 1, is_demo: true, is_active: true, is_superuser: true } },
    version: 0,
  }));
});

await page.goto('http://localhost:5656' + route, { waitUntil: 'domcontentloaded' });
await page.waitForTimeout(3000);
const text = await page.evaluate(() => document.body.innerText.slice(0, 200));
console.log('--- body ---\n' + text);
await browser.close();
