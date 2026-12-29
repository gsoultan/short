import { createHmac } from 'node:crypto';
import { barriers, expect, pick, said, test } from './test';

test('add a domain, connect it, use it and remove it', async ({ app, stack }) => {
  stack.records.length = 0;
  const host = `go${Date.now()}.example.com`;
  await app.getByRole('link', { name: 'Domains' }).click();
  await app.getByLabel('Your domain').fill('nonsense');
  await app.getByRole('button', { name: 'Add domain' }).click();
  await expect(app.getByText('Enter a domain, like go.example.com.')).toBeVisible();
  await app.getByLabel('Your domain').fill(host);
  await app.getByRole('button', { name: 'Add domain' }).click();
  const card = app.getByRole('region', { name: host });
  await card.getByRole('button', { name: 'Check now' }).click();
  await expect(card.getByText('The TXT record is missing.')).toBeVisible();
  await card.getByRole('button', { name: 'Copy the TXT value' }).click();
  stack.records.push(await app.evaluate(() => navigator.clipboard.readText()));
  await card.getByRole('button', { name: 'Check again' }).click();
  await said(app, 'is ready to use');
  await expect(card.getByText('Working')).toBeVisible();

  await card.getByRole('button', { name: 'Remove' }).click();
  await expect(card).toHaveCount(0);
  await app.getByRole('button', { name: 'Undo' }).click();
  await expect(card.getByText('Working')).toBeVisible();

  await app.getByRole('link', { name: 'Links' }).click();
  await app.getByRole('button', { name: 'Options' }).click();
  await pick(app, 'Domain', host);
  await app.getByLabel('Paste a long link').fill('https://example.com');
  await app.getByLabel('Custom ending').fill('theirs');
  await app.getByRole('button', { name: 'Shorten' }).click();
  await expect(app.getByRole('row').filter({ hasText: `${host}/theirs` })).toBeVisible();
});

test('webhooks', async ({ app, stack }) => {
  stack.hook.got.length = 0;
  stack.hook.status = 503;
  await app.getByRole('link', { name: 'Webhooks' }).click();
  await app.getByLabel('Send messages to').fill(stack.hook.url);
  await app.getByRole('button', { name: 'Add webhook' }).click();
  const secret = (await app.getByRole('region', { name: 'Your new signing secret' }).locator('code').textContent()) ?? '';
  await app.getByRole('button', { name: 'I’ve saved it' }).click();
  await app.getByRole('button', { name: 'Send a test' }).click();
  const sent = app.getByRole('list', { name: 'Sent messages' }).getByRole('listitem').first();
  await expect(sent).toContainText('Not delivered');
  await expect(sent).toContainText('Error 503.');
  stack.hook.status = 204;
  await sent.getByRole('button', { name: 'Send again' }).click();
  await expect(sent).toContainText('Delivered');
  const last = stack.hook.got.at(-1);
  const signature = String(last?.headers['x-short-signature']);
  const at = /t=(\d+)/.exec(signature)?.[1];
  const mac = createHmac('sha256', secret).update(`${at}.${last?.body}`).digest('hex');
  expect(signature).toBe(`t=${at},v1=${mac}`);

  await app.getByRole('button', { name: 'Turn off' }).click();
  await expect(app.getByRole('button', { name: 'Turn off' })).toHaveCount(0);
  await app.getByRole('button', { name: 'Undo' }).click();
  await expect(app.getByRole('button', { name: 'Turn off' })).toBeVisible();
});

test('API keys', async ({ app, request }) => {
  await app.getByRole('link', { name: 'API keys' }).click();
  await app.getByRole('button', { name: 'Create key' }).click();
  await expect(app.getByText('Name the program')).toBeVisible();
  await app.getByLabel('What will use this key?').fill('Release bot');
  await app.getByRole('button', { name: 'Create key' }).click();
  const key = await app.getByRole('region', { name: 'Your new key' }).locator('code').textContent();
  const list = () => request.get('/api/v1/links', { headers: { authorization: `Bearer ${key}` } });
  expect((await list()).status()).toBe(200);
  await app.getByRole('button', { name: 'Turn off Release bot' }).click();
  await said(app, 'Turned off Release bot');
  expect((await list()).status()).toBe(401);
  await app.getByRole('button', { name: 'Undo' }).click();
  await expect(app.getByText('Release bot', { exact: true })).toBeVisible();
  expect((await list()).status()).toBe(200);
});

test('settings are kept', async ({ app }) => {
  await app.getByRole('link', { name: 'Settings' }).click();
  await app.getByText('Dark', { exact: true }).click();
  await pick(app, 'Keep click history for', '2 years');
  await said(app, 'Keeping clicks for 2 years');
  await app.reload();
  await expect(app.locator('html')).toHaveAttribute('data-mantine-color-scheme', 'dark');
  await expect(app.getByRole('combobox', { name: 'Keep click history for' })).toHaveValue('2 years');
});

test('no account can be made where sign-ups are closed', async ({ page }) => {
  await page.route('**/short.ShortService/GetSite', (r) => r.fulfill({ json: { host: 'sho.rt' } }));
  await page.goto('/app/sign-in');
  await expect(page.getByText('This server isn’t taking new accounts.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Create an account' })).toHaveCount(0);
});

test('change the password', async ({ app, call }) => {
  await app.getByRole('link', { name: 'Settings' }).click();
  const { email } = await call('GetAccount');
  const old = await app.context().storageState();
  await app.getByRole('button', { name: 'Change password' }).click();
  const form = app.getByRole('form', { name: 'Change password' });
  await form.getByLabel('Current password').fill('not this one');
  await form.getByLabel('New password').fill('short');
  await form.getByRole('button', { name: 'Save password' }).click();
  await expect(form.getByText('Use at least 10 characters.')).toBeVisible();
  await form.getByLabel('New password').fill('battery staple');
  await form.getByRole('button', { name: 'Save password' }).click();
  await expect(form.getByText('That isn’t your password now.')).toBeVisible();
  await form.getByLabel('Current password').fill('correct horse');
  await form.getByRole('button', { name: 'Save password' }).click();
  await said(app, 'Changed your password');
  await expect(form).toHaveCount(0);
  expect(old.cookies).toEqual((await app.context().storageState()).cookies);
  await call('SignIn', { email, password: 'battery staple' });
});

test('the menu at the side stays as narrow as it was left', async ({ app }) => {
  const menu = app.getByRole('navigation', { name: 'Main' });
  await expect(menu.getByText('For programs')).toBeVisible();
  await app.getByRole('button', { name: 'Collapse menu' }).click();
  await expect(menu.getByText('For programs')).toHaveCount(0);
  await app.reload();
  await expect(app.getByRole('button', { name: 'Expand menu' })).toBeVisible();
  await menu.getByRole('link', { name: 'Domains' }).hover();
  await expect(app.getByRole('tooltip', { name: 'Domains' })).toBeVisible();
  await menu.getByRole('link', { name: 'Domains' }).click();
  await expect(app.getByRole('heading', { name: 'Domains' })).toBeVisible();
  expect(await barriers(app)).toEqual([]);
  await app.getByRole('button', { name: 'Expand menu' }).click();
  await expect(menu.getByText('For programs')).toBeVisible();
});

test('the profile menu says who is signed in, and signs out', async ({ app, call }) => {
  const { email } = await call('GetAccount');
  await app.getByRole('button', { name: 'Your account' }).click();
  await expect(app.getByRole('menu')).toContainText(email);
  await app.waitForTimeout(300);
  expect(await barriers(app)).toEqual([]);
  await app.getByRole('menuitem', { name: 'Settings' }).click();
  await expect(app.getByRole('heading', { name: 'Settings' })).toBeVisible();
  await app.getByRole('button', { name: 'Your account' }).click();
  await app.getByRole('menuitem', { name: 'Sign out' }).click();
  await expect(app.getByRole('heading', { name: /Shorter links/ })).toBeVisible();
  await app.goto('/app');
  await expect(app).toHaveURL(/sign-in/);
});

test('the about page says what short is and whose it is', async ({ app }) => {
  await app.getByRole('button', { name: 'Your account' }).click();
  await app.getByRole('menuitem', { name: 'About' }).click();
  await expect(app.getByRole('heading', { name: 'About short' })).toBeVisible();
  await expect(app.getByText('Copyright Gembit Soultan Shirazi <gembit.soultan@gmail.com>')).toBeVisible();
  await expect(app.getByText('Built from source')).toBeVisible();
  await expect(app.getByRole('link', { name: 'Read the licence' })).toHaveAttribute('href', /LICENSE$/);
});

test('a session that ended leads to signing in', async ({ app }) => {
  await app.waitForLoadState('networkidle');
  await app.context().clearCookies();
  await app.getByRole('link', { name: 'API keys' }).click();
  await expect(app).toHaveURL(/sign-in\?next=%2Fapp%2Fapi-keys/);
});

for (const [look, width] of [['light', 1280], ['dark', 1280], ['light', 360], ['dark', 360]] as const) {
  test(`every page can be used by everyone, ${look} at ${width}`, async ({ app, call }) => {
    const { id } = await call('ShortenLink', { url: 'https://example.com', alias: `axe-${look}-${width}`, targets: { items: [{ url: 'https://id.example', country: 'ID' }, { url: 'https://b.example' }] } });
    await call('ShortenLink', { url: 'https://example.com', expiresAt: '3000000000' });
    await call('CreateApiKey', { name: 'x' });
    await call('AddDomain', { host: `${look}${width}.example.com` });
    await app.evaluate((l) => localStorage.setItem('short.device', JSON.stringify({ state: { look: l, offline: false }, version: 0 })), look);
    const pages = ['/', '/app', `/app?edit=${id}`, `/app/links/${id}`, `/app/links/${id}/routes`, '/app/import', '/app/domains', '/app/webhooks', '/app/api-keys', '/app/settings', '/app/about', '/app/sign-in'];
    await app.setViewportSize({ width, height: 800 });
    for (const path of pages) {
      await app.goto(path);
      await app.waitForLoadState('networkidle');
      await app.waitForTimeout(300);
      const wide = await app.evaluate(() => document.documentElement.scrollWidth);
      expect.soft(wide, `${path} fits ${width}`).toBeLessThanOrEqual(width);
      expect.soft(await barriers(app), `${path} at ${width}`).toEqual([]);
    }
  });
}
