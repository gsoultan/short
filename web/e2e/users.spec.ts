import type { Browser } from 'playwright/test';
import { barriers, type Call, expect, pick, said, test } from './test';

const admin = test.extend<{ admin: Call }>({
  admin: async ({ page, call }, use) => {
    await call('SignIn', { email: 'admin@example.com', password: 'correct horse' });
    await page.goto('/app');
    await use(call);
  },
});

/** Sign in as someone else, in a window of their own. */
async function enter(browser: Browser, url: string, email: string, password: string) {
  const context = await browser.newContext({ baseURL: url, viewport: { width: 1280, height: 900 } });
  const page = await context.newPage();
  await page.goto('/app/sign-in');
  await page.getByLabel('Email').fill(email);
  await page.getByLabel('Password', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { name: 'Links', exact: true })).toBeVisible();
  return page;
}

admin('someone is added, given another role and removed', async ({ page, admin: call, browser, stack }) => {
  const stamp = Date.now();
  const [email, code] = [`ann-${stamp}@example.com`, `team-${stamp}`];
  await call('ShortenLink', { url: 'https://team.example/', alias: code });
  await page.getByRole('link', { name: 'Users' }).click();
  const form = page.getByRole('form', { name: 'Add a user' });
  await form.getByRole('button', { name: 'Add user' }).click();
  await expect(form.getByText('Enter an email address')).toBeVisible();
  await form.getByLabel('Email').fill(email);
  await pick(page, 'Role', 'Viewer Sees the team’s links and clicks, changes nothing');
  await form.getByRole('button', { name: 'Add user' }).click();
  const secret = page.getByRole('region', { name: 'Your new password' });
  await expect(secret).toContainText(email);
  const password = await secret.locator('code').innerText();
  const row = page.getByRole('list', { name: 'Users' }).getByRole('listitem').filter({ hasText: email });
  await expect(row).toContainText('No links yet');

  // A viewer sees the team's links and has nothing to change them with.
  const ann = await enter(browser, stack.url, email, password);
  await expect(ann.getByRole('link', { name: new RegExp(`/${code}$`) })).toBeVisible();
  for (const name of ['Domains', 'Webhooks', 'Users', 'Safety']) await expect(ann.getByRole('link', { name })).toHaveCount(0);
  await expect(ann.getByRole('button', { name: 'Shorten' })).toHaveCount(0);
  await expect(ann.getByRole('button', { name: /^Edit / })).toHaveCount(0);
  expect(await barriers(ann)).toEqual([]);
  await ann.getByRole('link', { name: 'Export' }).click();
  await expect(ann.getByRole('heading', { name: 'Export the team’s links' })).toBeVisible();
  await expect(ann.getByText('Import links from a CSV file')).toHaveCount(0);
  for (const path of ['domains', 'webhooks', 'users']) {
    await ann.goto(`/app/${path}`);
    await expect(ann.getByRole('alert')).toContainText('Your role doesn’t include this page.');
  }

  // As an operator, they make and change links.
  await pick(page, `Role of ${email}`, 'Operator Creates, changes and deletes the team’s links');
  await said(page, `${email} is now an operator.`);
  await ann.goto('/app');
  await expect(ann.getByRole('button', { name: 'Shorten' })).toBeVisible();
  await expect(ann.getByRole('button', { name: new RegExp(`^Edit .*/${code}$`) })).toBeVisible();
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(page.getByRole('combobox', { name: `Role of ${email}` })).toHaveValue('Viewer');

  // A new password signs them out.
  await row.getByRole('button', { name: `New password for ${email}` }).click();
  await expect(row.locator('code')).not.toHaveText(password);
  const next = await row.locator('code').innerText();
  await row.getByRole('button', { name: 'I’ve saved it' }).click();
  await ann.goto('/app');
  await expect(ann).toHaveURL(/sign-in/);
  await ann.context().close();

  await row.getByRole('button', { name: `Remove ${email}` }).click();
  await expect(row).toHaveCount(0);
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(row).toBeVisible();
  await (await enter(browser, stack.url, email, next)).context().close();
});

admin('someone who signed up is suspended, or joins the team', async ({ page, admin: call }) => {
  const email = `bob-${Date.now()}@example.com`;
  await call('AddUser', { email, role: 'member' });
  await page.goto('/app/users');
  await page.getByRole('searchbox', { name: 'Search users' }).fill(email);
  const rows = page.getByRole('list', { name: 'Users' }).getByRole('listitem');
  await expect(rows).toHaveCount(1);
  await rows.getByRole('button', { name: `Suspend ${email}` }).click();
  await expect(rows).toContainText('Suspended');
  await rows.getByRole('button', { name: /^Lift/ }).click();
  await expect(rows.getByText('Suspended')).toHaveCount(0);
  await pick(page, `Role of ${email}`, 'Viewer Sees the team’s links and clicks, changes nothing');
  await said(page, 'The team sees their links.');
  await page.getByRole('searchbox', { name: 'Search users' }).fill('nobody-at-all');
  await expect(page.getByText('Nobody here has an email like that.')).toBeVisible();
});

admin('a key is made for more than links', async ({ page, admin: _ }) => {
  const name = `Onboarding ${Date.now()}`;
  await page.goto('/app/api-keys');
  await page.getByLabel('What will use this key?').fill(name);
  await page.getByRole('checkbox', { name: 'Links and clicks' }).uncheck();
  await page.getByRole('button', { name: 'Create key' }).click();
  await expect(page.getByText('Choose at least one.')).toBeVisible();
  await page.getByRole('checkbox', { name: 'Users, except administrators' }).check();
  expect(await barriers(page)).toEqual([]);
  await page.getByRole('button', { name: 'Create key' }).click();
  await expect(page.getByRole('list', { name: 'API keys' }).getByRole('listitem').filter({ hasText: name })).toContainText('Users, except');
});

test('nobody else sees users or what keys may do', async ({ app }) => {
  await expect(app.getByRole('link', { name: 'Users' })).toHaveCount(0);
  await expect(app.getByRole('link', { name: 'Domains' })).toBeVisible();
  await app.goto('/app/api-keys');
  await expect(app.getByRole('button', { name: 'Create key' })).toBeVisible();
  await expect(app.getByRole('checkbox')).toHaveCount(0);
});

for (const look of ['light', 'dark'] as const) {
  admin(`the users page works for everyone, ${look}`, async ({ page, admin: call }) => {
    const people = [
      [`dewi.${look}@example.com`, 'operator'],
      [`bagus.${look}@example.com`, 'viewer'],
      [`someone-with-quite-a-long-address.${look}@example.com`, 'member'],
    ] as const;
    for (const [email, role] of people) await call('AddUser', { email, role });
    await page.emulateMedia({ colorScheme: look, reducedMotion: 'reduce' });
    for (const [size, width] of [['wide', 1280], ['phone', 360]] as const) {
      await page.setViewportSize({ width, height: 800 });
      await page.goto('/app/settings');
      await page.getByRole('link', { name: 'Manage users' }).click();
      const secret = page.getByRole('region', { name: 'Your new password' });
      const form = page.getByRole('form', { name: 'Add a user' });
      await form.getByLabel('Email').fill(`${size}.${look}@example.com`);
      await form.getByRole('button', { name: 'Add user' }).click();
      await expect(secret).toBeVisible();
      await page.waitForTimeout(300);
      expect.soft(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      expect.soft(await barriers(page)).toEqual([]);
      if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/users-${size}-${look}.png`, fullPage: true });
      await page.getByRole('combobox', { name: `Role of ${people[0][0]}` }).click();
      await expect(page.getByRole('option')).toHaveCount(4);
      await page.waitForTimeout(300);
      expect.soft(await barriers(page)).toEqual([]);
      if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/roles-${size}-${look}.png` });
    }
  });
}
