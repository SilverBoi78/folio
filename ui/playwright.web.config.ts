import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: 'e2e-web',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? 'github' : 'list',
  timeout: 45_000,
  outputDir: 'test-results-web',
  use: {
    baseURL: 'http://localhost:4180',
    trace: 'retain-on-failure',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'firefox', use: { ...devices['Desktop Firefox'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
  webServer: {
    command: 'node e2e-web/server.mjs',
    url: 'http://localhost:4180',
    reuseExistingServer: !process.env.CI,
    timeout: 300_000,
  },
});
