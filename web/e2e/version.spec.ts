import { barriers, expect, said, test } from './test';

// The server here is built from source and may not look for releases, so
// what it says of them is made up.
const JUST = Math.floor(Date.now() / 1000) - 7200;
const base = { version: '1.1.0', newest: '1.1.0', checks: true, canInstall: true, checkedAt: String(JUST) };
const newer = { ...base, newest: '1.2.0', isNewer: true, notesUrl: 'https://github.com/gsoultan/short/releases/tag/v1.2.0' };

const admin = test.extend<{ says: { now: object; asked: string[] } }>({
  says: async ({ page, call }, use) => {
    await call('SignIn', { email: 'admin@example.com', password: 'correct horse' });
    const says = { now: base as object, asked: [] as string[] };
    await page.route(/\/short\.ShortService\/(Get|Check|Install)Version|SetAutoUpdate/, (route) => {
      const method = route.request().url().split('/').pop() as string;
      if (method !== 'GetVersion') says.asked.push(method);
      if (method === 'InstallVersion') says.now = { ...says.now, installing: true };
      if (method === 'SetAutoUpdate') says.now = { ...says.now, autoUpdate: route.request().postDataJSON().on ?? false };
      return route.fulfill({ json: says.now });
    });
    await use(says);
  },
});

admin('a new version is found and installed', async ({ page, says }) => {
  await page.goto('/app/settings');
  await expect(page.getByText('1.1.0, the newest version. Checked 2 hours ago.')).toBeVisible();
  says.now = newer;
  await page.getByRole('button', { name: 'Check for updates' }).click();
  await expect(page.getByText('1.2.0 is out. This server has 1.1.0.')).toBeVisible();
  await expect(page.getByRole('link', { name: 'What’s new' })).toHaveAttribute('href', newer.notesUrl);
  await expect(page.getByRole('navigation').getByRole('link', { name: 'Settings Update' })).toBeVisible();

  await page.getByRole('button', { name: 'Update now' }).click();
  await expect(page.getByText('Updating to 1.2.0.')).toBeVisible();
  says.now = { ...base, version: '1.2.0', newest: '' };
  await said(page, 'Updated to 1.2.0');
  expect(says.asked).toEqual(['CheckVersion', 'InstallVersion']);
});

admin('updates can be automatic', async ({ page, says }) => {
  await page.goto('/app/settings');
  const box = page.getByRole('switch', { name: 'Update automatically' });
  await expect(box).not.toBeChecked();
  await box.click({ force: true });
  await said(page, 'Saved');
  await expect(box).toBeChecked();
  expect(says.asked).toEqual(['SetAutoUpdate']);
});

for (const look of ['light', 'dark'] as const) {
  admin(`says what went wrong, on a small phone, ${look}`, async ({ page, says }) => {
    says.now = { ...newer, checkFailed: true, problem: 'the system could not install short_1.2.0_amd64.deb. Its log is in: journalctl -u short-update' };
    await page.setViewportSize({ width: 360, height: 800 });
    await page.emulateMedia({ colorScheme: look, reducedMotion: 'reduce' });
    await page.goto('/app/settings');
    await expect(page.getByText('The update didn’t work: the system could not')).toBeVisible();
    await page.waitForTimeout(300);
    expect.soft(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
    expect.soft(await barriers(page)).toEqual([]);
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/version-${look}.png`, fullPage: true });
  });
}

test('a server built from source says so', async ({ page, call }) => {
  await call('SignIn', { email: 'admin@example.com', password: 'correct horse' });
  await page.goto('/app/settings');
  await expect(page.getByText('Built from source. UPDATE_URL is 0')).toBeVisible();
  await expect(page.getByRole('switch', { name: 'Update automatically' })).toBeDisabled();
});
