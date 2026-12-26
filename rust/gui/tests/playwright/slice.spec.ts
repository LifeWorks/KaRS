// The Phase 15a slice in a browser: errors while editing, a simulation
// paused and continued, the plot. The scenarios follow the old UI's
// tests/playwright/procedure.spec.ts ("editor", "Simulation, plot").
import { test, expect, type Page } from '@playwright/test';

async function setModel(page: Page, text: string) {
  await page.getByLabel('model').fill(text);
}

test('editor errors', async ({ page }) => {
  await page.goto('/');
  // the default model (abc.ka) parses
  await expect(page.locator('#diagnostics li.ok')).toHaveText('no error');
  await setModel(page, "%agent: A(x{u p)\n%init: 10 A()\n");
  await expect(page.locator('#diagnostics li.error').first()).toContainText("[model.ka:1:");
  await expect(page.locator('#diagnostics li.error').first()).toContainText("missing '}'");
  await expect(page.locator('#start')).toBeDisabled();
  // a compilation error, located
  await setModel(page, "%agent: A(x)\n%init: 10 B()\n");
  await expect(page.locator('#diagnostics li.error').first()).toContainText("[model.ka:2:");
  await setModel(page, "%agent: A(x{u p})\n%init: 10 A()\n%obs: 'a' |A(x{u})|\n");
  await expect(page.locator('#diagnostics li.ok')).toHaveText('no error');
  await expect(page.locator('#start')).toBeEnabled();
});

test('simulation and plot', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('#diagnostics li.ok')).toHaveText('no error');
  await page.locator('#seed').fill('1');
  await page.locator('#pause-condition').fill('[T] > 30');
  await page.locator('#start').click();
  await expect(page.locator('#continue')).toBeEnabled({ timeout: 60000 });
  await expect(page.locator('#progress')).toContainText('time 30.');
  const plot = page.getByRole('img', { name: 'plot' });
  await expect(plot.locator('polyline')).toHaveCount(4);
  await page.locator('#pause-condition').fill('[T] > 100');
  await page.locator('#continue').click();
  await expect(page.locator('#continue')).toBeEnabled({ timeout: 60000 });
  await expect(page.locator('#progress')).toContainText('time 100.');
  // 101 plot lines (T = 0..100): the polyline of each observable has a point per line
  const points = await plot.locator('polyline').first().getAttribute('points');
  expect(points?.split(' ').length).toBe(101);
  await page.getByLabel('Log Y').check();
  await expect(plot.locator('polyline')).toHaveCount(4);
  // hide an observable
  await page.getByLabel('Cpp').uncheck();
  await expect(plot.locator('polyline')).toHaveCount(3);
  await page.locator('#stop').click();
  await expect(plot.locator('polyline')).toHaveCount(0);
  await expect(page.locator('#start')).toBeEnabled();
});
