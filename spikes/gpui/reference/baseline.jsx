// Feed the real app and useRows hook synthetic data without connecting to a cluster.
import { createRoot } from "react-dom/client";
import { isTauri, invoke } from "@tauri-apps/api/core";
import { App } from "../../../src/App";
import { fixtureHost } from "../../../src/fixtureHost.test-support";
import { loadModel } from "../../../src/wasm";
import "../../../src/app.css";

const desktop = isTauri();
const report = (message) =>
  desktop ? invoke("report", { message }) : console.log(message);
const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
const now = () => performance.now();
function pod(i, revision) {
  const ready = (i + revision) % 9 !== 0;
  return {
    kind: "Pod",
    apiVersion: "v1",
    metadata: {
      name: "api-" + String(i).padStart(6, "0"),
      namespace: "team-" + String(i % 50).padStart(2, "0"),
      uid: "uid-" + i,
      resourceVersion: String(revision),
    },
    spec: { containers: [{ name: "api", image: "example.invalid/api:v1" }] },
    status: {
      phase: ready ? "Running" : "Pending",
      containerStatuses: [
        { name: "api", ready, restartCount: (i + revision) % 5 },
      ],
    },
  };
}
async function run() {
  const n = desktop
    ? await invoke("count")
    : Number(location.search.slice(1)) || 1000;
  const streaming = desktop
    ? await invoke("streaming")
    : location.hash === "#stream";
  const host = fixtureHost(desktop ? "desktop" : "localWeb");
  const original = host.subscribe;
  const model = desktop
    ? (input) => invoke("evaluate", { input })
    : await loadModel();
  const metrics = { n, model: [] };
  host.evaluate = async (input) => {
    const start = now();
    const out = await model(input);
    metrics.model.push(+(now() - start).toFixed(2));
    return out;
  };
  host.subscribe = async function* (req, signal) {
    if (req.type !== "view" || req.view.resource !== "p")
      return yield* original(req, signal);
    const generation = req.view.generation;
    function change(sequence, delta) {
      return {
        generation,
        sequence,
        payload: {
          type: "change",
          change: {
            generation,
            resourceVersion: String(sequence - 1),
            ...delta,
          },
        },
      };
    }
    try {
      const objects = Array.from({ length: n }, (_, i) => pod(i, 0));
      const start = now();
      yield change(1, { type: "snapshot", objects });
      objects.length = 0;
      while (!document.querySelector("tbody tr:last-child")) await frame();
      await frame();
      metrics.first = now() - start;
      metrics.rendered = document.querySelectorAll("tbody tr").length;
      await report("LOAD " + JSON.stringify(metrics));
      if (streaming) {
        const epoch = now();
        for (let j = 0; j < 120; j++) {
          while (now() - epoch < j * 100) await frame();
          yield change(j + 2, {
            type: "upsert",
            object: pod((j * 7919) % n, j + 1),
          });
          await frame();
          await frame();
        }
        await report(
          "DONE " +
            JSON.stringify({
              ...metrics,
              updates: 120,
              streamMs: now() - epoch,
            }),
        );
        return;
      }
      const input = document.querySelector(
        'input[aria-label="Search by name"]',
      );
      const set = Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      ).set;
      async function search(value) {
        const t = now();
        set.call(input, value);
        input.dispatchEvent(new Event("input", { bubbles: true }));
        while (document.querySelectorAll("tbody tr").length !== (value ? 1 : n))
          await frame();
        await frame();
        return now() - t;
      }
      metrics.search = await search("000007");
      metrics.clear = await search("");
      const row = document.querySelector("tbody tr");
      let scroller = row.parentElement;
      while (scroller && scroller.scrollHeight <= scroller.clientHeight)
        scroller = scroller.parentElement;
      if (!scroller) throw Error("missing scroll container");
      const t = now();
      for (let j = 1; j <= 60; j++) {
        scroller.scrollTop = j * row.offsetHeight * 3;
        await frame();
      }
      metrics.scroll = now() - t;
      metrics.offset = scroller.scrollTop;
      let watch = now();
      for (let j = 0; j < 10; j++) {
        yield change(j + 2, {
          type: "upsert",
          object: pod((j * 7919) % n, j + 1),
        });
        await frame();
        await frame();
      }
      metrics.watch = now() - watch;
      await report("DONE " + JSON.stringify(metrics));
    } catch (e) {
      await report("FAIL " + String(e));
    }
  };
  createRoot(document.getElementById("root")).render(<App host={host} />);
  for (let i = 0; i < 180; i++) {
    await frame();
    const el = [...document.querySelectorAll("button,button *")].find(
      (el) => el.textContent.trim() === "old-cluster",
    );
    if (el) {
      el.click();
      return;
    }
  }
  throw Error("missing fixture cluster");
}
run().catch((e) => report("FAIL " + String(e)));
