import { barriers, type Call, expect, said, test } from './test';

const admin = test.extend<{ admin: Call }>({
  admin: async ({ page, call }, use) => {
    await call('SignIn', { email: 'admin@example.com', password: 'correct horse' });
    await page.goto('/app');
    await use(call);
  },
});

/** Report a link as a visitor, from the page that shows where it leads. */
async function report(page: import('playwright/test').Page, code: string) {
  await page.goto(`/${code}+`);
  await page.getByRole('button', { name: 'Report this link' }).click();
  await expect(page.getByRole('status')).toContainText('Thank you.');
}

admin('a reported link is looked at and blocked', async ({ page, admin: call, stack }) => {
  const code = `scam-${Date.now()}`;
  await call('ShortenLink', { url: 'https://login.scam.example/', alias: code });
  await page.goto(`/${code}+`);
  await expect(page.getByText('https://login.scam.example/')).toBeVisible();
  expect(await barriers(page)).toEqual([]);
  await report(page, code);

  await page.goto('/app');
  await page.getByRole('link', { name: /^Safety/ }).click();
  const row = page.getByRole('listitem').filter({ has: page.getByRole('heading', { name: new RegExp(`/${code}$`) }) });
  await expect(row).toContainText('1 report');
  await row.getByRole('button', { name: 'Block link' }).click();
  await said(page, `/${code}`);
  await expect(row).toContainText('Blocked by an admin');
  expect((await stack.visit(`/${code}`)).status).toBe(403);
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect.poll(async () => (await stack.visit(`/${code}`)).status).toBe(302);
});

admin('sites are blocked and allowed', async ({ page, admin: call, stack }) => {
  const [code, site] = [`site-${Date.now()}`, `s${Date.now()}.example`];
  await call('ShortenLink', { url: `https://www.${site}/x`, alias: code });
  await page.goto('/app/safety');
  const form = page.getByRole('form', { name: 'Add a rule for a site' });
  await form.getByLabel('Site', { exact: true }).fill('nonsense');
  await form.getByRole('button', { name: 'Add rule' }).click();
  await expect(page.getByText('Enter a site, like example.com.')).toBeVisible();
  await form.getByLabel('Site', { exact: true }).fill(site);
  await form.getByRole('button', { name: 'Add rule' }).click();
  await expect.poll(async () => (await stack.visit(`/${code}`)).status).toBe(403);
  await page.getByRole('button', { name: `Remove the rule for ${site}` }).click();
  await expect.poll(async () => (await stack.visit(`/${code}`)).status).toBe(302);

  await page.getByLabel('Short link').fill(`${stack.url}/${code}`);
  await page.getByRole('button', { name: 'Find' }).click();
  await expect(page.getByRole('list', { name: 'Found link' })).toContainText(`https://www.${site}/x`);
});

test('an account is suspended with its links', async ({ page, call, stack }) => {
  const [email, code] = [`bad-${Date.now()}@example.com`, `theirs-${Date.now()}`];
  await call('SignUp', { email, password: 'correct horse' });
  await call('ShortenLink', { url: 'https://theirs.example/', alias: code });
  await call('SignIn', { email: 'admin@example.com', password: 'correct horse' });
  await page.goto('/app/safety');
  await page.getByLabel('Short link').fill(code);
  await page.getByRole('button', { name: 'Find' }).click();
  await page.getByRole('list', { name: 'Found link' }).getByRole('button', { name: 'Suspend account' }).click();
  const out = page.getByRole('list', { name: 'Suspended accounts' }).getByRole('listitem').filter({ hasText: email });
  await expect(out).toContainText('1 link');
  expect((await stack.visit(`/${code}`)).status).toBe(403);
  await out.getByRole('button', { name: 'Lift suspension' }).click();
  await expect(out).toHaveCount(0);
  expect((await stack.visit(`/${code}`)).status).toBe(302);
});

for (const look of ['light', 'dark'] as const) {
  admin(`works for everyone on a small phone, ${look}`, async ({ page, admin: call }) => {
    const code = `phone-${look}-${Date.now()}`;
    await call('ShortenLink', { url: `https://a-rather-long-name-of-a-site.example/${'x'.repeat(200)}`, alias: code });
    await call('SetSite', { host: `${look}.example`, rule: 'block' });
    await page.setViewportSize({ width: 360, height: 800 });
    await page.emulateMedia({ colorScheme: look, reducedMotion: 'reduce' });
    await report(page, code);
    expect.soft(await barriers(page)).toEqual([]);
    await page.goto('/app/settings');
    await page.getByRole('link', { name: 'Review reports' }).click();
    await expect(page.getByRole('heading', { name: new RegExp(`/${code}$`) })).toBeVisible();
    await page.waitForTimeout(300);
    expect.soft(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
    expect.soft(await barriers(page)).toEqual([]);
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${look}.png`, fullPage: true });
  });
}

test('the page is only for the admin', async ({ app }) => {
  await expect(app.getByRole('link', { name: 'Safety' })).toHaveCount(0);
  await app.goto('/app/safety');
  await said(app, 'Only the admin of this server can do that.');
});
