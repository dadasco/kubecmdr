import { createRequire } from "node:module";
import { resolve, extname, sep } from "node:path";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { execFileSync } from "node:child_process";
const { chromium } = createRequire(resolve("target/browser/package.json"))(
  "playwright-core",
);
const root = resolve("target/site");
const server = createServer(async (req, res) => {
  try {
    let file = resolve(
      root,
      "." + new URL(req.url, "http://localhost").pathname,
    );
    if (file === resolve(root, "favicon.ico")) {
      res.writeHead(204);
      res.end();
      return;
    }
    if (!file.startsWith(root + sep)) throw Error();
    if (!extname(file)) file = resolve(file, "index.html");
    const bytes = await readFile(file);
    res.setHeader(
      "Content-Type",
      {
        ".js": "text/javascript",
        ".wasm": "application/wasm",
        ".css": "text/css",
        ".html": "text/html",
        ".svg": "image/svg+xml",
      }[extname(file)] || "application/octet-stream",
    );
    res.end(bytes);
  } catch {
    res.writeHead(404);
    res.end();
  }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const [kind, ...sizes] = process.argv.slice(2);
try {
  for (const n of sizes) {
    const browser = await chromium.launch({
      channel: "chrome",
      headless: true,
    });
    try {
      const page = await browser.newPage({
        viewport: { width: 1200, height: 800 },
      });
      const cdp = await browser.newBrowserCDPSession();
      async function stats() {
        const { processInfo } = await cdp.send("SystemInfo.getProcessInfo");
        const renderers = processInfo.filter((p) => p.type === "renderer");
        const kib = renderers.map((p) =>
          Number(
            execFileSync("ps", ["-o", "rss=", "-p", String(p.id)], {
              encoding: "utf8",
            }),
          ),
        );
        return {
          rssMiB: Math.round(Math.max(...kib) / 1024),
          cpu: renderers.reduce((a, p) => a + p.cpuTime, 0),
        };
      }
      const done = Promise.withResolvers();
      let entered = performance.now();
      const check = setInterval(async () => {
        try {
          if ((await stats()).rssMiB > 5120) done.resolve("RSS LIMIT");
        } catch {}
      }, 500);
      page.on("pageerror", (e) => {
        console.log(e.message.slice(0, 600));
        done.resolve("FAIL");
      });
      page.on("crash", () => done.resolve("CRASH"));
      page.on("console", (m) => {
        const text = m.text();
        if (text.startsWith("LOAD"))
          console.log(
            "navigationToLoad",
            Math.round(performance.now() - entered),
          );
        if (/^DONE|^FAIL/.test(text)) done.resolve(text);
        else if (m.type() === "error" || text.startsWith("LOAD"))
          console.log(text.slice(0, 800));
      });
      const timeout = setTimeout(() => done.resolve("TIMEOUT"), 90000);
      console.log(kind, n, browser.version());
      entered = performance.now();
      await page.goto(
        "http://127.0.0.1:" +
          server.address().port +
          "/" +
          kind +
          "/?" +
          n +
          (process.env.POD_STREAM ? "#stream" : ""),
      );
      const result = await done.promise;
      clearTimeout(timeout);
      clearInterval(check);
      console.log(result, await stats().catch(() => ({})));
      if (result.startsWith("DONE")) {
        await page.screenshot({
          path: resolve("target/" + kind + n + ".png"),
          timeout: 5000,
        });
        if (kind === "lab" && n === "1000") {
          await page.keyboard.type("000007");
          await page.waitForTimeout(300);
          await page.screenshot({ path: resolve("target/search.png") });
          await page.keyboard.press("Escape");
          await page.mouse.click(51, 140);
          await page.waitForTimeout(100);
          await page.mouse.click(50, 203);
          await page.mouse.click(1120, 30);
          await page.waitForTimeout(500);
          await page.screenshot({ path: resolve("target/selected.png") });
        }
      }
    } finally {
      await browser.close();
    }
  }
} finally {
  server.close();
}
