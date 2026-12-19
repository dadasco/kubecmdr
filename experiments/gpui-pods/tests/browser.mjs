import { launch, capture, close } from "./browser-engine.mjs";
import assert from "node:assert/strict";
const browser = await launch();

const url = process.env.PODS_URL || "http://127.0.0.1:4173/";
try {
  const page = await browser.newPage({
    viewport: { width: 1200, height: 800 },
  });
  // Spy only on this test page. Never read or change the system clipboard.
  await page.addInitScript(() => {
    window.copied = [];
    Object.defineProperty(navigator, "clipboard", {
      value: {
        writeText: async (text) => {
          window.copied.push(text);
        },
      },
    });
  });
  let state;
  const errors = [];
  page.on("pageerror", (err) => errors.push(err.message));
  page.on("console", (m) => {
    const s = m.text();
    if (s.startsWith("pods:")) state = JSON.parse(s.slice(5));
    else if (m.type() === "error") errors.push(s.slice(0, 200));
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
    await capture(page, { path: "../../target/pods-" + name + ".png" });
  };
  await snap("wide");
  await page.mouse.click(545, 64);
  await page.keyboard.type("000007");
  await page.keyboard.press("Control+c");
  await page.keyboard.press("Control+x");
  assert.deepEqual(await page.evaluate(() => window.copied), []);
  await page.keyboard.press("Control+a");
  await page.keyboard.press("Control+c");
  assert.deepEqual(await page.evaluate(() => window.copied), ["000007"]);
  await page.keyboard.press("End");
  await wait((s) => s?.rows === 1);
  await page.mouse.click(260, 123);
  await wait((s) => s?.uid === "fixture-7");
  await snap("selected");
  for (const [tab, x] of Object.entries({
    Containers: 340,
    Networking: 427,
    Storage: 509,
    Scheduling: 587,
    Events: 658,
    Metrics: 722,
    Logs: 777,
    YAML: 874,
  })) {
    await page.mouse.click(x, 535);
    await wait((s) => s.tab === tab);
    if (tab === "YAML") await snap("yaml");
  }
  await page.mouse.click(826, 535);
  await page.waitForTimeout(100);
  assert.equal(state.tab, "YAML");
  await page.mouse.click(1140, 496);
  await wait((s) => s.expanded);
  await page.mouse.click(1140, 106);
  await wait((s) => !s.expanded);
  await page.waitForTimeout(100);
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
  for (const width of [910, 911, 1440, 1200]) {
    await page.setViewportSize({ width, height: width === 1440 ? 900 : 800 });
    await snap(String(width));
  }
  const scenario = async (name, rows = 50) => {
    state = null;
    await page.goto(url + "?test&count=50&scenario=" + name);
    await wait((s) => s?.scenario === name && s.rows === rows);
    await page.waitForTimeout(300);
  };
  await scenario("stale");
  await page.mouse.click(260, 143);
  await wait((s) => s.tab === "Overview");
  await page.mouse.click(1106, 496);
  await wait((s) => s.stale);
  await snap("stale");
  await page.mouse.click(1106, 496);
  await wait((s) => !s.stale);
  await page.mouse.click(1163, 66);
  await wait((s) => s.scenario === "live");
  assert.equal(state.uid, "fixture-0");
  await page.mouse.click(265, 124);
  await wait((s) => s.uid === "fixture-0");
  await page.mouse.click(265, 22);
  await page.waitForTimeout(200);
  await page.mouse.click(268, 91);
  await wait((s) => s.gke && !s.uid && !s.tab);
  await page.mouse.click(265, 124);
  await wait((s) => s.tab === "Overview");
  await page.mouse.click(721, 535);
  await wait((s) => s.tab === "Metrics");
  await snap("gke");
  for (const name of ["empty", "error", "expired", "denied"]) {
    await scenario(name, name === "denied" ? 50 : 0);
    await snap(name);
    await page.mouse.click(1156, 66);
    await wait(
      (s) =>
        s.generation === 2 &&
        s.rows === (name === "empty" ? 0 : 50) &&
        s.scenario === (name === "denied" ? "denied" : "live"),
    );
  }
  await scenario("namespace-denied");
  await page.mouse.click(378, 62);
  await page.waitForTimeout(100);
  await page.keyboard.type("team-07");
  await snap("namespace");
  await page.keyboard.press("Enter");
  await snap("nsresult");
  await wait((s) => s.rows === 1);
  await page.keyboard.type("team-08");
  await page.keyboard.press("Enter");
  await wait((s) => s.rows === 2);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(150);
  await page.mouse.click(258, 124);
  await wait((s) => s.uid === "fixture-7");
  state = null;
  await page.goto(url + "?test&count=1&scenario=replacement");
  await wait((s) => s?.scenario === "replacement");
  await page.waitForTimeout(300);
  await page.mouse.click(260, 124);
  await wait((s) => s.scenario === "live" && !s.uid && !s.tab);
  await page.mouse.click(260, 124);
  await wait((s) => s.uid === "fixture-0-replacement");
  const tick = state.tick;
  await wait((s) => s.tick > tick + 2);
  assert.equal(state.uid, "fixture-0-replacement");
  await page.mouse.click(1156, 66);
  await wait((s) => s.generation === 2);
  assert.equal(state.uid, "fixture-0-replacement");
  state = null;
  await page.goto(url + "?test&count=100000");
  await wait((s) => s?.rows === 100000);
  await page.waitForTimeout(500);
  await page.mouse.click(250, 98);
  await wait((s) => s?.desc);
  await page.mouse.click(545, 64);
  await page.keyboard.type("api-09");
  await wait((s) => s?.rows === 10000);
  await page.keyboard.type("999");
  await wait((s) => s?.rows === 10);
  await page.keyboard.press("Backspace");
  await wait((s) => s?.rows === 100);
  await page.keyboard.type("9x");
  await wait((s) => s?.rows === 0);
  await page.keyboard.press("Backspace");
  await wait((s) => s?.rows === 10 && s.desc);
  await page.keyboard.type("9");
  await wait((s) => s?.rows === 1);
  await page.mouse.click(260, 123);
  await wait((s) => s.uid === "fixture-99999" && s.tab === "Overview");
  await snap("large");
  await page.keyboard.press("Escape");
  await wait((s) => !s.uid);
  await page.keyboard.press("ArrowDown");
  await wait((s) => s.uid === "fixture-99999");
  assert.deepEqual(errors, []);
  console.log("PASS", state);
} finally {
  await close(browser);
}
