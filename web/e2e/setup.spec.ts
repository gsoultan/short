import { barriers, expect, said, test } from './test';
import { start } from './server';

/** A new server for each test, since it can be set up once. */
const fresh = test.extend<{ server: Awaited<ReturnType<typeof start>> }>({
  server: async ({}, use, info) => {
    const server = await start(23_100 + info.parallelIndex, { isNew: true });
    await use(server);
    await server.stop();
  },
});

fresh('sets up the admin and the database with the link from the log', async ({ page, server }) => {
  await page.goto(server.setupLink);
  await expect(page.getByRole('heading', { name: 'Make the admin account' })).toBeFocused();
  expect(page.url(), 'the code is not left in the address').toBe(`${server.url}/setup`);

  await page.getByRole('button', { name: 'Continue' }).click();
  await said(page, 'Enter an email address');
  await said(page, 'Use at least 10 characters.');
  // Only the server sees what is wrong with this one.
  await page.getByLabel('Email').fill('owner@@example.com');
  await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
  await page.getByRole('button', { name: 'Continue' }).click();

  await expect(page.getByRole('heading', { name: 'Check the database' })).toBeFocused();
  await expect(page.getByText(/short-.*\/data$/)).toBeVisible();
  await expect(page.getByText('Ready')).toHaveCount(2);
  await expect(page.getByText(/^[\d.,]+ (MB|GB|TB)$/)).toBeVisible();
  await page.getByText('90 days').click();
  await page.getByRole('button', { name: 'Continue' }).click();

  await expect(page.getByRole('switch', { name: 'Anyone can make an account' })).not.toBeChecked();
  await page.getByRole('switch', { name: 'Visitors can shorten links' }).click({ force: true });
  await page.getByRole('button', { name: 'Finish setup' }).click();
  await said(page, 'Enter an email address');
  await page.getByLabel('Email').fill('owner@example.com');
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Back' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Finish setup' }).click();
  await expect(page.getByRole('heading', { name: 'Links' })).toBeVisible();

  await page.goto(`${server.url}/app/settings`);
  await expect(page.getByRole('combobox', { name: 'Keep click history for' })).toHaveValue('90 days');
  const visitors = page.getByRole('switch', { name: 'Visitors can shorten links' });
  await expect(visitors).toBeChecked();
  await visitors.click({ force: true });
  await expect(visitors).not.toBeChecked();
  await page.reload();
  await expect(visitors).not.toBeChecked();
  await expect(page.getByRole('switch', { name: 'Anyone can make an account' })).not.toBeChecked();
});

fresh('asks for the code, and takes only the right one', async ({ page, server }) => {
  await page.goto(server.url);
  await expect(page.getByRole('heading', { name: 'Set up short' })).toBeVisible();
  const code = page.getByLabel('Setup code');
  await page.getByRole('button', { name: 'Continue' }).click();
  await said(page, 'Enter the code from the log.');
  await code.fill('0000-0000-0000');
  await page.getByRole('button', { name: 'Continue' }).click();
  await said(page, 'That isn’t the code.');
  await code.fill(server.setupLink.split('#')[1]!.toLowerCase());
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(page.getByRole('heading', { name: 'Make the admin account' })).toBeVisible();
});

for (const look of ['light', 'dark'] as const) {
  fresh(`can be set up by everyone on a small phone, ${look}`, async ({ page, server }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await page.emulateMedia({ colorScheme: look, reducedMotion: 'reduce' });
    const check = async (heading: string) => {
      await expect(page.getByRole('heading', { name: heading })).toBeVisible();
      await page.waitForTimeout(300);
      expect.soft(await page.evaluate(() => document.documentElement.scrollWidth), heading).toBeLessThanOrEqual(360);
      expect.soft(await barriers(page), heading).toEqual([]);
      await page.getByRole('button', { name: 'Continue' }).click();
    };
    await page.goto(server.url);
    await page.getByLabel('Setup code').fill(server.setupLink.split('#')[1]!);
    await check('Set up short');
    await page.getByLabel('Email').fill('owner@example.com');
    await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
    await check('Make the admin account');
    await check('Check the database');
    await expect(page.getByRole('heading', { name: 'Who can use it?' })).toBeVisible();
    expect.soft(await barriers(page)).toEqual([]);
  });
}

test('only the admin sees the settings of the server', async ({ app }) => {
  await app.goto('/app/settings');
  await expect(app.getByRole('heading', { name: 'Account' })).toBeVisible();
  await expect(app.getByRole('heading', { name: 'This server' })).toHaveCount(0);
});
