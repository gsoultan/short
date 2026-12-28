import { type APIResponse, test as base, expect, type Page } from 'playwright/test';
import AXE from 'axe-core';
import { type Stack, start } from './server';

let people = 0;

export type Call = (method: string, body?: object) => Promise<any>;

interface Fixtures {
  page: Page;
  /** Signed in as someone new, on the list of links. */
  app: Page;
  /** Call the API as the page's account. */
  call: Call;
}

export const test = base.extend<Fixtures, { stack: Stack }>({
  stack: [
    async ({}, use, info) => {
      const stack = await start(23_000 + info.parallelIndex);
      await use(stack);
      await stack.stop();
    },
    { scope: 'worker' },
  ],
  baseURL: ({ stack }, use) => use(stack.url),
  // Limits count by address, so each test comes from its own.
  extraHTTPHeaders: async ({}, use) => use({ 'x-forwarded-for': `100.${process.pid % 200}.${++people}.1` }),
  page: async ({ page }, use) => {
    const problems: string[] = [];
    page.on('pageerror', (e) => problems.push(e.message));
    page.on('console', (m) => {
      if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) problems.push(m.text());
    });
    await use(page);
    expect(problems, 'errors in the browser').toEqual([]);
  },
  call: ({ page }, use) =>
    use(async (method, body = {}) => {
      const r: APIResponse = await page.request.post(`/short.ShortService/${method}`, { data: body });
      expect(r.ok(), `${method}: ${await r.text()}`).toBe(true);
      return r.json();
    }),
  app: async ({ page, call }, use, info) => {
    await call('SignUp', { email: `p${info.workerIndex}-${people}-${Date.now()}@example.com`, password: 'correct horse' });
    await page.goto('/app');
    await expect(page.getByRole('heading', { name: 'Links' })).toBeVisible();
    await use(page);
  },
});

export { expect };

export const said = (page: Page, text: string | RegExp) => expect(page.getByRole('alert').filter({ hasText: text })).toBeVisible();

/** Pick an option of a Mantine Select. */
export async function pick(page: Page, label: string, option: string) {
  await page.getByRole('combobox', { name: label, exact: true }).click();
  await page.getByRole('option', { name: option, exact: true }).click();
}

/** What keeps some people from using the page as it is now. */
export const barriers = (page: Page) =>
  page.evaluate(async (src) => {
    // The page's policy allows no scripts but its own, so this runs from here.
    const axe = new Function(`${src}; return axe;`)();
    const { violations } = await axe.run(document, { runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] });
    return violations.map((v: any) => `${v.id}: ${v.nodes.map((n: any) => n.html.slice(0, 160)).slice(0, 3).join(' | ')}`);
  }, AXE.source);
