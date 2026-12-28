import { readFile } from 'node:fs/promises';
import { expect, pick, said, test } from './test';

test('the front page shortens a link without an account', async ({ page, stack }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Shorten' }).click();
  await expect(page.getByText('Paste a link to shorten.')).toBeVisible();
  await expect(page.getByLabel('Long URL')).toBeFocused();
  await page.getByLabel('Long URL').fill('https://unsafe.example/x');
  await page.getByRole('button', { name: 'Shorten' }).click();
  await expect(page.getByRole('alert')).toHaveText('That address was reported as unsafe, so it can’t be shortened.');
  await page.getByLabel('Long URL').fill('example.com/hello');
  await page.getByLabel(/Custom alias/).fill('front-page');
  await page.getByRole('button', { name: 'Shorten' }).click();
  const made = page.getByRole('region', { name: 'Your new link' });
  await expect(made.getByText(/\/front-page$/)).toBeVisible();
  await made.getByRole('button', { name: 'Copy' }).click();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(`${stack.url}/front-page`);
  const go = await stack.visit('/front-page');
  expect(go.headers.get('location')).toBe('https://example.com/hello');
  const file = page.waitForEvent('download');
  await made.getByRole('button', { name: 'Download QR' }).click();
  expect((await file).suggestedFilename()).toBe('front-page.svg');
});

test('an account is needed, and people come back to where they were going', async ({ page }) => {
  await page.goto('/app/settings');
  await expect(page).toHaveURL(/sign-in\?next=%2Fapp%2Fsettings/);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByText('Enter an email address')).toBeVisible();
  await page.getByRole('button', { name: 'Create an account' }).click();
  await page.getByLabel('Email').fill('new@example.com');
  await page.getByRole('textbox', { name: 'Password' }).fill('short');
  await page.getByRole('button', { name: 'Create account' }).click();
  await expect(page.getByText('Use at least 10 characters.')).toBeVisible();
  await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
  await page.getByRole('button', { name: 'Create account' }).click();
  await expect(page.getByText('new@example.com')).toBeVisible();
  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(page.getByRole('heading', { name: /Shorter links/ })).toBeVisible();

  await page.goto('/app/sign-in?next=https://evil.example');
  await page.getByLabel('Email').fill('new@example.com');
  await page.getByRole('textbox', { name: 'Password' }).fill('wrong');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await said(page, /password/i);
  await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByText('Nothing here yet')).toBeVisible();
  await expect(page).toHaveURL(/\/app$/);
});

test('make, change, delete and bring back a link', async ({ app, stack }) => {
  await expect(app.getByText('Nothing here yet')).toBeVisible();
  await app.getByRole('button', { name: 'Options' }).click();
  await app.getByLabel('Paste a long link').fill('https://example.com/one');
  await app.getByLabel('Custom ending').fill('a b');
  await app.getByRole('button', { name: 'Shorten' }).click();
  await expect(app.getByText('Use 3 to 32 letters')).toBeVisible();
  await app.getByLabel('Custom ending').fill('sale');
  await pick(app, 'Stops working', 'On a date');
  await app.getByLabel('Last day').fill('2098-01-31');
  await app.getByRole('textbox', { name: 'Password' }).fill('open me');
  await app.getByRole('button', { name: 'Shorten' }).click();
  await expect(app.getByRole('region', { name: 'Your new link' }).getByText(/\/sale$/)).toBeVisible();
  const row = app.getByRole('row').filter({ hasText: '/sale' });
  await expect(row).toContainText('Expires Jan 31, 2098');

  // The name is taken now, which only the server knows.
  await app.getByRole('button', { name: 'Options' }).click();
  await app.getByLabel('Paste a long link').fill('https://example.com/two');
  await app.getByLabel('Custom ending').fill('sale');
  await app.getByRole('button', { name: 'Shorten' }).click();
  await expect(app.getByText('is taken. Try another name.')).toBeVisible();
  await expect(app.getByLabel('Custom ending')).toBeFocused();

  // The visitor's password page.
  await app.getByRole('button', { name: 'Dismiss' }).click();
  const visitor = await app.context().newPage();
  await visitor.goto('/sale');
  await visitor.getByRole('textbox').fill('wrong');
  await visitor.getByRole('button').click();
  await expect(visitor.getByText('That password doesn’t match.')).toBeVisible();
  await visitor.close();

  await row.getByRole('button', { name: /^Edit/ }).click();
  const edit = app.getByRole('dialog', { name: 'Edit link' });
  await edit.getByLabel('Goes to').fill('https://example.com/changed');
  await edit.getByLabel('Ask for a password').uncheck();
  await edit.getByLabel('Stops working after').fill('');
  await edit.getByRole('button', { name: 'Save changes' }).click();
  await said(app, /^Saved/);
  await expect(row).toContainText('Active');
  expect((await stack.visit('/sale')).headers.get('location')).toBe('https://example.com/changed');

  await row.getByRole('button', { name: /^Edit/ }).click();
  await edit.getByRole('button', { name: 'Delete link' }).click();
  await said(app, /^Deleted/);
  await expect(row).toHaveCount(0);
  expect((await stack.visit('/sale')).status).toBe(404);
  await app.getByRole('button', { name: 'Undo' }).click();
  await expect(row).toBeVisible();
  expect((await stack.visit('/sale')).status).toBe(302);
});

test('find links, and see more of them', async ({ app, call }) => {
  const links = Array.from({ length: 60 }, (_, i) => ({ url: `https://example.com/page-${i}`, alias: `find-${i}` }));
  await call('ImportLinks', { links });
  await app.reload();
  const rows = app.getByRole('row');
  await expect(rows).toHaveCount(51);
  await app.getByRole('button', { name: 'Show more links' }).click();
  await expect(rows).toHaveCount(61);
  await app.getByLabel('Search links').fill('page-59');
  await expect(rows).toHaveCount(2);
  await expect(app).toHaveURL(/q=page-59/);
  await app.getByText('Blocked', { exact: true }).last().click();
  await expect(app.getByText('No links match.')).toBeVisible();
  await app.getByRole('button', { name: 'Show all links' }).click();
  await expect(rows).toHaveCount(61);
});

test('rules, split and clicks', async ({ app, call, stack }) => {
  const { id } = await call('ShortenLink', { url: 'https://main.example', alias: 'routed' });
  await app.goto(`/app/links/${id}`);
  await expect(app.getByText('No clicks in this period', { exact: true }).first()).toBeVisible();
  await app.getByRole('link', { name: 'Where it goes' }).click();
  await app.getByRole('button', { name: 'Add a rule' }).click();
  await app.getByRole('button', { name: 'Save changes' }).click();
  await expect(app.getByText('Enter the address to send them to.')).toBeVisible();
  await app.getByLabel('Address for rule 1').fill('https://id.example');
  await app.getByRole('button', { name: 'Save changes' }).click();
  await expect(app.getByText('Choose a country or a device.')).toBeVisible();
  await pick(app, 'Country for rule 1', 'Indonesia');
  await app.getByRole('button', { name: 'Split between more addresses' }).click();
  await app.getByLabel('Address 2', { exact: true }).fill('https://unsafe.example');
  await app.getByRole('button', { name: 'Save changes' }).click();
  await expect(app.getByText('reported as unsafe')).toBeVisible();
  await expect(app.getByLabel('Address 2', { exact: true })).toBeFocused();
  await app.getByLabel('Address 2', { exact: true }).fill('https://b.example');
  await app.getByLabel('Weight').nth(1).fill('3');
  await expect(app.getByText('75% go to')).toBeVisible();
  await pick(app, 'Visitor’s country', 'Indonesia');
  await expect(app.getByText('Goes to id.example')).toBeVisible();
  await app.getByRole('button', { name: 'Save changes' }).click();
  await said(app, /^Saved/);

  for (let i = 0; i < 12; i++) await stack.visit('/routed', { ip: `${i < 5 ? 36 : 200}.1.1.${i}`, referer: 'https://news.example/' });
  await expect(async () => {
    await app.goto(`/app/links/${id}`);
    await app.reload();
    await expect(app.getByText('Busiest day:')).toContainText('12 clicks', { timeout: 1500 });
  }).toPass();
  const landed = app.locator('section').filter({ hasText: 'Where people landed' });
  await expect(landed.getByRole('listitem').first()).toContainText(/Indonesia.*id\.example.*5 42%/s);
  await expect(app.getByText('news.example')).toBeVisible();
  await app.getByText('Table', { exact: true }).click();
  await expect(app.getByRole('row')).toHaveCount(31);
  await app.getByText('7 days', { exact: true }).click();
  await expect(app.getByRole('row')).toHaveCount(8);
});

test('import and export', async ({ app, call }) => {
  await call('ShortenLink', { url: 'https://example.com', alias: 'mine-already' });
  await app.getByRole('link', { name: 'Import or export' }).click();
  const choose = async (name: string, text: string) => {
    const chooser = app.waitForEvent('filechooser');
    await app.getByRole('button', { name: 'Choose a CSV file' }).click();
    await (await chooser).setFiles({ name, mimeType: 'text/csv', buffer: Buffer.from(text) });
  };
  await choose('wrong.csv', 'address\nhttps://example.com');
  await expect(app.getByText('wrong.csv has no url column')).toBeVisible();
  const rows = Array.from({ length: 450 }, (_, i) => `https://example.com/${i},bulk-${i},2098-05-01`);
  await choose('many.csv', ['url,ending,expires', ...rows, 'http://10.0.0.1,,', 'https://example.com,mine-already,'].join('\n'));
  await expect(app.getByText('has 452 rows. 451 can be imported, 1 can’t.')).toBeVisible();
  await app.getByText('Needs fixing (1)').click();
  await expect(app.getByRole('list', { name: 'Rows in the file' })).toContainText('private network');
  await app.getByRole('button', { name: 'Import 451 links' }).click();
  await expect(app.getByText('450 links imported, 2 skipped')).toBeVisible();
  const skipped = app.waitForEvent('download');
  await app.getByRole('button', { name: 'Download the skipped rows' }).click();
  const text = await readFile(await (await skipped).path(), 'utf8');
  expect(text).toMatch(/private network/);
  expect(text).toMatch(/mine-already is taken/);

  const all = app.waitForEvent('download');
  await app.getByRole('button', { name: 'Download 451 links' }).click();
  const lines = (await readFile(await (await all).path(), 'utf8')).trim().split('\r\n');
  expect(lines).toHaveLength(452);
  expect(lines[1]).toMatch(/^https:\/\/example\.com\/449,bulk-449,localhost:\d+,2098-05-01,0$/);
});

test('an import goes on after an answer that got lost', async ({ app, call, context }) => {
  await app.goto('/app/import');
  const file = 'url,ending\nhttps://example.com/1,\nhttps://example.com/2,\n';
  await app.locator('input[type=file]').setInputFiles({ name: 'two.csv', mimeType: 'text/csv', buffer: Buffer.from(file) });
  let tries = 0;
  await context.route('**/ImportLinks', async (route) => {
    if (++tries > 1) return route.continue();
    await route.fetch();
    return route.abort();
  });
  await app.getByRole('button', { name: 'Import 2 links' }).click();
  await expect(app.getByText('2 links imported')).toBeVisible({ timeout: 15_000 });
  expect((await call('ListLinks')).links).toHaveLength(2);
});
