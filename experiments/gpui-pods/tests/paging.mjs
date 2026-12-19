// Test-page instrumentation only. Compare the same release bundle, feed and renderer.
import assert from "node:assert/strict";
export async function measure(page, resetConnection) {
  await page.addInitScript(() => {
    for (const name of ["instantiate", "instantiateStreaming"]) {
      const original = WebAssembly[name];
      if (!original) continue;
      WebAssembly[name] = async (...args) => {
        const result = await original(...args);
        const exports = (result.instance ?? result).exports;
        if (
          exports.memory &&
          (!window.heap ||
            exports.memory.buffer.byteLength > window.heap.buffer.byteLength)
        )
          window.heap = exports.memory;
        return result;
      };
    }
  });
  const results = [];
  for (const mode of [
    "full",
    "bridge",
    "transport",
    "transport",
    "full",
    "bridge",
    "bridge",
    "transport",
    "full",
  ]) {
    resetConnection();
    await page.goto("http://127.0.0.1:4197/assets/gpui.html#" + "a".repeat(64));
    await page.waitForFunction(
      () => window.gpuiNext && document.querySelector("canvas") && window.heap,
    );
    await page.waitForTimeout(600);
    await page.evaluate((mode) => {
      const next = window.gpuiNext;
      if (mode === "full")
        window.gpuiNext = async (id, paging) => {
          const data = await next(id, false);
          return paging && data !== undefined ? "[0," + data + "]" : data;
        };
      const subscribe = window.gpuiSubscribe;
      window.runs = [];
      let trial, last;
      const readPage = window.gpuiReadPage;
      window.gpuiReadPage = (id) => {
        if (trial) trial.pages++;
        return readPage(id);
      };
      function tick() {
        if (!trial) return;
        const now = performance.now();
        trial.longestGapMs = Math.max(trial.longestGapMs, now - last);
        last = now;
        if (trial.readyMs !== undefined) {
          trial.heapAfter = window.heap.buffer.byteLength;
          window.runs.push(trial);
          trial = undefined;
        } else requestAnimationFrame(tick);
      }
      let viewId;
      if (mode === "transport") {
        window.gpuiNext = async (id, paging) => {
          const data = await next(id, paging);
          if (id === viewId && trial && data?.includes('"type":"snapshotPage"'))
            trial.pages++;
          return data;
        };
      }
      window.gpuiSubscribe = (encoded, pages) => {
        const request = JSON.parse(encoded);
        if (request.type === "view" && request.view.resource === "Pod") {
          last = performance.now();
          trial = {
            start: last,
            pages: 0,
            heapBefore: window.heap.buffer.byteLength,
            longestGapMs: 0,
          };
          requestAnimationFrame(tick);
        } else if (request.type === "podUsage" && trial) {
          trial.readyMs = performance.now() - trial.start;
        }
        const id = subscribe(encoded, pages && mode === "transport");
        if (request.type === "view" && request.view.resource === "Pod")
          viewId = id;
        return id;
      };
    }, mode);
    await page.mouse.click(430, 298);
    await page.waitForTimeout(300);
    for (const [operation, x, y] of [
      ["initial", 430, 426],
      ["refresh", 1145, 65],
    ]) {
      await page.mouse.click(x, y);
      await page.waitForFunction(() => window.runs.length > 0, undefined, {
        timeout: 15000,
      });
      const run = await page.evaluate(() => window.runs.shift());
      assert.equal(run.pages, mode === "full" ? 0 : 40);
      assert(run.heapAfter >= run.heapBefore && run.readyMs > 0);
      results.push({
        mode,
        operation,
        heapMiB: (run.heapAfter / 1048576).toFixed(1),
        growthMiB: ((run.heapAfter - run.heapBefore) / 1048576).toFixed(1),
        readyMs: Math.round(run.readyMs),
        longestGapMs: Math.round(run.longestGapMs),
      });
      await page.waitForTimeout(350);
      const table = page.getByRole("table", { name: "Pods", exact: true });
      assert.equal(await table.getAttribute("aria-rowcount"), "10001");
      const mounted = await table.getByRole("row").count();
      assert(
        mounted > 1 && mounted < 50,
        "only viewport rows enter the accessibility tree",
      );
    }
  }
  console.log(
    "10,000 synthetic Pods. WebAssembly linear memory capacity and animation callback gaps.",
  );
  console.table(results);
}
