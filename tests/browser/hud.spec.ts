import { test, expect } from '@playwright/test';
import { readFileSync } from 'node:fs';
const example = JSON.parse(readFileSync(new URL('../../schemas/example.json', import.meta.url), 'utf8'));
const token = 'a'.repeat(64);
async function connected(page: import('@playwright/test').Page) {
  await page.addInitScript(({ token }) => {
    localStorage.setItem('hud.preferences', JSON.stringify({ address: '127.0.0.1:47631', font_scale: 1, gpu_id: '', network_id: '' }));
    sessionStorage.setItem('hud.token', token);
  }, { token });
  await page.routeWebSocket('ws://127.0.0.1:47631/ws', ws => {
    ws.onMessage(message => {
      const auth = JSON.parse(String(message));
      expect(auth).toEqual({ type: 'authenticate', version: 1, token });
      ws.send(JSON.stringify({ type: 'welcome', version: 1, session_id: example.sample.session_id, sample_interval_ms: 1000 }));
      ws.send(JSON.stringify(example));
    });
  });
  await page.goto('/');
  await expect(page.getByText('遥测正常')).toBeVisible();
}
for (const viewport of [{ width: 1280, height: 720 }, { width: 640, height: 360 }, { width: 360, height: 640 }]) {
  test(`HUD layout ${viewport.width}x${viewport.height}`, async ({ page }) => {
    await page.setViewportSize(viewport); await connected(page);
    await expect(page.getByRole('heading', { name: 'GPU', exact: true })).toBeVisible();
    await expect(page.getByText('32.8', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'AMD' }).click();
    await expect(page.getByText('AMD Radeon Graphics')).toBeVisible();
    const overflow = await page.evaluate(() => ({ x: document.documentElement.scrollWidth > innerWidth, y: document.documentElement.scrollHeight > innerHeight }));
    expect(overflow.x).toBe(false);
    expect(overflow.y).toBe(false);
    await page.screenshot({ path: `artifacts/hud-${viewport.width}x${viewport.height}.png`, fullPage: true });
    await page.getByRole('button', { name: '切换浅色模式' }).click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    await expect(page.getByRole('button', { name: '连接设置：实时', exact: true })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)).toBe(false);
    await page.screenshot({ path: `artifacts/hud-light-${viewport.width}x${viewport.height}.png`, fullPage: true });
    await page.getByRole('button', { name: '连接设置' }).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await expect(page.getByLabel('外观')).toHaveValue('light');
  });
}
test('offline startup, settings persistence and invalid token', async ({ page }) => {
  await page.goto('/'); await expect(page.getByRole('dialog')).toBeVisible();
  await page.getByLabel('电脑地址').fill('192.168.1.2'); await page.getByLabel('访问令牌').fill('wrong');
  await page.getByRole('button', { name: '保存并连接' }).click(); await expect(page.getByRole('alert')).toContainText('64');
  await page.getByLabel('访问令牌').fill(token);
  await page.getByRole('button', { name: '保存并连接' }).click();
  await page.getByRole('button', { name: '连接设置' }).click(); await expect(page.getByLabel('电脑地址')).toHaveValue('192.168.1.2');
  await page.reload(); await page.getByRole('button', { name: '连接设置' }).click(); await expect(page.getByLabel('访问令牌')).toHaveValue(token);
});
test('authentication failure stops automatic retries', async ({ page }) => {
  let attempts = 0;
  await page.addInitScript(({ token }) => { localStorage.setItem('hud.preferences', JSON.stringify({ address: 'pc' })); sessionStorage.setItem('hud.token', token); }, { token });
  await page.routeWebSocket('ws://pc:47631/ws', ws => { attempts++; ws.onMessage(() => ws.send(JSON.stringify({ type: 'error', code: 'authentication_failed', message: 'Invalid token' }))); });
  await page.goto('/'); await expect(page.getByRole('button', { name: '连接设置：令牌错误', exact: true })).toBeVisible();
  await page.waitForTimeout(1600); expect(attempts).toBe(1);
});
test('stale samples are visibly identified', async ({ page }) => {
  await connected(page); await expect(page.getByText('数据过期 / 等待连接')).toBeVisible({ timeout: 7000 });
  await expect(page.getByText('32.8', { exact: true })).toBeVisible();
});

test('theme persists offline without a configured host', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: '关闭设置' }).click();
  await page.getByRole('button', { name: '切换浅色模式' }).click();
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await expect(page.getByLabel('外观')).toHaveValue('light');
  await page.getByRole('button', { name: '关闭设置' }).click();
  await page.getByRole('button', { name: '切换深色模式' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
});
