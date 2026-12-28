import { defineConfig } from 'playwright/test';

export default defineConfig({
  testDir: 'e2e',
  fullyParallel: true,
  // Each worker runs a server and a browser.
  workers: 3,
  forbidOnly: !!process.env.CI,
  timeout: 30_000,
  expect: { timeout: 7000 },
  reporter: 'list',
  use: { viewport: { width: 1280, height: 900 }, trace: 'retain-on-failure', permissions: ['clipboard-read', 'clipboard-write'] },
});
