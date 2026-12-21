import { createRequire } from "node:module";
import { resolve } from "node:path";
import { spawn, execFileSync } from "node:child_process";
import { createInterface } from "node:readline";
const { chromium } = createRequire(
  resolve("../../target/browser/package.json"),
)("playwright-core");
const [platform, ui, ...sizes] = process.argv.slice(2);
const target = process.env.CARGO_TARGET_DIR || resolve("target");
const isGpui = ui === "gpui";
const url = isGpui ? "http://127.0.0.1:4173/" : "http://127.0.0.1:4191/";
function rss(pids) {
  const lines = execFileSync("ps", ["-p", pids.join(","), "-o", "rss="], {
    encoding: "utf8",
  });
  return lines
    .trim()
    .split(/\s+/)
    .map((s) => Number(s) / 1024);
}
for (const size of sizes) {
  const n = Number(size),
    data = { platform, ui, n };
  const done = Promise.withResolvers();
  let start = performance.now(),
    peak = 0,
    cpu = 0,
    bytes = 0;
  function message(text) {
    if (text.startsWith("LOAD ")) {
      data.coldMs = Math.round(performance.now() - start);
      Object.assign(data, JSON.parse(text.slice(5)));
    }
    if (text.startsWith("INTERIM "))
      Object.assign(data, JSON.parse(text.slice(8)));
    if (text.startsWith("DONE ")) done.resolve(JSON.parse(text.slice(5)));
    if (text.startsWith("FAIL ")) done.resolve({ error: text });
  }
  let sample, close, run;
  if (platform === "Chrome") {
    const browser = await chromium.launch({ channel: "chrome" });
    const page = await browser.newPage({
      viewport: { width: 1200, height: 800 },
    });
    const cdp = await browser.newBrowserCDPSession();
    page.on("pageerror", (err) =>
      done.resolve({ error: err.message.slice(0, 120) }),
    );
    page.on("crash", () => done.resolve({ error: "crash" }));
    page.on("console", (m) => message(m.text()));
    page.on("response", async (r) => {
      bytes += Number((await r.allHeaders())["content-length"] || 0);
    });
    sample = async () => {
      const { processInfo } = await cdp.send("SystemInfo.getProcessInfo");
      const renderers = rss(
        processInfo.filter((p) => p.type === "renderer").map((p) => p.id),
      );
      if (Math.max(...renderers) > 5120)
        done.resolve({ error: "renderer > 5 GiB" });
      cpu = processInfo.reduce((sum, p) => sum + p.cpuTime, 0);
      return rss(processInfo.map((p) => p.id)).reduce((a, b) => a + b, 0);
    };
    run = () =>
      page
        .goto(url + (isGpui ? "?bench&count=" : "?") + n, { timeout: 90000 })
        .catch((e) => done.resolve({ error: e.message }));
    close = () => browser.close();
  } else {
    const binary = isGpui
      ? resolve(target, "release/gpui-pods")
      : resolve("../../target/reference/release/pod-reference");
    let job;
    sample = async () => rss([job.pid])[0];
    run = () => {
      job = spawn(binary, isGpui ? ["--bench", "--count=" + n] : [size], {
        stdio: ["ignore", "pipe", "pipe"],
      });
      createInterface({ input: job.stdout }).on("line", message);
      job.stderr.on("data", (b) => console.error(b.toString().slice(0, 400)));
      job.on("error", (error) =>
        done.resolve({ error: error.code || "launch failed" }),
      );
      // Wait for the final stdout line, even when the process exits immediately.
      job.on("close", (code) =>
        done.resolve({ error: "exit before DONE, status " + code }),
      );
    };
    close = () => {
      if (job.pid && job.exitCode === null) job.kill();
    };
  }
  let steady = 0;
  const measure = async () => {
    try {
      const current = await sample();
      if (current) {
        steady = current;
        peak = Math.max(peak, current);
      }
    } catch {}
  };
  const timeout = setTimeout(() => done.resolve({ error: "timeout" }), 90000);
  const poll = setInterval(measure, 300);
  start = performance.now();
  run();
  const result = await done.promise;
  clearInterval(poll);
  clearTimeout(timeout);
  if (platform === "Chrome") await measure();
  await close();
  console.log(
    JSON.stringify({
      ...data,
      ...result,
      peakMiB: Math.round(peak),
      endMiB: Math.round(steady),
      ...(cpu ? { cpu, bytes } : {}),
    }),
  );
  if (result.error) {
    process.exitCode = 1;
    break;
  }
}
