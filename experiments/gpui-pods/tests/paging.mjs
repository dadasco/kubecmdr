// Test-page instrumentation only. Compare the same release bundle, feed and renderer.
import assert from "node:assert/strict";
export async function measure(page) {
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
  for (const paged of [false, true, true, false, false, true]) {
    await page.goto("http://127.0.0.1:4197/assets/gpui.html#" + "a".repeat(64));
    await page.waitForFunction(
      () => window.gpuiNext && document.querySelector("canvas") && window.heap,
    );
    await page.waitForTimeout(600);
    await page.evaluate((paged) => {
      const next = window.gpuiNext;
      if (!paged)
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
      window.gpuiSubscribe = (encoded) => {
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
        return subscribe(encoded);
      };
    }, paged);
    for (const [operation, x, y] of [
      ["initial", 90, 184],
      ["refresh", 1145, 65],
    ]) {
      await page.mouse.click(x, y);
      await page.waitForFunction(() => window.runs.length > 0, undefined, {
        timeout: 15000,
      });
      const run = await page.evaluate(() => window.runs.shift());
      assert.equal(run.pages, paged ? 40 : 0);
      assert(run.heapAfter >= run.heapBefore && run.readyMs > 0);
      results.push({
        paged,
        operation,
        heapMiB: (run.heapAfter / 1048576).toFixed(1),
        growthMiB: ((run.heapAfter - run.heapBefore) / 1048576).toFixed(1),
        readyMs: Math.round(run.readyMs),
        longestGapMs: Math.round(run.longestGapMs),
      });
      await page.waitForTimeout(350);
    }
  }
  console.log(
    "10,000 synthetic Pods. WebAssembly linear memory capacity and animation callback gaps.",
  );
  console.table(results);
}
