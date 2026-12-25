import { createRequire } from "node:module";
import { resolve } from "node:path";
const pw = createRequire(resolve("../../target/browser/package.json"))(
  "playwright-core",
);
const url = process.env.PODS_URL || "http://127.0.0.1:4190/";
for (const name of ["firefox", "webkit", "chromium"]) {
  let browser;
  try {
    browser = await pw[name].launch(
      name === "chromium" ? { channel: "chrome" } : {},
    );
    const page = await browser.newPage({
      viewport: { width: 1200, height: 800 },
    });
    let state;
    const errors = [];
    page.on("pageerror", (err) => errors.push(err.message.slice(0, 200)));
    page.on("console", (m) => {
      const s = m.text();
      if (s.startsWith("pods:")) state = JSON.parse(s.slice(5));
      else if (m.type() === "error") errors.push(s.slice(0, 180));
    });
    await page.goto(url + "?test&count=1000", {
      waitUntil: "commit",
      timeout: 10000,
    });
    await page.waitForTimeout(2500);
    if (!state) console.log(name, "initial errors", errors.slice(0, 4));
    await page.mouse.click(545, 64);
    await page.keyboard.type("000007");
    await page.waitForTimeout(300);
    await page.mouse.click(260, 123);
    await page.waitForTimeout(400);
    await page.screenshot({ path: "../../target/pods-" + name + ".png" });
    const tree = await page.locator("body").ariaSnapshot({ timeout: 2000 });
    const pass =
      state?.uid === "fixture-7" && state?.tab === "Overview" && !errors.length;
    console.log(
      name,
      browser.version(),
      pass ? "PASS" : "FAIL",
      state?.rows,
      tree.slice(0, 135),
      errors.slice(0, 3),
    );
    if (!pass) process.exitCode = 1;
  } catch (e) {
    console.error(name, String(e).slice(0, 1700));
    process.exitCode = 1;
  } finally {
    await browser?.close();
  }
}
