import { defineConfig } from '@playwright/test';
export default defineConfig({
  testDir: './tests/browser', timeout: 25000, workers: 1,
  use: { baseURL: 'http://127.0.0.1:1420', headless: true, launchOptions: process.env.HUD_CHROMIUM_PATH ? { executablePath: process.env.HUD_CHROMIUM_PATH } : undefined },
  webServer: { command: 'npm run dev:web', url: 'http://127.0.0.1:1420', reuseExistingServer: !process.env.CI },
  reporter: [['list'], ['json', { outputFile: 'artifacts/browser-results.json' }]],
});
