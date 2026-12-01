// Cấu hình Playwright cho test giao diện BookUp (chạy với dữ liệu giả, không cần Tauri).
// Trình duyệt: mặc định Chromium của Playwright (CI: `npx playwright install --with-deps chromium`).
// Ở máy Windows không muốn tải Chromium: đặt PW_CHANNEL=msedge (hoặc chrome) để dùng trình duyệt cài sẵn.
import { defineConfig } from '@playwright/test';

const channel = process.env.PW_CHANNEL || undefined;

export default defineConfig({
  testDir: '.',
  testMatch: /.*\.spec\.mjs$/,
  timeout: 45_000,
  expect: { timeout: 7_000 },
  fullyParallel: true,
  workers: process.env.CI ? 2 : undefined,
  retries: 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    channel,
    headless: true,
    viewport: { width: 1280, height: 800 },
    locale: 'vi-VN',
    trace: 'retain-on-failure',
  },
});
