import { createRoot } from "react-dom/client";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { App } from "../../../../src/App";
import { fixtureHost } from "../../../../src/fixtureHost.test-support";
import { loadModel } from "../../../../src/wasm";
import "../../../../src/app.css";

const desktop = isTauri();
const report = (message) =>
  desktop ? invoke("report", { message }) : console.log(message);
const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
const now = () => performance.now();
async function run() {
  const n = desktop ? await invoke("count") : Number(location.search.slice(1));
  const host = fixtureHost(desktop ? "desktop" : "localWeb");
  const original = host.subscribe;
  const model = desktop
    ? (input) => invoke("evaluate", { input })
    : await loadModel();
  const [objects, samples, changes, clock] = await (
    await fetch("./pods-" + n + ".json")
  ).json();
  const time = Date.parse(clock);
  Date.now = () => time;
  host.evaluate = (input) =>
    model({ ...input, query: { ...input.query, now: clock } });
  host.subscribe = async function* (req, signal) {
    if (req.type === "podUsage") {
      yield {
        generation: req.view.generation,
        sequence: 1,
        payload: { type: "podUsage", samples },
      };
      return;
    }
    if (req.type !== "view" || req.view.resource !== "p")
      return yield* original(req, signal);
    const generation = req.view.generation;
    const change = (sequence, delta) => ({
      generation,
      sequence,
      payload: {
        type: "change",
        change: { generation, resourceVersion: String(sequence), ...delta },
      },
    });
    try {
      const start = now();
      yield change(1, { type: "snapshot", objects });
      objects.length = 0;
      while (!document.querySelector("tbody tr:last-child")) await frame();
      await frame();
      const result = {
        n,
        firstMs: now() - start,
        rendered: document.querySelectorAll("tbody tr").length,
      };
      await report("LOAD " + JSON.stringify(result));
      const input = document.querySelector(
        'input[aria-label="Search by name"]',
      );
      async function search(value) {
        const t = now();
        Object.getOwnPropertyDescriptor(
          HTMLInputElement.prototype,
          "value",
        ).set.call(input, value);
        input.dispatchEvent(new Event("input", { bubbles: true }));
        while (document.querySelectorAll("tbody tr").length !== (value ? 1 : n))
          await frame();
        await frame();
        return now() - t;
      }
      result.searchMs = await search("000007");
      result.clearMs = await search("");
      const row = document.querySelector("tbody tr");
      let scroll = row.parentElement;
      while (scroll && scroll.scrollHeight <= scroll.clientHeight)
        scroll = scroll.parentElement;
      const t = now();
      for (let i = 1; i <= 60; i++) {
        scroll.scrollTop = i * row.offsetHeight * 3;
        await frame();
      }
      result.scrollMs = now() - t;
      result.offset = scroll.scrollTop / row.offsetHeight;
      await report("INTERIM " + JSON.stringify(result));
      const epoch = now();
      let last = epoch,
        maxFrameMs = 0,
        maxBacklog = 0,
        updates = 0;
      const next = async () => {
        await frame();
        const t = now();
        maxFrameMs = Math.max(maxFrameMs, t - last);
        last = t;
      };
      for (const object of changes) {
        while (now() - epoch < updates * 100) await next();
        maxBacklog = Math.max(
          maxBacklog,
          Math.min(119, Math.floor((now() - epoch) / 100)) - updates,
        );
        yield change(2 + updates, { type: "upsert", object });
        updates++;
        if (updates % 10 === 0)
          await report("INTERIM " + JSON.stringify({ updates, maxBacklog }));
        await next();
        await next();
      }
      const changed = document.querySelector("tbody tr:nth-child(182)");
      const rect = changed.getBoundingClientRect();
      if (
        !changed.textContent.includes("api-000181") ||
        !changed.textContent.includes("ContainerCreating") ||
        rect.top < 0 ||
        rect.bottom > innerHeight
      )
        throw Error("Final status change was not visible");
      result.visibleChange = true;
      await report(
        "DONE " +
          JSON.stringify({
            ...result,
            updates,
            maxFrameMs,
            maxBacklog,
            streamMs: now() - epoch,
          }),
      );
    } catch (e) {
      await report("FAIL " + String(e));
    }
  };
  createRoot(document.getElementById("root")).render(<App host={host} />);
  for (let i = 0; i < 180; i++) {
    await frame();
    const button = [...document.querySelectorAll("button,button *")].find(
      (el) => el.textContent.trim() === "old-cluster",
    );
    if (button) {
      button.click();
      return;
    }
  }
  throw Error("No fixture cluster");
}
run().catch((e) => report("FAIL " + String(e)));
