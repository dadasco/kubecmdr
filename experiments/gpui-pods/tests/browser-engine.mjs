import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { rm } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";

const playwright = createRequire(resolve("../../target/browser/package.json"))(
  "playwright-core",
);

const homes = new WeakMap();
export async function launch(engine = process.env.GPUI_ENGINE || "chromium") {
  if (engine === "chromium")
    return playwright.chromium.launch({ channel: "chrome" });
  if (engine === "webkit") return playwright.webkit.launch();
  if (engine !== "firefox")
    throw new Error("Choose chromium, webkit or firefox");
  // Firefox also initializes platform support directories outside the
  // Playwright profile. Keep those files isolated in the temporary home.
  const home = mkdtempSync(join(tmpdir(), "gpui-firefox-"));
  try {
    // Give Firefox ordinary, disposable directories before macOS creates
    // permanent special folders for the temporary home.
    for (const dir of [
      "Downloads",
      "Documents",
      "Library/Application Support",
      "Library/Caches",
      "Library/Preferences",
    ]) {
      mkdirSync(join(home, dir), { recursive: true });
    }
    const browser = await playwright.firefox.launch({
      env: { ...process.env, HOME: home, CFFIXED_USER_HOME: home },
    });
    homes.set(browser, home);
    return browser;
  } catch (error) {
    await rm(home, { force: true, recursive: true, maxRetries: 5 });
    throw error;
  }
}

export async function close(browser) {
  if (!browser) return;
  try {
    await browser.close();
  } finally {
    const home = homes.get(browser);
    if (home) await rm(home, { force: true, recursive: true, maxRetries: 5 });
  }
}

// Playwright's WebKit screenshot preparation injects an inline stylesheet.
// Read the GPUI canvas directly in WebKit to preserve the app's strict CSP.
// The WebGL fallback in Firefox requires the browser's own screenshot path.
export async function capture(page, { path, clip } = {}) {
  const engine = page.context().browser().browserType().name();
  if (path && engine !== "chromium") {
    const dir = join(dirname(path), engine);
    mkdirSync(dir, { recursive: true });
    path = join(dir, basename(path));
  }
  if (engine !== "webkit") return page.screenshot({ path, clip });
  const data = await page.evaluate((clip) => {
    const source = document.querySelector("canvas");
    if (!source) throw new Error("Missing GPUI canvas");
    const box = source.getBoundingClientRect();
    const area = clip || box;
    const dest = document.createElement("canvas");
    dest.width = area.width;
    dest.height = area.height;
    const ctx = dest.getContext("2d");
    const dx = source.width / box.width,
      dy = source.height / box.height;
    ctx.drawImage(
      source,
      (area.x - box.x) * dx,
      (area.y - box.y) * dy,
      area.width * dx,
      area.height * dy,
      0,
      0,
      dest.width,
      dest.height,
    );
    return dest.toDataURL("image/png").split(",")[1];
  }, clip);
  const bytes = Buffer.from(data, "base64");
  if (path) writeFileSync(path, bytes);
  return bytes;
}
