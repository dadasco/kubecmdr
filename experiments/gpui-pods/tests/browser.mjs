import { createRequire } from "node:module";
import { resolve } from "node:path";
import assert from "node:assert/strict";
const { chromium } = createRequire(
  resolve("../../target/browser/package.json"),
)("playwright-core");
const browser = await chromium.launch({ channel: "chrome" });
const url = process.env.PODS_URL || "http://127.0.0.1:4190/";
try {
  const page = await browser.newPage({
    viewport: { width: 1200, height: 800 },
  });
  let state;
  const errors = [];
  page.on("pageerror", (err) => errors.push(err.message));
  page.on("console", (m) => {
    const s = m.text();
    if (s.startsWith("pods:")) state = JSON.parse(s.slice(5));
    else if (m.type() === "error") console.log(s.slice(0, 200));
  });
  const wait = async (test) => {
    for (let i = 0; i < 80; i++) {
      if (test(state)) return;
      await page.waitForTimeout(100);
    }
    throw Error(JSON.stringify({ state, errors }));
  };
  await page.goto(url + "?test&count=10000");
  await wait((s) => s?.rows === 10000);
  await page.waitForTimeout(500);
  const snap = async (name) => {
    await page.waitForTimeout(200);
    await page.screenshot({ path: "../../target/pods-" + name + ".png" });
  };
  await snap("wide");
  await page.mouse.click(545, 64);
  await page.keyboard.type("000007");
  await wait((s) => s?.rows === 1);
  await page.mouse.click(260, 123);
  await wait((s) => s?.uid === "fixture-7");
  await snap("selected");
  await page.mouse.click(545, 64);
  await page.keyboard.press("Escape");
  await wait((s) => s?.rows === 10000);
  await page.mouse.click(250, 98);
  await wait((s) => s?.desc);
  await page.mouse.move(430, 220);
  await page.mouse.wheel(0, 500);
  await page.waitForTimeout(200);
  assert.ok(state.first > 0);
  assert.equal(state.uid, "fixture-7");
  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForTimeout(400);
  await page.mouse.move(158, 200);
  await page.mouse.wheel(340, 0);
  await snap("horizontal");
  await page.mouse.click(22, 64);
  await wait((s) => s?.overlay);
  await snap("narrow");
  await page.keyboard.press("Escape");
  await wait((s) => !s?.overlay);
  assert.deepEqual(errors, []);
  console.log("PASS", state);
} finally {
  await browser.close();
}
