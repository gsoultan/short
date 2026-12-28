import { expect, said, test } from './test';

test.describe.configure({ mode: 'serial' });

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
