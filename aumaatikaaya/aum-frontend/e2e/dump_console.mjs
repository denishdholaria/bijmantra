import { chromium } from '@playwright/test';
const ctx = await (await chromium.launch()).newContext({
  storageState: 'playwright/.auth/user.json',
  baseURL: 'http://localhost:5656',
});
const page = await ctx.newPage();
page.on('console', m => { if (m.type() === 'error') console.log('CONSOLE-ERR:', m.text().slice(0, 160)); });
await page.goto('/', { waitUntil: 'domcontentloaded' });
await page.waitForTimeout(1500);
const len = await page.evaluate(() => document.body.innerText.trim().length);
console.log('BODY_LEN:', len);
await ctx.close();
