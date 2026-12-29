import { barriers, expect, said, test } from './test';

const LIVE = /Highest: .* at \d+:\d\d:\d\d/;

test('the admin sees the server at work, live', async ({ page, call, stack }) => {
  await call('SignIn', { email: 'admin@example.com', password: 'correct horse' });
  await page.goto('/app');
  await page.getByRole('navigation').getByRole('link', { name: 'Metrics' }).click();
  await expect(page.getByRole('heading', { name: 'Metrics' })).toBeVisible();
  const visits = page.getByRole('region', { name: 'Visits a second' });
  await expect(visits).toContainText(LIVE);
  await expect(page.getByRole('region', { name: 'Memory' })).toContainText(/Highest: \d+ MB/);

  await Promise.all(Array.from({ length: 20 }, () => stack.visit('/nothing-here')));
  await expect(visits).toContainText(/Highest: (?!0 )/);
  expect(await barriers(page)).toEqual([]);

  // Pointing at a line says what it was then.
  const processor = page.getByRole('region', { name: 'CPU' });
  const plot = processor.locator('svg');
  const { width } = (await plot.boundingBox()) ?? { width: 0 };
  await plot.hover({ position: { x: width - 1, y: 60 } });
  await expect(processor.locator('strong')).toHaveText([/%$/, /%$/]);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/metrics.png` });

  // What is on the page stays while the server is away.
  await page.route('**/GetMetrics', (r) => r.abort());
  await expect(page.getByRole('status')).toContainText('The server doesn’t answer.');
  await expect(visits).toContainText(LIVE);
  await page.unroute('**/GetMetrics');
  await expect(page.getByRole('status')).toHaveCount(0);
});

for (const look of ['light', 'dark'] as const) {
  test(`metrics work for everyone on a small phone, ${look}`, async ({ page, call }) => {
    await call('SignIn', { email: 'admin@example.com', password: 'correct horse' });
    await page.setViewportSize({ width: 360, height: 800 });
    await page.emulateMedia({ colorScheme: look, reducedMotion: 'reduce' });
    await page.goto('/app/settings');
    await page.getByRole('link', { name: 'Open metrics' }).click();
    await expect(page.getByRole('region', { name: 'CPU' })).toContainText(LIVE);
    await page.waitForTimeout(300);
    expect.soft(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
    expect.soft(await barriers(page)).toEqual([]);
  });
}

test('the first page shows the admin how full the server is', async ({ page, call }) => {
  await call('SignIn', { email: 'admin@example.com', password: 'correct horse' });
  await page.goto('/app');
  const server = page.getByRole('region', { name: 'This server' });
  await expect(server.getByRole('definition')).toHaveText([/%of \d+ cores?$/, /% ?.+ of .+B$/, /% ?.+ of .+B$/]);
  await page.setViewportSize({ width: 360, height: 800 });
  await page.waitForTimeout(300);
  expect.soft(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
  expect.soft(await barriers(page)).toEqual([]);
  await server.getByRole('link', { name: 'See all metrics' }).click();
  await expect(page.getByRole('heading', { name: 'Metrics' })).toBeVisible();
});

test('metrics are only for the admin', async ({ app }) => {
  await expect(app.getByRole('link', { name: 'Metrics' })).toHaveCount(0);
  await expect(app.getByRole('region', { name: 'This server' })).toHaveCount(0);
  await app.goto('/app/metrics');
  await said(app, 'Your role doesn’t include this page.');
});
