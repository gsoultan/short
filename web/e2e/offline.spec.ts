import type { BrowserContext, Page } from 'playwright/test';
import { type Call, expect, said, test } from './test';

test('the list and new links work without a connection', async ({ app, call, context, stack }) => {
  await call('ShortenLink', { url: 'https://example.com/kept', alias: 'kept' });
  await app.reload();
  await expect(app.getByRole('row').filter({ hasText: '/kept' })).toBeVisible();
  await app.evaluate(() => navigator.serviceWorker.ready.then(() => true));
  // What was read is written to the device once a second.
  await app.waitForTimeout(1500);
  await app.reload();
  await context.setOffline(true);
  await app.reload();
  await expect(app.getByText('You’re offline.')).toBeVisible();
  await app.goto('/app?sort=clicks');
  await expect(app.getByRole('heading', { name: 'Links' })).toBeVisible();
  await app.goto('/app');
  await expect(app.getByRole('row').filter({ hasText: '/kept' })).toBeVisible();

  const add = async (url: string, alias: string) => {
    await app.getByRole('button', { name: 'Options' }).click();
    await app.getByLabel('Paste a long link').fill(url);
    await app.getByLabel('Custom ending').fill(alias);
    await app.getByRole('button', { name: 'Shorten' }).click();
    await expect(app.getByRole('row').filter({ hasText: `/${alias}Waiting` })).toBeVisible();
  };
  await add('https://example.com/later', 'made-offline');
  await add('https://example.com/clash', 'kept');
  // They outlive the page.
  await app.reload();
  await expect(app.getByText('Waiting')).toHaveCount(2 * 2);
  expect((await stack.visit('/made-offline')).status).toBe(404);

  await context.setOffline(false);
  await said(app, 'couldn’t be created');
  await expect(app.getByRole('row').filter({ hasText: '/made-offline' })).toContainText('Active');
  const clash = app.getByRole('row').filter({ hasText: 'Not created' });
  await expect(clash).toContainText('is taken');
  await clash.getByRole('button', { name: /Remove/ }).click();
  await expect(clash).toHaveCount(0);
  expect((await stack.visit('/made-offline')).headers.get('location')).toBe('https://example.com/later');
});

test('short links are never answered by the app', async ({ app, call }) => {
  await call('ShortenLink', { url: 'https://example.com', alias: 'locked', password: 'x' });
  await app.evaluate(() => navigator.serviceWorker.ready.then(() => true));
  await app.reload();
  await app.goto('/locked');
  await expect(app.getByText('This link has a password')).toBeVisible();
  await app.goto('/no-such-link');
  await expect(app.getByRole('heading')).not.toHaveText('Links');
});

test('nothing stays on the device when it should not', async ({ app, call }) => {
  await call('ShortenLink', { url: 'https://example.com', alias: `private-${Date.now()}` });
  await app.reload();
  await expect(app.getByRole('row')).toHaveCount(2);
  const saved = () =>
    app.evaluate(
      () =>
        new Promise<unknown>((resolve, reject) => {
          const open = indexedDB.open('keyval-store');
          open.onerror = () => reject(open.error);
          open.onsuccess = () => {
            const get = open.result.transaction('keyval').objectStore('keyval').get('short.queries');
            get.onsuccess = () => {
              open.result.close();
              resolve(get.result?.clientState.queries.length ?? 0);
            };
          };
        }),
    );
  await expect.poll(saved).toBeGreaterThan(0);
  await app.getByRole('link', { name: 'Settings' }).click();
  await app.getByRole('switch', { name: 'Work offline' }).click({ force: true });
  await expect.poll(saved).toBe(0);
  await app.waitForTimeout(1500);
  expect(await saved()).toBe(0);
});

/** Wait until the app opens without a connection, then lose it. */
async function goOffline(app: Page, context: BrowserContext) {
  await app.evaluate(() => navigator.serviceWorker.ready.then(() => true));
  await app.reload();
  await expect(app.getByRole('heading', { name: 'Links' })).toBeVisible();
  await context.setOffline(true);
}

async function addWaiting(app: Page, url: string) {
  await app.getByLabel('Paste a long link').fill(url);
  await app.getByRole('button', { name: 'Shorten' }).click();
  await said(app, 'It’s created when you reconnect');
}

const mine = async (call: Call) => ((await call('ListLinks')).links ?? []).map((l: { url: string }) => l.url);

test('a waiting link is tried again, and an answer that got lost makes no second one', async ({ app, call, context }) => {
  await goOffline(app, context);
  await addWaiting(app, 'https://example.com/again');
  let tries = 0;
  await context.route('**/ShortenLink', async (route) => {
    if (++tries === 1) return route.abort();
    // The server makes it, but the app never hears.
    if (tries === 2) {
      await route.fetch();
      return route.abort();
    }
    return route.continue();
  });
  await context.setOffline(false);
  await expect(app.getByRole('row').filter({ hasText: 'example.com/again' })).toContainText('Active', { timeout: 25_000 });
  expect(tries).toBe(3);
  expect(await mine(call)).toEqual(['https://example.com/again']);
});

test('waiting links go only to the account that added them', async ({ app, call, context }) => {
  const ann = (await call('GetAccount')).email;
  await goOffline(app, context);
  await addWaiting(app, 'https://example.com/ann');
  await context.clearCookies();
  await context.setOffline(false);
  await app.goto('/app');
  const signIn = async (email: string, button: string) => {
    await app.getByLabel('Email').fill(email);
    await app.getByRole('textbox', { name: 'Password' }).fill('correct horse');
    await app.getByRole('main').getByRole('button', { name: button }).first().click();
    await expect(app.getByRole('heading', { name: 'Links' })).toBeVisible();
  };
  await app.getByRole('button', { name: 'Create an account' }).click();
  await signIn(`bob-${Date.now()}@example.com`, 'Create account');
  await expect(app.getByText('example.com/ann')).toHaveCount(0);
  await app.waitForTimeout(1000);
  expect(await mine(call)).toEqual([]);

  await app.getByRole('link', { name: 'Settings' }).click();
  await app.getByRole('button', { name: 'Sign out' }).click();
  await app.waitForURL('**/');
  await app.goto('/app/sign-in');
  await signIn(ann, 'Sign in');
  await expect(app.getByRole('row').filter({ hasText: 'example.com/ann' })).toContainText('Active');
});
