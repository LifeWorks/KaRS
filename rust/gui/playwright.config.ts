// Playwright for the Rust GUI (Phase 15, docs/rust-rewrite/GUI.md): the
// front end served by kappa-gui-server (browser build), headless Chromium.
// From rust/gui: `npx playwright test` (KAPPA_GUI_SERVER: the server binary,
// default target/release/kappa-gui-server; the front end must be built:
// `trunk build --release` in frontend/).
import { defineConfig, devices } from '@playwright/test';

const port = 12346;
const server = process.env.KAPPA_GUI_SERVER ?? 'target/release/kappa-gui-server';

export default defineConfig({
  testDir: './tests/playwright',
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: [['list']],
  use: { baseURL: `http://127.0.0.1:${port}`, trace: 'retain-on-failure' },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
  webServer: {
    command: `${server} --port ${port} --dist frontend/dist`,
    url: `http://127.0.0.1:${port}/index.html`,
    reuseExistingServer: false,
  },
});
