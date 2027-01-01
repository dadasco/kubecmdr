import { launch, capture, close } from "./browser-engine.mjs";
import { resolve } from "node:path";
import assert from "node:assert/strict";
let page;
const calls = [],
  views = [],
  errors = [];
const layoutTest = process.argv.includes("--layout");
const savedPanels = { open: false, sidebar: 300, overlay: 200, details: 280 };
const panelWrites = [];
const graphTest =
  process.argv.includes("--graph") ||
  process.argv.includes("--graph-timers") ||
  process.argv.includes("--graph-omission");
let missingGraphNode = false;
const graphRequests = [];
let graphScenario = "ready";
const fluxTest =
  graphTest ||
  process.argv.includes("--flux") ||
  process.argv.includes("--flux-timers") ||
  process.argv.includes("--flux-stall");
const fluxRequests = [];
let fluxScenario = "ready";
const forwardAlerts = process.argv.includes("--forward-alerts");
const forwardTest = forwardAlerts || process.argv.includes("--forwards");
let forwardFailures = [];
const fileTest = process.argv.includes("--files");
const accessDisabled = process.argv.includes("--access-disabled");
const localOps = [];
let fileScenario = "";
let enabled = false,
  fileAllowed = true,
  listeners = [];
const consoleWrap = process.argv.includes("--console-wrap");
const shellTest = process.argv.includes("--shells");
const shellDisabled = process.argv.includes("--shells-disabled");
// Enabling Pod files inserts a tab immediately before YAML.
const withFiles = process.argv.includes("--with-files");
const yamlCopy = process.argv.includes("--yaml-copy");
const stallApply = process.argv.includes("--yaml-stall");
const discardDraft = process.argv.includes("--yaml-discard");
const invalidDraft = process.argv.includes("--yaml-invalid");
const tallDraft = process.argv.includes("--yaml-find-long");
const draftFind = tallDraft || process.argv.includes("--yaml-find");
const editTime = process.argv.includes("--yaml-time");
const timeKey = "kubecmdr.io/last-edited-at";
const serverTime = "2026-12-19T14:32:08Z";
const localReview = process.argv.includes("--yaml-local");
const longReview = process.argv.includes("--yaml-long");
const yamlEdit =
  editTime ||
  discardDraft ||
  invalidDraft ||
  draftFind ||
  localReview ||
  longReview ||
  stallApply ||
  process.argv.includes("--yaml-edit");
const yamlDisabled = process.argv.includes("--yaml-disabled");
const yamlDenied = yamlDisabled || process.argv.includes("--yaml-denied");
const edits = [];
const baseline =
  "kind: Pod\nmetadata:\n  name: example-pod\n" +
  (invalidDraft
    ? "  labels:\n    app: web\n    tier: frontend\n    environment: staging\nspec:\n  containers:\n" +
      Array.from(
        { length: 24 },
        (_, i) =>
          "    - name: worker-" + i + "\n      image: example.test/worker:v1\n",
      ).join("")
    : tallDraft
      ? "# " + "ab".repeat(24000) + "needle\n" + "# filler\n".repeat(85)
      : "");
let decision = "preview";
let finishNoChange;
const anchorTest = process.argv.includes("--anchor");
const calendarTest = process.argv.includes("--calendar");
let manyJobs = false;
const configTest = process.argv.includes("--configuration");
let manyVolumes = false;
let manyBindings = false;
let youngPod = false;
const eventTest = process.argv.includes("--events");
const eventStart = Date.UTC(2026, 0, 1);
const eventCount = 2000;
let eventMode = "many";
const podPage = process.argv.includes("--pod-page");
const metadataTest = process.argv.includes("--metadata");
const tableTest = process.argv.includes("--table");
const benchmark = process.argv.includes("--paging");
const cloudInfo =
  process.argv.includes("--info-cloud") ||
  process.argv.includes("--cloud-timers");
const infoTest =
  cloudInfo ||
  process.argv.includes("--info") ||
  process.argv.includes("--info-timers");
const actionTest = process.argv.includes("--workload-actions");
const actionsDisabled = process.argv.includes("--actions-disabled");
let denied = true;
let holdRestart, holdWorkloadRefresh;
const actionCalls = [];
const workloadTimers = process.argv.includes("--related-timers");
const workloadTest = workloadTimers || process.argv.includes("--related");
const scalerTest = process.argv.includes("--scalers");
let deniedWorkload;
let longPod = false;
const parentTest = process.argv.includes("--parents");
const routeTableTest = process.argv.includes("--route-table");
const routeRequests = [];
let routeScenario = "ready";
const routingTest =
  routeTableTest || parentTest || process.argv.includes("--routes");
let denyRoute = false;
let gatewayClassView = false;
const selectorTest = process.argv.includes("--selectors");
const namespaceTest = process.argv.includes("--namespaces");
let largeSnapshot = true;
let omitRemote = false;
let denyService = false;
const reads = [],
  nodeRequests = [],
  historyRequests = [],
  metricsRequests = [],
  logRequests = [],
  usageRequests = [];
const yaml =
  "apiVersion: v1\nkind: Pod\nmetadata:\n  name: example-pod\nspec:\n  containers:\n    - name: app\n      image: fixture.invalid/demo:1\n" +
  "  note: " +
  "W".repeat(4000) +
  "needle\n";
function installSpies() {
  window.copied = [];
  window.following = 0;
  window.stopped = 0;
  const originalFetch = window.fetch;
  window.fetch = (input, init) => {
    if (
      window.holdRelated &&
      input === "/api/v1/subscribe" &&
      (["flux", "fluxGraph", "routes"].includes(JSON.parse(init.body).type) ||
        ["Pod", "ReplicaSet", "HTTPRoute", "GRPCRoute"].includes(
          JSON.parse(init.body).view?.resource,
        ))
    ) {
      window.loadingRelated = (window.loadingRelated || 0) + 1;
      return new Promise((_, reject) => {
        init.signal.addEventListener(
          "abort",
          () => {
            window.cancelledRelated = (window.cancelledRelated || 0) + 1;
            reject(new DOMException("cancelled", "AbortError"));
          },
          { once: true },
        );
      });
    }
    if (
      window.holdNamespace &&
      input === "/api/v1/subscribe" &&
      JSON.parse(init.body).view?.resource === "Namespace"
    ) {
      window.loadingNamespace = (window.loadingNamespace || 0) + 1;
      return new Promise((_, reject) => {
        init.signal.addEventListener(
          "abort",
          () => {
            window.cancelledNamespace = (window.cancelledNamespace || 0) + 1;
            reject(new DOMException("cancelled", "AbortError"));
          },
          { once: true },
        );
      });
    }
    if (
      window.holdHistory &&
      input === "/api/v1/subscribe" &&
      ["podHistory", "clusterHistory"].includes(JSON.parse(init.body).type)
    ) {
      window.loadingHistory = true;
      return new Promise((_, reject) => {
        init.signal.addEventListener(
          "abort",
          () => {
            window.cancelledHistory = true;
            reject(new DOMException("cancelled", "AbortError"));
          },
          { once: true },
        );
      });
    }
    if (
      window.holdMetrics &&
      input === "/api/v1/subscribe" &&
      JSON.parse(init.body).type === "podMetrics"
    ) {
      window.loadingMetrics = true;
      return new Promise((_, reject) => {
        init.signal.addEventListener(
          "abort",
          () => {
            window.cancelledMetrics = true;
            reject(new DOMException("cancelled", "AbortError"));
          },
          { once: true },
        );
      });
    }
    if (
      (window.holdNodes || window.stallAllocations) &&
      input === "/api/v1/subscribe" &&
      (window.holdNodes
        ? ["clusterInfo", "workloads"]
        : ["workloads"]
      ).includes(JSON.parse(init.body).type)
    ) {
      window.loadingNodes = (window.loadingNodes || 0) + 1;
      return new Promise((_, reject) => {
        init.signal.addEventListener(
          "abort",
          () => {
            window.cancelledNodes = (window.cancelledNodes || 0) + 1;
            reject(new DOMException("cancelled", "AbortError"));
          },
          { once: true },
        );
      });
    }
    if (
      window.holdUsage &&
      input === "/api/v1/subscribe" &&
      JSON.parse(init.body).type === "podUsage"
    ) {
      window.loadingUsage = true;
      return new Promise((_, reject) => {
        init.signal.addEventListener(
          "abort",
          () => {
            window.cancelledUsage = true;
            reject(new DOMException("cancelled", "AbortError"));
          },
          { once: true },
        );
      });
    }
    if (
      input === "/api/v1/subscribe" &&
      JSON.parse(init.body).type === "podLogs" &&
      JSON.parse(init.body).follow
    ) {
      window.following++;
      if (window.streamFixture) {
        const generation = JSON.parse(init.body).object.view.generation;
        let sequence = 0;
        return Promise.resolve(
          new Response(
            new ReadableStream({
              start(controller) {
                window.appendLog = (chunk) => {
                  const frame = {
                    generation,
                    subscription: "logs",
                    sequence: ++sequence,
                    payload: { type: "log", chunk },
                  };
                  controller.enqueue(
                    new TextEncoder().encode(JSON.stringify(frame) + "\n"),
                  );
                };
                window.appendLog("first\nsecond");
              },
            }),
            { headers: { "Content-Type": "application/x-ndjson" } },
          ),
        );
      }
      return new Promise((_, reject) => {
        init.signal.addEventListener(
          "abort",
          () => {
            window.stopped++;
            reject(new DOMException("cancelled", "AbortError"));
          },
          { once: true },
        );
      });
    }
    if (
      window.holdDetails &&
      input === "/api/v1/call" &&
      JSON.parse(init.body).type === "details"
    ) {
      window.pendingDetails = true;
      return new Promise((_, reject) => {
        init.signal.addEventListener(
          "abort",
          () => {
            window.cancelledDetails = true;
            reject(new DOMException("Read cancelled", "AbortError"));
          },
          { once: true },
        );
      });
    }
    return originalFetch(input, init);
  };
  Object.defineProperty(navigator, "clipboard", {
    value: { writeText: async (t) => window.copied.push(t) },
  });
}
const volumesDisabled = process.argv.includes("--volumes-disabled");
const volumeStartup = process.argv.includes("--volume-startup");
const volumeTest =
  volumesDisabled || volumeStartup || process.argv.includes("--volumes");
const volumeCalls = [];
let volumeMode = "bound";
const kinds = [
  ...(volumeTest
    ? [
        ["PersistentVolume", "Storage"],
        ["PersistentVolumeClaim", "Storage"],
      ]
    : []),
  ["Namespace", "Cluster"],
  ["Node", "Cluster"],
  ["Pod", "Workloads"],
  ["Service", "Network"],
  ["Secret", "Configuration"],
  ["Widget", "generic", "example.test"],
].map(([kind, section, group = ""]) => ({
  kind,
  section,
  group,
  namespaced: !["Namespace", "Node", "PersistentVolume"].includes(kind),
  id: kind,
  version: "v1",
  plural: kind.toLowerCase() + "s",
  watchable: true,
}));
if (fluxTest) {
  for (const [kind, group] of [
    ["Kustomization", "kustomize.toolkit.fluxcd.io"],
    ["HelmRelease", "helm.toolkit.fluxcd.io"],
    ["GitRepository", "source.toolkit.fluxcd.io"],
    ["Deployment", "apps"],
  ]) {
    kinds.push({
      id: kind,
      kind,
      group,
      version: "v1",
      plural: kind.toLowerCase() + "s",
      namespaced: true,
      watchable: true,
      section: "Discovered",
    });
  }
}
if (scalerTest) {
  for (const [kind, group] of [
    ["Deployment", "apps"],
    ["ReplicaSet", "apps"],
    ["StatefulSet", "apps"],
    ["HorizontalPodAutoscaler", "autoscaling"],
    ["VerticalPodAutoscaler", "autoscaling.k8s.io"],
  ])
    kinds.push({
      id: kind,
      kind,
      group,
      version: "v1",
      plural: kind.toLowerCase() + "s",
      namespaced: true,
      watchable: true,
      section: group === "apps" ? "Workloads" : "Configuration",
    });
}
if (routingTest) {
  for (const [kind, group, plural] of [
    ["Ingress", "networking.k8s.io", "ingresses"],
    ["HTTPRoute", "gateway.networking.k8s.io", "httproutes"],
    ["GRPCRoute", "gateway.networking.k8s.io", "grpcroutes"],
  ])
    kinds.push({
      id: kind,
      kind,
      group,
      version: "v1",
      plural,
      namespaced: true,
      watchable: true,
      section: "Network",
    });
}
if (parentTest) {
  for (const [kind, group, plural] of [
    ["Gateway", "gateway.networking.k8s.io", "gateways"],
    ["GatewayClass", "gateway.networking.k8s.io", "gatewayclasses"],
    ["IngressClass", "networking.k8s.io", "ingressclasses"],
  ])
    kinds.push({
      id: kind,
      kind,
      group,
      version: "v1",
      plural,
      namespaced: kind === "Gateway",
      watchable: true,
      section: "Network",
    });
}
if (selectorTest) {
  for (const [kind, group, section, plural] of [
    ["NetworkPolicy", "networking.k8s.io", "Network", "networkpolicies"],
    ["ConfigMap", "", "Configuration", "configmaps"],
    ["PodDisruptionBudget", "policy", "Configuration", "poddisruptionbudgets"],
  ])
    kinds.push({
      id: kind,
      kind,
      group,
      version: "v1",
      plural,
      namespaced: true,
      watchable: true,
      section,
    });
}
if (infoTest || workloadTest || calendarTest || actionTest || actionsDisabled) {
  for (const kind of [
    "Deployment",
    "DaemonSet",
    "ReplicaSet",
    "StatefulSet",
    "Job",
    "CronJob",
  ]) {
    kinds.push({
      id: kind,
      kind,
      section: "Workloads",
      group: kind.endsWith("Job") ? "batch" : "apps",
      plural: kind.toLowerCase() + "s",
      version: "v1",
      namespaced: true,
      watchable: true,
    });
  }
}
const sources = {
  type: "sources",
  accounts: [],
  sources: [
    {
      id: "s",
      label: "sandbox",
      contexts: [{ name: "sample", namespace: "default" }],
    },
  ],
};
const secretTest = process.argv.includes("--secrets");
const reveals = [];
let revealMode = "text",
  finishReveal;
const clusterTest = process.argv.includes("--clusters");
const clusterCalls = [];
const sample = { type: "local", source: "s", context: "sample" };
const stage = { ...sample, context: "stage" };
const alternate = { ...sample, source: "second" };
let monitorCluster = false,
  invalidIdentity = false;
const savedClusters = [{ label: "Team", selection: alternate }];
let rejectSave = true,
  holdSave = false,
  finishSave,
  finishStage;
const recovery = process.argv.includes("--recovery");
const recoveryCalls = [];
let unreadableInfo = 0;
let oidcState = "none",
  failedConnection = "oidcLogin",
  holdBegin,
  releaseBegin,
  finishLogin = false,
  failSave = false;
const credentials = process.argv.includes("--credentials");
const profileCalls = [];
const googleAccount = { id: "google-new", label: "Team", provider: "google" };
const adcAccount = { id: "adc-new", label: "Work", provider: "adc" };
let accounts = [],
  signedIn = false,
  share = false,
  storageRevision = 11,
  denyChange = false;
function profileReply(cmd) {
  profileCalls.push(cmd);
  switch (cmd.type) {
    case "sources":
      return { ...sources, accounts };
    case "localChoices":
      return {
        type: "localChoices",
        adc: { id: "adc-shown", label: "profile/fixture.json" },
        saved: [],
      };
    case "signInStart":
      return {
        type: "signInStart",
        attempt: {
          id: "issued",
          url: "https://accounts.google.com/o/oauth2/v2/auth?fixture",
        },
      };
    case "signInStatus":
      if (signedIn) accounts = [googleAccount];
      return { type: "signInStatus", account: signedIn ? googleAccount : null };
    case "signInCancel":
      return { type: "signInCancelled" };
    case "activateAdc":
      accounts = [adcAccount];
      return { type: "adcActivated", account: adcAccount };
    case "forget":
      accounts = accounts.filter((a) => a.id !== cmd.account);
      return { type: "forgotten" };
    case "oidcInfo":
      return {
        type: "oidcInfo",
        state: "ready",
        share,
        eligible: true,
        revision: storageRevision,
      };
    case "oidcSet":
      storageRevision++;
      if (denyChange) return { type: "error" };
      share = cmd.share;
      return { type: "oidcDone" };
  }
}
let savedProfile = false,
  rejectChoice;
let hosted = false,
  selection,
  expire = false,
  revoked = false;
async function handleRoute(route) {
  const req = route.request(),
    url = new URL(req.url()),
    path = url.pathname;
  const reply = (json) => route.fulfill({ json });
  if (url.origin !== "http://127.0.0.1:4197") return route.abort();
  if (path === "/")
    return route.fulfill({ body: "Session ended", contentType: "text/html" });
  if (path === "/favicon.ico") return route.fulfill({ status: 204 });
  if (path.startsWith("/assets/") && !path.includes(".."))
    return route.fulfill({
      path: resolve(
        "../../dist/gpui/" +
          (path === "/assets/gpui.html" ? "index.html" : path.slice(1)),
      ),
    });
  if (path === "/api/v1/mode") return reply(hosted ? "hosted" : "localWeb");
  if (path === "/api/v1/session" && hosted)
    return reply({ tab: "webtab", csrf: "fixture", remaining: 300 });
  if (path === "/api/v1/close") return route.fulfill({ status: 204 });
  if (path === "/api/v1/launch")
    return reply({
      token: "fixture",
      csrf: "fixture",
      layout: layoutTest ? savedPanels : {},
    });
  const body = req.postDataJSON();
  if (
    (hosted
      ? req.headers()["x-kubecmdr-tab"] !== "webtab"
      : req.headers().authorization !== "Bearer fixture") ||
    req.headers()["x-kubecmdr-csrf"] !== "fixture"
  )
    errors.push("missing authentication");
  if (expire) return route.fulfill({ status: 401 });
  if (path === "/api/v1/layout") {
    if (
      hosted ||
      (!layoutTest && !process.argv.includes("--catalog")) ||
      req.method() !== "POST"
    )
      errors.push("unexpected layout request");
    panelWrites.push(body);
    Object.assign(savedPanels, body);
    return route.fulfill({ status: 204 });
  }
  if (volumeTest && /[vV]olume/.test(body.type)) {
    volumeCalls.push(body);
    const temporaryClaim = volumeMode === "released";
    const pv = "example-persistentvolume",
      claim = "example-persistentvolumeclaim";
    switch (body.type) {
      case "inspectVolume":
      case "inspectReleasedVolume":
      case "createVolumePriority":
        if (volumeMode === "priority" && body.type === "inspectVolume")
          return route.fulfill({
            status: 403,
            json: { code: "volumePriorityMissing" },
          });
        if (body.type === "createVolumePriority") volumeMode = "released";
        if (volumeMode === "released" && body.type !== "inspectReleasedVolume")
          return route.fulfill({
            status: 403,
            json: { code: "volumeNamespaceMissing" },
          });
        return reply({
          type: "volumeOffer",
          offer: {
            offer: "fixture-offer",
            cluster: "example",
            namespace: body.namespace ?? "default",
            claim,
            claimUid: temporaryClaim ? "" : "id-" + claim,
            pv,
            pvUid: "id-" + pv,
            mode: "ReadWriteOnce",
            consumers: ["api-0"],
            image: "example.invalid/browser@sha256:" + "a".repeat(64),
            canExtend: true,
            temporaryClaim,
            hosted,
          },
        });
      case "startVolume":
        return reply({ type: "volumeStarted", ticket: "test-ticket" });
      case "claimVolume":
        return reply({ type: "volumeClaimed", handle: "private-handle" });
      case "ackVolume":
        return reply({ type: "volumeAcknowledged" });
      case "extendVolume":
        return reply({ type: "volumeExtended", remaining: 3598 });
      case "endVolume":
        return reply({
          type: "volumeEnded",
          cleanup: { type: "pending", namespace: "default", name: "demo-job" },
        });
      case "volumeStatus":
      case "volumeRead": {
        const entry = (name, kind) => ({
          name,
          kind,
          bytes: 1092,
          modified: 1710000000,
        });
        const result =
          body.action === "list"
            ? {
                type: "listing",
                entries:
                  body.path === "/"
                    ? [
                        entry("etc", "directory"),
                        entry(".hidden", "regular"),
                        entry("link", "link"),
                        entry("readme", "regular"),
                      ]
                    : [entry("config", "regular")],
                partial: body.path === "/",
              }
            : {
                type: "text",
                text: "example volume contents\n".repeat(30000),
                truncated: false,
              };
        const frames =
          body.type === "volumeStatus"
            ? ["starting", "mounting", "ready"].map((phase) => ({
                type: "volumeStatus",
                status: { phase, remaining: 100, reason: null, cleanup: null },
              }))
            : [{ type: "volumeRead", result }, { type: "end" }];
        return route.fulfill({
          contentType: "application/x-ndjson",
          body: frames
            .map(
              (payload, i) =>
                JSON.stringify({
                  generation: 3,
                  subscription: "test-volume",
                  sequence: i + 1,
                  payload,
                }) + "\n",
            )
            .join(""),
        });
      }
      default:
        throw new Error("Unexpected volume command");
    }
  }
  if (
    [
      "startForward",
      "listForwards",
      "stopForward",
      "podFiles",
      "fileAccess",
    ].includes(body.type)
  ) {
    localOps.push(body);
    if (body.type === "fileAccess") {
      if (body.enable && fileAllowed) enabled = true;
      return reply({ type: "fileAccess", allowed: fileAllowed, enabled });
    }
    if (body.type === "podFiles") {
      if (!enabled || !fileAllowed) errors.push("files without consent");
      const item = (name, kind) => ({
        name,
        kind,
        bytes: 1024,
        modified: name === "link" ? 9_000_000_000_000_000 : 1710000000,
      });
      const result =
        body.action === "list"
          ? {
              type: "listing",
              entries:
                body.path === "/"
                  ? [
                      item("etc", "directory"),
                      item(".hidden", "regular"),
                      item("link", "link"),
                      item(
                        "plain",
                        fileScenario === "link" ? "link" : "regular",
                      ),
                      item("data", "regular"),
                    ]
                  : [item("demo.yaml", "regular")],
              partial: body.path === "/",
            }
          : body.action === "usage"
            ? { type: "usage", kib: 1234 }
            : body.path === "/data"
              ? { type: "binary" }
              : {
                  type: "text",
                  text: body.path.endsWith(".yaml")
                    ? "name: example\ncount: 2\n"
                    : "demo 🌱\n".repeat(30000),
                  truncated: !body.path.endsWith(".yaml"),
                };
      if (body.action === "list" && fileScenario === "omit")
        result.entries = [];
      if (body.action === "list" && fileScenario === "invalid")
        result.entries = null;
      const frames = [{ type: "podFiles", result }, { type: "end" }];
      return route.fulfill({
        contentType: "application/x-ndjson",
        body: frames
          .map(
            (payload, i) =>
              JSON.stringify({
                sequence: i + 1,
                generation: body.object.view.generation,
                subscription: "test-files",
                payload,
              }) + "\n",
          )
          .join(""),
      });
    }
    if (body.type === "startForward") {
      const { name, uid, namespace } = body.object;
      const forward = {
        name,
        uid,
        namespace,
        id: "issued-" + name,
        kind: body.object.view.resource,
        remote: body.remote,
        scheme: body.scheme,
        local: body.local ?? 41000,
        status: "active",
      };
      listeners.push(forward);
      return reply({ type: "forwardStarted", forward });
    }
    if (body.type === "stopForward")
      listeners = listeners.filter((f) => f.id !== body.id);
    return reply({
      type: "forwards",
      items: listeners,
      failures: forwardFailures,
    });
  }
  if (body.type?.endsWith("Yaml") || body.type === "acceptYamlCurrent") {
    edits.push(body);
    if (
      !yamlEdit ||
      path !==
        (body.type === "reviewYaml" ? "/api/v1/yaml/review" : "/api/v1/call")
    )
      errors.push("unexpected YAML command");
    if (editTime && [2, 3, 5].includes(edits.length)) {
      const altered = edits.length === 3;
      return route.fulfill({
        status: 403,
        json: {
          code: altered ? "invalidFields" : "editUnavailable",
          operation: "edit_yaml",
          retryable: false,
          message: altered
            ? "Kubernetes removed or changed kubecmdr.io/last-edited-at during preview. Cannot apply this YAML edit."
            : "Cannot timestamp this edit. The Kubernetes Date header is missing or invalid.",
        },
      });
    }
    const rows = [
      {
        path: "/metadata/labels/app",
        before: null,
        current: decision === "conflict" ? "api" : null,
        after: "demo",
        server: false,
      },
    ];
    switch (body.type) {
      case "beginYaml":
        return reply({
          type: "yamlDraft",
          baseline,
          yaml: baseline,
          edit: "edit-1",
        });
      case "reviewYaml":
        if (discardDraft && body.yaml.endsWith("# note")) {
          await new Promise((resolve) => {
            finishNoChange = resolve;
          });
          return reply({
            type: "yamlResult",
            written: false,
            adjusted: false,
            object: {
              kind: "Pod",
              metadata: {
                name: "example-pod",
                uid: "id-example-pod",
                namespace: "default",
              },
            },
            yaml: baseline,
          });
        }
        if (invalidDraft && body.yaml.includes("    app: demo"))
          return route.fulfill({
            status: 403,
            json: {
              code: "invalid_yaml",
              operation: "edit_yaml",
              retryable: false,
              message: "Duplicate mapping key (line 6, column 5).",
            },
          });
        if (decision === "conflict") {
          rows.unshift({
            path: "/metadata/annotations/example.test~1owner",
            before: null,
            current: "generated",
            after: "draft",
            server: true,
          });
          if (longReview) {
            rows[1].before = "start " + "wide ".repeat(120) + "finish";
            rows[1].after = "many lines\n".repeat(26);
            for (let n = 0; n < 200; n++) {
              rows.push({
                ...rows[0],
                path: "/spec/fields/" + n,
                after: "generated " + n,
              });
            }
          }
          return reply({ type: "yamlConflict", rows, conflictSet: "c-1" });
        }
        return reply({ type: "yamlReview", rows, review: "r-" + edits.length });
      case "acceptYamlCurrent":
        return reply({
          type: "yamlDraft",
          edit: "edit-2",
          baseline,
          yaml: baseline + "  labels: {}",
        });
      case "backToYaml":
      case "cancelYaml":
        return reply({ type: "yamlCleared" });
      case "applyYaml":
        if (stallApply) return;
        if (localReview && edits.length <= 5) {
          return reply({
            type: "yamlReview",
            rows,
            review: "r-" + edits.length,
            ...(edits.length < 5 ? { localOnly: true } : {}),
          });
        }
        if (decision === "changed")
          return reply({
            type: "yamlReview",
            rows: [
              ...rows,
              {
                path: "/metadata/labels/injected",
                before: null,
                current: null,
                after: "true",
                server: true,
              },
            ],
            review: "r-new",
          });
        return reply({
          type: "yamlResult",
          object: {
            kind: "Pod",
            apiVersion: "v1",
            metadata: {
              uid: "id-example-pod",
              namespace: "default",
              name: "example-pod",
              labels: { app: "demo" },
              annotations: { [timeKey]: serverTime },
            },
          },
          yaml:
            baseline +
            `  labels: {app: demo}\n  annotations:\n    ${timeKey}: "${serverTime}"\n`,
          written: true,
          adjusted: false,
        });
    }
  }
  if (path === "/api/v1/call") {
    calls.push(body.type);
    if (body.type === "revealSecret") {
      if (!secretTest) throw new Error("Unrequested disclosure");
      reveals.push(body);
      if (revealMode === "denied") return reply({ type: "error" });
      if (revealMode === "wait")
        await new Promise((resolve) => {
          finishReveal = resolve;
        });
      return reply(
        revealMode === "binary"
          ? { type: "secretValue", encoding: "base64", value: "/w==" }
          : {
              type: "secretValue",
              encoding: "utf8",
              value: "synthetic line\nnext line\n",
            },
      );
    }
    if (clusterTest) {
      clusterCalls.push(body);
      if (!hosted)
        switch (body.type) {
          case "sources":
            return reply({
              ...sources,
              sources: [
                {
                  ...sources.sources[0],
                  contexts: [
                    ...sources.sources[0].contexts,
                    { name: "stage", namespace: "test" },
                  ],
                },
                {
                  id: "second",
                  label: "secondary",
                  contexts: [{ name: "sample", namespace: "team" }],
                },
              ],
            });
          case "localChoices":
            if (rejectChoice === "localChoices")
              return reply({ type: "error" });
            return reply({ type: "localChoices", saved: savedClusters });
          case "signInStart":
          case "signInStatus":
          case "signInCancel":
            return reply(profileReply(body));
          case "oidcInfo":
            if (invalidIdentity) return reply({ type: "error" });
            return reply({
              type: "oidcInfo",
              state: monitorCluster ? "ready" : "none",
              revoked: false,
            });
          case "connect":
            if (body.selection.context === "stage" && !finishStage)
              await new Promise((resolve) => {
                finishStage = resolve;
              });
            selection = body.selection;
            return reply({
              type: "connected",
              connection: "c",
              namespace: "default",
              oidc: monitorCluster,
            });
          case "saveConnection":
            if (rejectSave) return reply({ type: "error" });
            if (holdSave)
              await new Promise((resolve) => {
                finishSave = resolve;
              });
            savedClusters.push({
              selection: body.selection,
              label: body.label ?? body.selection.context,
            });
            return reply({ type: "saved" });
          case "editConnection":
          case "removeConnection": {
            const index = savedClusters.findIndex(
              (s) =>
                s.selection.source === body.selection.source &&
                s.selection.context === body.selection.context,
            );
            assert(index >= 0);
            if (body.type === "removeConnection") {
              savedClusters.splice(index, 1);
              return reply({ type: "removed" });
            }
            savedClusters[index] = {
              label: body.label,
              selection: {
                ...body.selection,
                context: body.context ?? body.selection.context,
              },
            };
            return reply({ type: "saved" });
          }
        }
    }
    if (recovery && !hosted) {
      recoveryCalls.push(body);
      const fail = (code) =>
        route.fulfill({
          status: 409,
          json: { code, message: "Fixture failure" },
        });
      switch (body.type) {
        case "connect":
          if (failedConnection) {
            oidcState = failedConnection === "oidcLogin" ? "login" : "ready";
            return fail(failedConnection);
          }
          break;
        case "oidcInfo":
          if (oidcState === "login" && unreadableInfo > 0) {
            unreadableInfo--;
            return fail("oidcStorage");
          }
          return reply({
            type: "oidcInfo",
            state: oidcState,
            revoked: oidcState === "reconnect",
            snapshot: "selected-binding",
            issuer: "https://login.example",
            eligible: false,
            share: false,
            revision: 0,
          });
        case "oidcBegin":
          if (holdBegin) {
            await new Promise((resolve) => {
              releaseBegin = resolve;
            });
            return reply({ type: "oidcStarted", attempt: "late-login" });
          }
          return reply({ type: "oidcStarted", attempt: "issued-login" });
        case "oidcCancel":
          return reply({ type: "oidcDone" });
        case "oidcStatus":
          if (finishLogin === "unsaved") return fail("oidcUnsaved");
          if (finishLogin) oidcState = "ready";
          return reply({ type: "oidcProgress", complete: finishLogin });
        case "oidcRetrySave":
          if (failSave) return fail("oidcUnsaved");
          oidcState = "ready";
          return reply({ type: "oidcDone" });
      }
    }
    if (credentials && !hosted) {
      const response = profileReply(body);
      if (response) return reply(response);
    }
    if (
      process.argv.includes("--gke-picker") &&
      body.type === "projects" &&
      rejectChoice !== "projects"
    )
      return reply({
        type: "projects",
        projects: [
          { id: "project-a", name: "Team" },
          ...Array.from({ length: 1000 }, (_, i) => ({
            id: "project-" + i,
            name: "Project " + i,
          })),
        ],
      });
    if (process.argv.includes("--gke-picker") && body.type === "clusters") {
      if (body.project === "project-999")
        return reply({
          type: "clusters",
          page: {
            clusters: Array.from({ length: 1000 }, (_, i) => ({
              project: body.project,
              location: "europe-central2-a",
              name: "long-running-example-cluster-per-team-" + i,
              status: "RUNNING",
              endpoints: ["dns", "ip"],
            })),
            unreachable: [],
          },
        });
      if (body.project === "empty")
        return reply({
          type: "clusters",
          page: { clusters: [], unreachable: [] },
        });
      if (body.project === "partial")
        return reply({
          type: "clusters",
          page: {
            clusters: [
              {
                project: "partial",
                location: "west",
                name: "demo",
                status: "ERROR",
                endpoints: [],
              },
              {
                project: "partial",
                location: "east",
                name: "demo",
                status: "RUNNING",
                endpoints: ["ip"],
              },
            ],
            unreachable: ["zone-b"],
          },
        });
    }
    if (body.type === rejectChoice)
      return reply({ type: "error", message: "Fixture denied" });
    if (
      (actionTest || actionsDisabled) &&
      /^(check|restart|read|scale|delete)(Deployment|StatefulSet)/.test(
        body.type,
      )
    ) {
      actionCalls.push(body);
      if (body.type === "checkDeploymentRestart" && holdRestart)
        await holdRestart;
      if (body.type === "restartStatefulSet")
        return route.fulfill({
          status: 409,
          json: { code: "rejected", message: "fixture failure" },
        });
      const kind = body.object.view.resource;
      const prefix = kind === "Deployment" ? "deployment" : "statefulSet";
      for (const action of ["Restart", "Scale", "Delete"]) {
        if (body.type === "check" + kind + action)
          return reply({
            type: prefix + action + "Access",
            allowed: !(denied && action === "Delete"),
          });
      }
      if (body.type === "read" + kind + "Scale")
        return reply({
          type: prefix + "Scale",
          replicas: 3,
          resourceVersion: "42",
        });
      if (body.type === "scale" + kind)
        return reply({ type: prefix + "Scaled" });
      if (body.type === "delete" + kind)
        return reply({ type: prefix + "Deleted" });
      if (body.type === "restart" + kind)
        return reply({ type: prefix + "Restarted" });
      errors.push("unknown action");
    }
    if (body.type === "disconnect") selection = undefined;
    if (body.type === "connect") selection = body.selection;
    if (body.type === "details" || body.type === "events") {
      const { view, name, uid, namespace } = body.object;
      reads.push(body);
      if (missingGraphNode && body.type === "details")
        return route.fulfill({
          status: 404,
          json: {
            code: "notFound",
            message: "Resource not found",
            retryable: false,
          },
        });
      if (podPage && reads.length === 1)
        return reply({ type: "error", message: "Access denied" });
      if (eventTest && body.type === "events") {
        if (eventMode === "denied")
          return reply({ type: "error", message: "Denied" });
        const count =
          eventMode === "many" ? eventCount : eventMode === "few" ? 3 : 0;
        return reply({
          type: "events",
          events: [
            ...Array.from({ length: count }, (_, i) => ({
              regarding: { uid },
              reason: i % 2 ? "Scheduled" : "Started",
              note:
                i === count - 2
                  ? "Back-off pulling image " + "a".repeat(165)
                  : "Started container app-" + i,
              type: "Normal",
              reportingController: "kubelet",
              series: {
                count: 2,
                lastObservedTime: new Date(eventStart + i * 1000).toISOString(),
              },
            })),
            {
              involvedObject: { uid: "previous" },
              reason: "Ignored",
              lastTimestamp: new Date(eventStart - 1000).toISOString(),
            },
          ],
        });
      }
      if (body.type === "events")
        return reply({
          type: "events",
          events: [
            {
              involvedObject: { uid },
              reason: "Started",
              message: "Started container app",
              type: "Normal",
              lastTimestamp: "2026-01-02T03:04:05Z",
            },
            { involvedObject: { uid: "previous" }, reason: "Ignored" },
          ],
        });
      const kind = kinds.find((k) => k.id === view.resource);
      if (kind.kind === "Secret") errors.push("unexpected Secret request");
      return reply({
        type: "details",
        yaml,
        object: {
          kind: kind.kind,
          apiVersion: kind.group ? kind.group + "/v1" : "v1",
          metadata: {
            uid,
            name,
            namespace,
            ...(podPage
              ? {
                  creationTimestamp: "2026-01-02T03:04:05Z",
                  ownerReferences: [
                    { kind: "Job", name: "demo-job", controller: true },
                  ],
                }
              : {}),
            labels: metadataTest
              ? Object.fromEntries(
                  Array.from({ length: 10000 }, (_, i) => [
                    "example.test/key-" + String(i).padStart(5, "0"),
                    "value-" + i,
                  ]),
                )
              : { app: "fixture" },
            ...(metadataTest
              ? {
                  annotations: {
                    "a-config": JSON.stringify({
                      name: "demo",
                      items: Array.from({ length: 500 }, (_, i) => "item-" + i),
                    }),
                    "b-empty": "",
                    "c-simple": "team-1",
                    "kubectl.kubernetes.io/last-applied-configuration":
                      '{"id":9007199254740993}',
                    test: "<p>literal markup</p>",
                  },
                }
              : {}),
          },
          spec: {
            ...(podPage
              ? {
                  priority: 0,
                  serviceAccountName: "default",
                  terminationGracePeriodSeconds: 30,
                  restartPolicy: "OnFailure",
                  securityContext: { runAsNonRoot: true },
                }
              : {}),
            ...(configTest
              ? {
                  volumes: manyBindings
                    ? [{ name: "cache", emptyDir: { sizeLimit: "64Mi" } }]
                    : manyVolumes
                      ? Array.from({ length: 1000 }, (_, i) => ({
                          name: "volume-" + String(i).padStart(4, "0"),
                          emptyDir: { sizeLimit: i + 1 + "Mi" },
                        }))
                      : [
                          {
                            name: "identity",
                            projected: {
                              sources: [
                                {
                                  secret: {
                                    name: "ref",
                                    items: [{ key: "ca", path: "ca.pem" }],
                                  },
                                },
                                {
                                  serviceAccountToken: {
                                    path: "token",
                                    expirationSeconds: 3600,
                                  },
                                },
                              ],
                            },
                          },
                          {
                            name: "data",
                            persistentVolumeClaim: {
                              claimName: "store",
                              readOnly: true,
                            },
                          },
                          { name: "cache", emptyDir: { sizeLimit: "64Mi" } },
                        ],
                  dnsConfig: { options: [{ name: "ndots", value: "1" }] },
                  dnsPolicy: "ClusterFirst",
                  schedulerName: "default-scheduler",
                  priority: 0,
                  preemptionPolicy: "Never",
                  nodeSelector: { pool: "batch" },
                  tolerations: [
                    {
                      key: "dedicated",
                      operator: "Exists",
                      tolerationSeconds: 0,
                    },
                  ],
                  affinity: {
                    podAntiAffinity: {
                      requiredDuringSchedulingIgnoredDuringExecution: [
                        { topologyKey: "kubernetes.io/hostname" },
                      ],
                    },
                  },
                }
              : {}),
            containers: [
              {
                name: "app",
                ...(configTest
                  ? {
                      volumeMounts: manyBindings
                        ? Array.from({ length: 1000 }, (_, i) => ({
                            name: "cache",
                            mountPath: "/data/" + i,
                          }))
                        : [
                            {
                              name: "identity",
                              mountPath: "/var/run/id",
                              readOnly: true,
                            },
                          ],
                    }
                  : {}),
                image: "fixture.invalid/demo:1",
                ports: manyBindings
                  ? Array.from({ length: 1000 }, (_, i) => ({
                      containerPort: 3000 + i,
                    }))
                  : configTest
                    ? [{ name: "http", containerPort: 80, hostPort: 8080 }]
                    : [{ containerPort: 80 }],
                resources: { requests: { cpu: "50m", memory: "128Mi" } },
                env: [
                  { name: "MODE", value: "demo" },
                  {
                    name: "SOURCE",
                    valueFrom: { secretKeyRef: { name: "ref", key: "key" } },
                  },
                ],
              },
            ],
            initContainers: [
              {
                name: "setup",
                image: "fixture.invalid/demo:1",
                ...(configTest
                  ? {
                      volumeDevices: [
                        { name: "data", devicePath: "/dev/test" },
                      ],
                      ports: [{ containerPort: 53, protocol: "UDP" }],
                    }
                  : {}),
              },
            ],
            nodeName: "worker",
          },
          status: {
            ...(podPage
              ? {
                  phase: "Pending",
                  ...(longPod
                    ? {
                        message: Array.from(
                          { length: 2000 },
                          (_, i) => "Reason " + i,
                        ).join("\n"),
                      }
                    : {}),
                  qosClass: "Burstable",
                  conditions: [
                    {
                      type: "PodScheduled",
                      status: "False",
                      reason: "Unschedulable",
                      message: "Insufficient memory",
                      lastTransitionTime: "2026-01-02T03:04:05Z",
                    },
                    {
                      type: "Ready",
                      status: "False",
                      reason: "ContainersNotReady",
                    },
                  ],
                }
              : {}),
            ...(configTest
              ? {
                  podIPs: [{ ip: "192.0.2.1" }, { ip: "2001:db8::1" }],
                  hostIP: "192.0.2.2",
                }
              : {}),
            podIP: "192.0.2.1",
            initContainerStatuses: [
              {
                name: "setup",
                ready: false,
                restartCount: 1,
                state: { waiting: { reason: "CrashLoopBackOff" } },
                ...(podPage
                  ? {
                      lastState: {
                        terminated: { reason: "OOMKilled", exitCode: 137 },
                      },
                    }
                  : {}),
              },
            ],
            containerStatuses: [
              {
                name: "app",
                ready: true,
                restartCount: 0,
                state: { running: {} },
              },
            ],
          },
        },
      });
    }
    const value = {
      sources: hosted
        ? {
            type: "sources",
            accounts: [{ id: "g", label: "Team", provider: "google" }],
            sources: [],
          }
        : savedProfile
          ? {
              ...sources,
              accounts: [{ id: "g", label: "Team", provider: "google" }],
            }
          : sources,
      projects: {
        type: "projects",
        projects: [{ id: "project-a", name: "Team" }],
      },
      clusters: {
        type: "clusters",
        page: {
          clusters: [
            {
              project: "project-a",
              name: "fixture-cluster",
              location: "location-a",
              status: "RUNNING",
              endpoints: ["dns"],
            },
          ],
          unreachable: [],
        },
      },
      capabilities: {
        type: "capabilities",
        yamlEdits: yamlEdit || yamlDisabled,
        portForwarding: forwardTest || accessDisabled,
        mode: hosted ? "hosted" : "localWeb",
        providers: hosted ? ["google"] : ["kubeconfig", "adc", "google"],
      },
      oidcInfo: {
        type: "oidcInfo",
        revoked,
        state: revoked ? "reconnect" : selection ? "ready" : "none",
        eligible: false,
        share: false,
        revision: 0,
      },
      localChoices: {
        type: "localChoices",
        saved: savedProfile
          ? [
              {
                label: "Development",
                selection: { type: "local", source: "s", context: "sample" },
              },
            ]
          : [],
      },
      connect: {
        type: "connected",
        connection: "c",
        namespace: "default",
        oidc: !hosted,
      },
      kinds: { type: "kinds", kinds },
      disconnect: { type: "disconnected" },
      logout: { type: "loggedOut" },
    }[body.type];
    if (value) return reply(value);
  }
  if (
    path === "/api/v1/subscribe" &&
    ["clusterInfo", "workloads"].includes(body.type)
  ) {
    nodeRequests.push(body);
    const allocation = {
      requested: 1.75,
      limit: 5,
      invalidLimit: false,
      missingLimits: 1,
    };
    const payload =
      body.type === "clusterInfo"
        ? {
            type: "clusterInfo",
            nodes: [
              {
                name: "example-node",
                ready: true,
                allocatableCpu: 4,
                allocatableMemory: 8,
                cpu: 1.25,
                memory: 2.5,
                timestamp: new Date().toISOString(),
              },
            ],
            nodesError: null,
            metricsError: null,
          }
        : {
            type: "workloads",
            charts: infoTest
              ? [
                  {
                    kind: "Pod",
                    resource: "Pod",
                    counts: { running: 1, pending: 1, failed: 1 },
                  },
                  {
                    kind: "Deployment",
                    resource: "Deployment",
                    counts: { ready: 20, notReady: 2 },
                  },
                  {
                    kind: "DaemonSet",
                    resource: "DaemonSet",
                    counts: { ready: 5 },
                  },
                  {
                    kind: "ReplicaSet",
                    resource: "ReplicaSet",
                    counts: {},
                    error: "forbidden",
                  },
                  { kind: "StatefulSet", resource: "StatefulSet", counts: {} },
                  {
                    kind: "Job",
                    resource: "Job",
                    counts: { succeeded: 111, error: 8 },
                  },
                  {
                    kind: "CronJob",
                    resource: "CronJob",
                    counts: { scheduled: 500, suspended: 6 },
                  },
                ]
              : [],
            allocations: {
              "example-node": {
                cpu: allocation,
                memory: { ...allocation, limit: 1.75, missingLimits: 0 },
              },
            },
          };
    if (infoTest && payload.type === "clusterInfo") {
      const row = payload.nodes[0];
      for (let i = 1; i < 10000; i++)
        payload.nodes.push({
          ...row,
          name: "worker-" + String(i).padStart(5, "0"),
          ready: i % 100 !== 1,
          cpu: i % 2 ? 0.75 : 1.75,
        });
    }
    return route.fulfill({
      contentType: "application/x-ndjson",
      body:
        JSON.stringify({
          sequence: 1,
          generation: body.view.generation,
          subscription: body.type,
          payload,
        }) + "\n",
    });
  }
  if (
    path === "/api/v1/subscribe" &&
    ["clusterHistory", "podHistory"].includes(body.type)
  ) {
    historyRequests.push(body);
    const end = Math.floor(Date.now() / 60000) * 60000;
    const points = Array.from({ length: 60 }, (_, i) => ({
      timestamp: end - (59 - i) * 60000,
      cpu: i === 23 ? null : 0.1 + Math.sin(i / 3) * 0.07,
      memory: 0.25 + i / 400,
      ready: body.type === "clusterHistory" ? (i >= 30 ? 9900 : 9800) : null,
    }));
    const packet =
      historyRequests.length === 2
        ? { error: { code: "forbidden", retryable: false } }
        : {
            sequence: 1,
            generation: (body.object || body).view.generation,
            subscription: "history",
            payload: { type: "metricHistory", end, points, partial: false },
          };
    return route.fulfill({
      contentType: "application/x-ndjson",
      body: JSON.stringify(packet) + "\n",
    });
  }
  if (path === "/api/v1/subscribe" && body.type === "fluxGraph") {
    graphRequests.push(body);
    const {
      name,
      view: { generation, resource },
    } = body.object;
    const node = (name, resource, status = "Ready") => ({
      resource,
      expandable: false,
      row: { name, uid: name + "-uid", namespace: "delivery", status },
    });
    const item = (name, resource, scope = "applied", status) => ({
      node: node(name, resource, status),
      scope,
    });
    const edge = (from, to, relation = "owner") => ({
      from: from + "-uid",
      to: to + "-uid",
      relation,
    });
    let snapshot = {
      root: node(name, resource),
      nodes: [
        item("api", "Deployment"),
        item("api-01", "Pod", "descendant", "Running"),
        item("api-02", "Pod", "descendant", "Failed"),
        item("web", "Service", "external"),
        item("storage", "HelmRelease"),
      ],
      edges: [
        edge("api", "api-01"),
        edge("api", "api-02"),
        edge("web", "api-02", "selects"),
      ],
      issues: [],
      truncated: false,
    };
    if (name === "storage") {
      snapshot.nodes = [
        item("database", "Deployment"),
        item("database-01", "Pod", "descendant", "Running"),
      ];
      snapshot.edges = [edge("database", "database-01")];
    } else if (graphScenario === "stale") {
      snapshot.root.row.uid = "different-uid";
    } else if (graphScenario === "omitted") {
      snapshot.nodes = [item("web", "Service", "external")];
      snapshot.edges = [];
      snapshot.truncated = true;
    } else if (graphScenario === "partial") {
      snapshot.nodes = snapshot.nodes.slice(0, 1);
      snapshot.edges = [];
      snapshot.issues = [
        { label: "Cluster", parent: null, reason: "forbidden" },
      ];
    } else if (graphScenario === "large") {
      snapshot.nodes = [item("api", "Deployment")];
      snapshot.edges = [];
      for (let i = 0; i < 10000; i++) {
        const pod = "api-" + String(i).padStart(5, "0");
        snapshot.nodes.push(item(pod, "Pod", "descendant", "Running"));
        snapshot.edges.push(edge("api", pod));
      }
    }
    const frames = [{ type: "fluxGraph", snapshot }, { type: "end" }];
    return route.fulfill({
      contentType: "application/x-ndjson",
      body: frames
        .map(
          (payload, i) =>
            JSON.stringify({
              generation,
              sequence: i + 1,
              subscription: "graph",
              payload,
            }) + "\n",
        )
        .join(""),
    });
  }
  if (path === "/api/v1/subscribe" && body.type === "flux") {
    fluxRequests.push(body);
    const generation = body.view.generation;
    const node = (name, resource, expandable = false, status = "Ready") => ({
      resource,
      expandable,
      row: { uid: name + "-uid", name, namespace: "delivery", status },
      revision: resource === "GitRepository" ? "main@sha1:00000000" : null,
      reason: status === "Failed" ? "ReconciliationFailed" : null,
    });
    const edge = (from, to, relation = "source") => ({
      from: from + "-uid",
      to: to + "-uid",
      relation,
    });
    let snapshot = {
      nodes: [
        node("platform", "GitRepository"),
        node("frontend", "Kustomization", true),
        node("storage", "HelmRelease", true, "Failed"),
        node("orphan", "Kustomization", true, "Suspended"),
      ],
      edges: [edge("platform", "frontend"), edge("platform", "storage")],
      issues: [
        {
          parent: "orphan-uid",
          label: "GitRepository / missing",
          reason: "unresolved",
        },
      ],
    };
    if (body.parent) {
      snapshot = {
        nodes: [
          node("worker", "Deployment", true),
          node("credentials", "Secret"),
        ],
        edges: [
          edge("frontend", "worker", "inventory"),
          edge("frontend", "credentials", "inventory"),
        ],
        issues: [],
      };
      if (body.parent.name === "worker")
        snapshot = {
          nodes: [node("frontend", "Kustomization", true)],
          edges: [edge("worker", "frontend", "owner")],
          issues: [],
        };
    } else if (fluxScenario === "large") {
      snapshot = {
        nodes: Array.from({ length: 10000 }, (_, i) =>
          node(
            "source-" + String(i).padStart(5, "0"),
            "GitRepository",
            false,
            i === 9999 ? "Failed" : "Ready",
          ),
        ),
        edges: [],
        issues: [],
      };
    } else if (fluxScenario === "partial") {
      snapshot = {
        nodes: [node("new", "GitRepository")],
        edges: [],
        issues: [{ parent: null, label: "API groups", reason: "forbidden" }],
      };
    }
    const frames = [
      { type: "flux", snapshot },
      fluxScenario === "broken" ? { type: "flux", snapshot } : { type: "end" },
    ];
    return route.fulfill({
      contentType: "application/x-ndjson",
      body: frames
        .map(
          (payload, i) =>
            JSON.stringify({
              generation,
              sequence: i + 1,
              subscription: "flux",
              payload,
            }) + "\n",
        )
        .join(""),
    });
  }
  if (path === "/api/v1/subscribe" && body.type === "routes") {
    routeRequests.push(body);
    const generation = body.view.generation;
    const hosts = Array.from(
      { length: 10000 },
      (_, i) => "web-" + String(i).padStart(5, "0") + ".example.test",
    );
    const resource = "HTTPRoute";
    const snapshot = {
      sources: [
        {
          kind: resource,
          resource,
          row: {
            uid: "route-uid",
            namespace: "default",
            name: "portal",
            status: "Accepted",
          },
          addresses: ["192.0.2.1"],
          parents: [
            {
              kind: "Gateway",
              name: "edge",
              namespace: "gateway",
              section: "https",
              port: 443,
              status: "Accepted",
              gatewayKnown: true,
              listenersPartial: false,
              listeners: [{ host: hosts[0], description: "HTTPS · 443" }],
              evidence: ["ResolvedRefs"],
            },
          ],
          rules: [
            {
              hosts,
              matches: [
                {
                  path: "/store",
                  method: "GET",
                  mode: "Prefix",
                  conditions: ["Header X-Client"],
                },
              ],
              backends: [
                {
                  namespace: "remote",
                  serviceName: "example-service",
                  label: "example-service:80",
                  weight: 1,
                  filters: [],
                },
              ],
              filters: [],
            },
            {
              hosts: [hosts[0]],
              matches: [
                { path: "/v1", method: "", mode: "Prefix", conditions: [] },
              ],
              backends: [],
              filters: ["RequestRedirect 302"],
            },
          ],
        },
      ],
      matchLimit: 64000,
      truncated: false,
      issues:
        routeScenario === "partial"
          ? [{ kind: "Ingress", namespace: "default", reason: "Access denied" }]
          : [],
    };
    const frames = [
      { type: "routes", snapshot },
      routeScenario === "double"
        ? { type: "routes", snapshot }
        : { type: "end" },
    ];
    return route.fulfill({
      contentType: "application/x-ndjson",
      body: frames
        .map(
          (payload, i) =>
            JSON.stringify({
              generation,
              sequence: i + 1,
              subscription: "routes",
              payload,
            }) + "\n",
        )
        .join(""),
    });
  }
  if (path === "/api/v1/subscribe" && body.type === "podMetrics") {
    metricsRequests.push(body);
    const count = metricsRequests.length;
    return route.fulfill({
      contentType: "application/x-ndjson",
      body:
        JSON.stringify({
          sequence: 1,
          generation: body.object.view.generation,
          subscription: "metrics",
          payload: {
            type: "podMetrics",
            timestamp: new Date().toISOString(),
            partial: count === 3,
            containers: [
              { name: "app", cpu: 0.0125 * count, memory: 0.125 / count },
              { name: "setup", cpu: 0.035, memory: 0.0625 },
            ],
          },
        }) + "\n",
    });
  }
  if (path === "/api/v1/subscribe" && body.type === "podUsage") {
    usageRequests.push(body.view);
    const samples = [
      {
        name: "example-pod",
        uid: "id-example-pod",
        namespace:
          body.view.namespace || (gatewayClassView ? "remote" : "default"),
        timestamp: new Date().toISOString(),
        containers: [{ name: "app", cpu: 1.12345, memory: 1.12345 }],
      },
    ];
    if (
      (workloadTest || selectorTest || routingTest || scalerTest) &&
      !largeSnapshot
    ) {
      for (let i = 1; i < 10000; i++) {
        samples.push({
          ...samples[0],
          name: "replica-" + i,
          uid: "replica-" + i,
        });
      }
    }
    if (routingTest && body.view.namespace === "remote" && omitRemote)
      samples.pop();
    return route.fulfill({
      contentType: "application/x-ndjson",
      body:
        JSON.stringify({
          sequence: 1,
          generation: body.view.generation,
          subscription: "usage",
          payload: { type: "podUsage", samples },
        }) + "\n",
    });
  }
  if (path === "/api/v1/subscribe" && body.type === "podLogs") {
    logRequests.push(body);
    const frames = [
      ...(consoleWrap
        ? [
            {
              type: "log",
              chunk:
                "界".repeat(48) + "wide-hit\n" + "W".repeat(280) + "far-hit\n",
            },
          ]
        : []),
      { type: "log", chunk: "one🌱\npar" },
      { type: "log", chunk: "tial\nlast\n" },
      { type: "end" },
    ];
    return route.fulfill({
      contentType: "application/x-ndjson",
      body: frames
        .map(
          (payload, i) =>
            JSON.stringify({
              sequence: i + 1,
              generation: body.object.view.generation,
              subscription: "logs",
              payload,
            }) + "\n",
        )
        .join(""),
    });
  }
  if (path === "/api/v1/subscribe") {
    const { generation, resource, namespace } = body.view;
    views.push(body);
    if (
      (scalerTest && resource === deniedWorkload) ||
      (parentTest && denyRoute && resource === "GRPCRoute") ||
      (routingTest && denyService && resource === "Service") ||
      (((namespaceTest && resource === "Namespace") ||
        (workloadTest && resource === "ReplicaSet")) &&
        views.filter((r) => r.view.resource === resource).length === 2)
    ) {
      return route.fulfill({
        contentType: "application/x-ndjson",
        body:
          JSON.stringify({ error: { code: "forbidden", retryable: false } }) +
          "\n",
      });
    }
    const k = kinds.find((k) => k.id === resource);
    const objects = (
      k.kind === "Namespace"
        ? namespaceTest || forwardAlerts
          ? Array.from(
              { length: 10000 },
              (_, i) => "team-" + String(i).padStart(5, "0"),
            )
          : ["default", "team"]
        : ["example-" + resource.toLowerCase()]
    ).map((name) => ({
      apiVersion: k.group ? k.group + "/v1" : "v1",
      kind: k.kind,
      metadata: {
        uid: "id-" + name,
        name,
        namespace: k.namespaced ? namespace || "default" : undefined,
        resourceVersion: "1",
        creationTimestamp: youngPod
          ? new Date(Date.now() - 10000).toISOString()
          : "2026-01-01T10:00:00Z",
      },
      ...(k.kind === "Secret"
        ? {
            type: "Opaque",
            keys: Array.from({ length: 500 }, (_, i) =>
              i === 0 ? "a-" + "x".repeat(200) + "-end" : "example-key-" + i,
            ),
          }
        : k.kind === "Pod"
          ? {
              status: {
                phase: "Running",
                containerStatuses: [
                  {
                    name: "app",
                    ready: true,
                    restartCount: 0,
                    state: { running: {} },
                  },
                ],
              },
              spec: {
                containers: [{ name: "app", image: "fixture.invalid/demo:1" }],
              },
            }
          : { status: { phase: "Running" }, spec: { clusterIP: "192.0.2.1" } }),
    }));
    if (
      (workloadTest || selectorTest || routingTest || scalerTest) &&
      !largeSnapshot
    ) {
      const o = objects[0];
      if (selectorTest || routingTest || scalerTest) {
        if (k.kind === "Ingress") {
          o.spec = { defaultBackend: { service: { name: "example-service" } } };
        } else if (["HTTPRoute", "GRPCRoute"].includes(k.kind)) {
          o.spec = {
            rules: [
              {
                backendRefs: [{ name: "example-service", namespace: "remote" }],
              },
            ],
          };
        } else if (k.kind === "Pod") {
          o.metadata.labels = { app: "portal", tier: "web" };
          o.spec.containers[0].envFrom = [
            { configMapRef: { name: "example-configmap" } },
            { secretRef: { name: "example-secret" } },
          ];
          o.spec.imagePullSecrets = [{ name: "example-secret" }];
        } else if (k.kind === "Service")
          o.spec.selector = { app: "portal", tier: "web" };
        else if (k.kind === "NetworkPolicy")
          o.spec.podSelector = {
            matchExpressions: [
              { key: "tier", operator: "In", values: ["web"] },
            ],
          };
        else if (k.kind === "PodDisruptionBudget")
          o.spec.selector = { matchLabels: { app: "portal" } };
      }
      if (parentTest) {
        if (["HTTPRoute", "GRPCRoute"].includes(k.kind)) {
          o.metadata.namespace = "apps";
          o.spec.parentRefs = [
            { name: "example-gateway", namespace: "default" },
          ];
        }
        if (k.kind === "Gateway")
          o.spec.gatewayClassName = "example-gatewayclass";
        if (k.kind === "Ingress")
          o.spec.ingressClassName = "example-ingressclass";
        if (gatewayClassView && (k.kind === "Pod" || k.kind === "Service"))
          o.metadata.namespace = "remote";
      }
      if (k.kind === "ReplicaSet" || k.kind === "Pod") {
        const parent = k.kind === "Pod" ? "ReplicaSet" : "Deployment";
        o.metadata.ownerReferences = [
          {
            apiVersion: "apps/v1",
            kind: parent,
            uid: "id-example-" + parent.toLowerCase(),
            controller: true,
          },
        ];
      }
      if (k.kind === "Pod") {
        o.spec.containers[0].resources = {
          requests: { cpu: "600m", memory: "512Mi" },
          limits: { cpu: "2", memory: "2Gi" },
        };
        for (let i = 1; i < 10000; i++) {
          const name = "replica-" + i;
          objects.push({ ...o, metadata: { ...o.metadata, name, uid: name } });
        }
      }
      if (k.kind === "Deployment") {
        o.spec = { replicas: 10000 };
        o.status = { availableReplicas: 10000 };
      }
      if (scalerTest) {
        if (k.kind.endsWith("PodAutoscaler"))
          o.spec = scalerSpec(k.kind, "Deployment");
        if (k.kind === "Deployment" || k.kind === "StatefulSet")
          o.spec.selector = {
            matchLabels: { app: k.kind === "Deployment" ? "portal" : "other" },
          };
      }
    }
    if (
      routingTest &&
      body.namespaces?.includes("remote") &&
      (k.kind === "Service" || k.kind === "Pod")
    ) {
      const local = objects.slice();
      for (const entry of local)
        objects.push({
          ...entry,
          metadata: { ...entry.metadata, namespace: "remote" },
        });
    }
    if (calendarTest && k.kind === "CronJob") {
      const base = objects[0];
      const make = (name, spec) => ({
        ...base,
        metadata: { ...base.metadata, name, uid: "uid-" + name },
        spec,
      });
      const list = manyJobs
        ? Array.from({ length: 10000 }, (_, i) =>
            make("backup-" + String(i).padStart(5, "0"), {
              schedule: "*/5 * * * *",
              timeZone: "UTC",
            }),
          )
        : [
            make("monitor", { schedule: "*/10 * * * *", timeZone: "UTC" }),
            make("sync", { schedule: "@hourly", timeZone: "UTC" }),
            make("report", {
              schedule: "30 2 * * *",
              timeZone: "Europe/Amsterdam",
            }),
            make("test", { schedule: "0 2 * * 1" }),
            make("invalid", { schedule: "not a schedule" }),
            make("suspended", { schedule: "* * * * *", suspend: true }),
          ];
      objects.splice(0, 1, ...list);
    }
    if (infoTest && !largeSnapshot && k.kind === "Pod") {
      for (const phase of ["Pending", "Failed"]) {
        objects.push({
          ...objects[0],
          metadata: {
            ...objects[0].metadata,
            uid: phase,
            name: phase.toLowerCase() + "-pod",
          },
          status: { phase },
        });
      }
    }
    if (volumeTest && k.kind === "Namespace")
      for (const entry of objects)
        entry.status = {
          phase: entry.metadata.name === "default" ? "Active" : "Terminating",
        };
    if (volumeTest && k.kind.startsWith("PersistentVolume"))
      objects[0].status = {
        phase: volumeMode === "released" ? "Released" : "Bound",
      };
    if (k.kind === "Node") {
      objects[0].spec = { unschedulable: true };
      objects[0].status = {
        addresses: [{ type: "InternalIP", address: "192.0.2.10" }],
        nodeInfo: { kubeletVersion: "v1.32.0" },
        conditions: [
          { type: "Ready", status: "True" },
          { type: "DiskPressure", status: "True" },
        ],
      };
    }
    if (k.kind === "Widget") {
      objects[0].status = {
        phase: "Running",
        conditions: [{ type: "Ready", status: "False" }],
      };
    }
    if (tableTest && k.kind === "Widget") objects[0].status = {};
    if (forwardTest && k.kind === "Pod")
      objects[0].spec = {
        containers: [{ name: "app", ports: [{ containerPort: 80 }] }],
      };
    if (forwardTest && k.kind === "Service")
      objects[0].spec = {
        ports: [
          { port: 443, targetPort: "web" },
          { port: 53, protocol: "UDP" },
        ],
      };
    if (actionTest && k.kind === "Deployment") {
      const first = objects[0];
      objects.push({
        ...first,
        metadata: {
          ...first.metadata,
          name: "second-deployment",
          uid: "second",
        },
      });
    }
    if (largeSnapshot && k.kind === "Pod") {
      if (tableTest)
        objects[0].metadata.name =
          "checkout-api-" + "rollout-".repeat(12) + "s7nzh";
      for (let i = 0; i < (benchmark ? 9999 : 512); i++) {
        const name = "zz-extra-" + i;
        objects.push({
          ...objects[0],
          metadata: { ...objects[0].metadata, uid: name, name },
        });
      }
      if (!benchmark) {
        objects[1].spec = {
          containers: [{ name: "api" }],
          initContainers: [{ name: "bootstrap" }],
          ephemeralContainers: [{ name: "debug" }],
        };
        objects[1].status = {
          phase: "Running",
          containerStatuses: [
            {
              name: "api",
              ready: false,
              state: { running: {} },
              restartCount: 1,
            },
          ],
          initContainerStatuses: [
            {
              name: "bootstrap",
              state: { terminated: { exitCode: 0, reason: "Completed" } },
            },
          ],
        };
      }
    }
    if (holdWorkloadRefresh && resource === "StatefulSet")
      await holdWorkloadRefresh;
    const requested = req.headers()["x-kubecmdr-snapshot"] === "pages-v1";
    if (!benchmark && ["Pod", "Namespace"].includes(resource))
      assert(requested);
    // Keep an older-server case exercising the JS-to-WASM paging fallback.
    const pages = requested && (!largeSnapshot || benchmark);
    const snapshot = pages
      ? Array.from(
          { length: Math.max(1, Math.ceil(objects.length / 256)) },
          (_, i) => ({
            type: "snapshotPage",
            offset: i * 256,
            total: objects.length,
            objects: objects.slice(i * 256, (i + 1) * 256),
          }),
        )
      : [
          {
            type: "change",
            change: {
              type: "snapshot",
              generation,
              resourceVersion: "1",
              objects,
            },
          },
        ];
    const frames = [
      ...snapshot,
      ...(secretTest &&
      resource === "Secret" &&
      views.filter((r) => r.view.resource === "Secret").length === 1
        ? [
            {
              type: "status",
              message: "Watch unavailable. Use manual refresh.",
            },
            ...["intermediate", "2", "3"].map((resourceVersion) => ({
              type: "change",
              change: {
                type: "upsert",
                generation,
                resourceVersion,
                object: {
                  ...objects[0],
                  metadata: { ...objects[0].metadata, resourceVersion },
                  keys: ["changed-" + resourceVersion, "next"],
                },
              },
            })),
          ]
        : []),
      ...(anchorTest && resource === "Pod"
        ? [
            {
              type: "change",
              change: {
                type: "upsert",
                generation,
                resourceVersion: "2",
                object: {
                  ...objects[0],
                  metadata: {
                    ...objects[0].metadata,
                    uid: "anchor",
                    name: "aaa-before",
                  },
                  spec: {
                    containers: Array.from({ length: 48 }, (_, i) => ({
                      name: "sidecar-" + i,
                    })),
                  },
                },
              },
            },
            {
              type: "change",
              change: {
                type: "delete",
                generation,
                resourceVersion: "3",
                name: "aaa-before",
                namespace: "default",
                uid: "anchor",
              },
            },
            {
              type: "change",
              change: {
                type: "upsert",
                generation,
                resourceVersion: "4",
                object: {
                  ...objects[0],
                  metadata: {
                    ...objects[0].metadata,
                    uid: "after",
                    name: "aaa-before",
                  },
                },
              },
            },
            {
              type: "change",
              change: {
                type: "snapshot",
                generation,
                resourceVersion: "5",
                objects: [...objects].reverse(),
              },
            },
            {
              type: "change",
              change: {
                type: "upsert",
                generation,
                resourceVersion: "6",
                object: {
                  ...objects[0],
                  metadata: {
                    ...objects[0].metadata,
                    uid: "middle",
                    name: "middle",
                  },
                },
              },
            },
          ]
        : []),
      ...(tableTest && resource === "Widget"
        ? [
            {
              type: "change",
              change: {
                type: "upsert",
                generation,
                resourceVersion: "2",
                object: { ...objects[0], status: { phase: "Active" } },
              },
            },
          ]
        : []),
      ...(scalerTest && resource === "HorizontalPodAutoscaler"
        ? ["StatefulSet", "Secret", "Deployment"].map((kind, i) => ({
            type: "change",
            change: {
              type: "upsert",
              generation,
              resourceVersion: String(i + 2),
              object: { ...objects[0], spec: scalerSpec(resource, kind) },
            },
          }))
        : []),
      ...(routingTest && !parentTest && resource === "HTTPRoute"
        ? [
            [
              { name: "example-service" },
              { name: "example-service", namespace: "remote" },
            ],
            [],
          ].map((backendRefs, i) => ({
            type: "change",
            change: {
              type: "upsert",
              generation,
              resourceVersion: String(i + 2),
              object: { ...objects[0], spec: { rules: [{ backendRefs }] } },
            },
          }))
        : []),
      ...(selectorTest && resource === "Service"
        ? ["other", "portal"].map((app, i) => ({
            type: "change",
            change: {
              type: "upsert",
              generation,
              resourceVersion: String(i + 2),
              object: {
                ...objects[0],
                spec: { ...objects[0].spec, selector: { app } },
              },
            },
          }))
        : []),
      ...(fileTest && resource === "Pod" && views.length > 1
        ? [
            { type: "status", message: "Reconnecting" },
            { type: "status", message: "Watching" },
          ]
        : []),
      {
        type: "status",
        message:
          (workloadTest && resource === "Deployment") ||
          (parentTest &&
            !gatewayClassView &&
            ["HTTPRoute", "GRPCRoute"].includes(resource))
            ? "Watching"
            : "Watch unavailable. Use manual refresh.",
      },
      { type: "end" },
    ];
    return route.fulfill({
      contentType: "application/x-ndjson",
      body:
        frames
          .map(
            (payload, i) =>
              JSON.stringify({
                generation,
                sequence: i + 1,
                subscription: "test",
                payload,
              }) + "\n",
          )
          .join("") + "\n",
    });
  }
  errors.push("unexpected request " + path);
  return route.abort();
}
const pause = (ms) => page.waitForTimeout(ms);
async function hasColors(png, colors, tolerance = 0) {
  return page.evaluate(
    async ({ data, colors, tolerance }) => {
      const img = await createImageBitmap(
        new Blob([Uint8Array.fromBase64(data)], { type: "image/png" }),
      );
      const canvas = document.createElement("canvas");
      canvas.width = img.width;
      canvas.height = img.height;
      const ctx = canvas.getContext("2d");
      ctx.drawImage(img, 0, 0);
      const pixels = ctx.getImageData(0, 0, img.width, img.height).data;
      const missing = new Set(colors);
      for (let i = 0; i < pixels.length; i += 4) {
        missing.delete(
          (pixels[i] << 16) | (pixels[i + 1] << 8) | pixels[i + 2],
        );
        if (tolerance) {
          for (const color of missing) {
            if (
              Math.abs(pixels[i] - (color >> 16)) <= tolerance &&
              Math.abs(pixels[i + 1] - ((color >> 8) & 255)) <= tolerance &&
              Math.abs(pixels[i + 2] - (color & 255)) <= tolerance
            )
              missing.delete(color);
          }
        }
        if (!missing.size) return true;
      }
      return false;
    },
    { data: png.toString("base64"), colors, tolerance },
  );
}
async function hasYamlPalette(png) {
  // At 11 px even the thickest part of a glyph may be antialiased.
  return (
    (await hasColors(png, [0x211e27])) &&
    (await hasColors(png, [0xffbc7a, 0x84e3c2], 16))
  );
}
async function shot(name) {
  await pause(400);
  await capture(page, { path: "../../target/live-" + name + ".png" });
}
const click = async (x, y) => {
  await page.mouse.click(x, y);
  await pause(420);
};
async function holdPrimaryChanges(afterSnapshot = false) {
  await page.evaluate((afterSnapshot) => {
    window.batchSizes = [];
    const next = window.gpuiNext;
    window.gpuiNext = async (id, paging) => {
      const data = await next(id, paging);
      if (data && !paging) {
        const { payload } = JSON.parse(data);
        if (payload.type === "podUsage")
          window.batchSizes.push(payload.samples.length);
      }
      if (!data || !paging) return data;
      const frame = JSON.parse(data)[1];
      // Deliver two consecutive rotations without a pause between them.
      if (
        frame.payload.change?.object?.kind === "Secret" &&
        frame.payload.change.resourceVersion === "2"
      )
        return data;
      if (
        afterSnapshot
          ? frame.sequence > 1
          : frame.payload.change?.type === "upsert"
      ) {
        await new Promise((resolve) => {
          window.releasePrimary = () => {
            delete window.releasePrimary;
            resolve();
          };
        });
      }
      return data;
    };
  }, afterSnapshot);
}
async function releasePrimaryChange() {
  await page.waitForFunction(() => !!window.releasePrimary, undefined, {
    timeout: 5000,
  });
  await page.evaluate(() => window.releasePrimary());
  await pause(450);
}
const allocationBars = async () =>
  hasColors(
    await capture(page, {
      clip: { x: 235, y: 132, width: 1480, height: 24 },
    }),
    [0x69469b, 0xdf8200],
  );
async function waitForAllocation() {
  for (let i = 0; i < 40; i++) {
    if (await allocationBars()) return;
    await pause(150);
  }
  throw new Error("Missing CPU and memory request and limit markers");
}
function scalerSpec(resource, kind) {
  const field =
    resource === "HorizontalPodAutoscaler" ? "scaleTargetRef" : "targetRef";
  return {
    [field]: {
      kind,
      name: "example-" + kind.toLowerCase(),
      apiVersion: kind === "Secret" ? "v1" : "apps/v1",
    },
  };
}
async function scalerInteractions() {
  await page.setViewportSize({ width: 1720, height: 800 });
  await holdPrimaryChanges();
  const watches = (before) =>
    views
      .slice(before)
      .map((r) => r.view.resource)
      .sort();
  for (const [y, kind] of [
    [434, "HorizontalPodAutoscaler"],
    [490, "VerticalPodAutoscaler"],
  ]) {
    const before = views.length;
    await click(53, y);

    assert.equal(views[before]?.view.resource, kind);
    await waitForAllocation();
    await shot("scaler-" + kind);
    assert.deepEqual(watches(before + 1), ["Deployment", "Pod", "ReplicaSet"]);
    assert.equal(usageRequests.at(-1).namespace, "default");
    if (kind === "HorizontalPodAutoscaler") {
      for (const [expected, hasBars] of [
        [["Pod", "StatefulSet"], false],
        [["Pod"], false],
        [["Deployment", "Pod", "ReplicaSet"], true],
      ]) {
        const index = views.length;
        await releasePrimaryChange();
        if (hasBars) await waitForAllocation();
        assert.deepEqual(watches(index), expected);
        assert.equal(await allocationBars(), hasBars);
      }
    }
    for (const { view } of views.slice(before)) {
      assert.equal(view.namespace, "default");
      assert.equal(view.generation, views[before].view.generation);
    }
  }
  deniedWorkload = "ReplicaSet";
  const partial = views.length;
  await click(1660, 64);
  await waitForAllocation();
  assert.deepEqual(watches(partial), [
    "Deployment",
    "Pod",
    "ReplicaSet",
    "VerticalPodAutoscaler",
  ]);
  deniedWorkload = "Deployment";
  const before = views.length;
  await click(1660, 64);
  await pause(500);
  assert.deepEqual(watches(before), [
    "Deployment",
    "ReplicaSet",
    "VerticalPodAutoscaler",
  ]);
  assert(!(await allocationBars()));
  deniedWorkload = undefined;
  await click(1660, 64);
  await waitForAllocation();
  await click(50, 183);
  await page.evaluate(() => (window.holdRelated = true));
  await click(53, 490);
  await page.waitForFunction(() => window.loadingRelated === 1, undefined, {
    timeout: 5000,
  });
  await click(50, 183);
  await page.waitForFunction(() => window.cancelledRelated === 1, undefined, {
    timeout: 5000,
  });
  assert.deepEqual(errors, []);
}
async function routeTableInteractions() {
  await page.setViewportSize({ width: 1720, height: 800 });
  await click(53, 294);
  await shot("routes");
  assert.equal(routeRequests.length, 1);
  const { view, namespaces } = routeRequests[0];
  assert.deepEqual(namespaces, ["default"]);
  assert.equal(view.resource, undefined);
  const bars = async () =>
    hasColors(
      await capture(page, {
        clip: { x: 1300, y: 140, width: 410, height: 31 },
      }),
      [0x69469b, 0xdf8200],
    );
  const waitBars = async () => {
    for (let i = 0; i < 50; i++) {
      if (await bars()) return;
      await pause(150);
    }
    throw new Error("Missing hostname usage");
  };
  await waitBars();
  assert.deepEqual(
    views
      .slice(1)
      .map((v) => v.view.resource)
      .sort(),
    ["Pod", "Service"],
  );
  for (const v of views.slice(1)) assert.equal(v.view.namespace, "remote");
  await shot("routes-ready");
  await click(472, 160);
  await shot("routes-expanded");
  assert.equal(reads.length, 0);
  await click(495, 189);
  await shot("routes-source");
  assert.deepEqual(reads[0]?.object, {
    view: {
      connection: view.connection,
      generation: view.generation,
      namespace: "default",
      resource: "HTTPRoute",
    },
    name: "portal",
    uid: "route-uid",
    namespace: "default",
  });
  await page.keyboard.press("Escape");
  await click(570, 64);
  await page.keyboard.type("redirect");
  await pause(500);
  assert(!(await bars()));
  assert.equal(routeRequests.length, 1);
  assert.equal(views.length, 3);
  await page.keyboard.press("Meta+a");
  await page.keyboard.press("Backspace");
  await waitBars();
  await click(1400, 130);
  await page.setViewportSize({ width: 650, height: 800 });
  await pause(450);
  await page.keyboard.press("Tab");
  await pause(450);
  await shot("routes-narrow");
  assert(
    await hasColors(
      await capture(page, { clip: { x: 459, y: 117, width: 180, height: 24 } }),
      [0xffebdb],
    ),
    "Reveal focused Memory header",
  );
  await page.keyboard.press("Enter");
  await page.setViewportSize({ width: 1720, height: 800 });
  await pause(400);
  await page.mouse.move(670, 360);
  await page.mouse.wheel(0, 60000);
  await shot("routes-scrolled");
  await click(590, 64);
  await page.keyboard.type("web-09999");
  await pause(500);
  await waitBars();
  await shot("routes-filter");
  assert.equal(routeRequests.length, 1);
  const before = views.length;
  routeScenario = "double";
  await click(1666, 64);
  await shot("routes-interrupted");
  assert.equal(routeRequests.length, 2);
  assert.equal(views.length, before);
  assert(!(await bars()));
  routeScenario = "partial";
  await click(1666, 64);
  await pause(1100);
  await shot("routes-partial");
  assert(
    await hasColors(
      await capture(page, {
        clip: { x: 1520, y: 117, width: 180, height: 24 },
      }),
      [0xac400f],
    ),
    "Memory sort survives refresh and an interrupted read",
  );
  assert.equal(routeRequests.length, 3);
  assert.equal(views.length, before + 2);
  await page.evaluate(() => (window.holdRelated = true));
  await click(1666, 64);
  await page.waitForFunction(() => window.loadingRelated === 1, undefined, {
    timeout: 5000,
  });
  await click(50, 183);
  await page.waitForFunction(() => window.cancelledRelated === 1, undefined, {
    timeout: 5000,
  });
  assert.deepEqual(errors, []);
}
async function parentInteractions() {
  await page.evaluate(() => {
    const next = window.gpuiNext,
      cancel = window.gpuiCancel;
    const active = new Set();
    window.frozenRoutes = 0;
    window.gpuiNext = async (id, paging) => {
      if (active.has(id)) return new Promise(() => {});
      const data = await next(id, paging);
      if (data && paging && JSON.parse(data)[1].payload.message === "Watching")
        active.add(id);
      return data;
    };
    window.gpuiCancel = (id) => {
      if (active.delete(id)) window.frozenRoutes++;
      cancel(id);
    };
  });
  await page.setViewportSize({ width: 1720, height: 800 });
  for (const [y, kind, required] of [
    [322, "Gateway", ["HTTPRoute", "GRPCRoute"]],
    [294, "GatewayClass", ["HTTPRoute", "GRPCRoute", "Gateway"]],
    [406, "IngressClass", ["Ingress"]],
  ]) {
    gatewayClassView = kind === "GatewayClass";
    const before = views.length;
    await click(53, y + 28);
    await waitForAllocation();
    await shot("parents-" + kind);
    if (kind === "Gateway")
      assert.equal(
        await page.evaluate(() => window.frozenRoutes),
        2,
        "A denied Pod watch should freeze both live route inputs",
      );
    const active = views.slice(before);
    assert.equal(active[0].view.resource, kind);
    assert.deepEqual(
      active
        .slice(1)
        .map((r) => r.view.resource)
        .sort(),
      [...required, "Service", "Pod"].sort(),
    );
    for (const { view } of active) {
      assert.equal(view.generation, active[0].view.generation);
      const expected =
        kind !== "Gateway"
          ? null
          : view.resource === "Gateway"
            ? "default"
            : ["Pod", "Service"].includes(view.resource)
              ? "remote"
              : null;
      assert.equal(view.namespace, expected, view.resource);
    }
    assert.deepEqual(
      usageRequests.at(-1),
      active.find((r) => r.view.resource === "Pod").view,
    );
  }
  await click(585, 64);
  await page.keyboard.type("z");
  const empty = views.length;
  await click(1658, 64);
  await pause(500);
  assert.deepEqual(
    views.slice(empty).map((r) => r.view.resource),
    ["IngressClass"],
    "No supporting reads for empty search results",
  );
  await click(585, 64);
  await page.keyboard.press("Backspace");
  await waitForAllocation();
  denyRoute = true;
  const before = views.length;
  await click(53, 350);
  await shot("parents-denied");
  assert(!(await allocationBars()));
  assert(
    !views
      .slice(before)
      .some((r) => ["Pod", "Service"].includes(r.view.resource)),
    "Do not compute a partial Gateway total",
  );
  denyRoute = false;
  await page.evaluate(() => (window.holdRelated = true));
  await click(1658, 64);
  await page.waitForFunction(() => window.loadingRelated === 2, undefined, {
    timeout: 5000,
  });
  await click(50, 183);
  await page.waitForFunction(() => window.cancelledRelated === 2, undefined, {
    timeout: 5000,
  });
  assert.deepEqual(errors, []);
}
async function routingInteractions() {
  await page.setViewportSize({ width: 1720, height: 800 });
  await holdPrimaryChanges();
  for (const [y, kind] of [
    [350, "Ingress"],
    [294, "GRPCRoute"],
    [322, "HTTPRoute"],
  ]) {
    const before = views.length;
    await click(53, y + 28);
    await waitForAllocation();
    await shot("routing-" + kind);
    const primary = views[before].view;
    assert.equal(primary.resource, kind);
    assert.equal(primary.namespace, "default");
    assert.deepEqual(
      views
        .slice(before + 1)
        .map((r) => r.view.resource)
        .sort(),
      ["Pod", "Service"],
    );
    const ns = kind === "Ingress" ? "default" : "remote";
    for (const { view } of views.slice(before + 1)) {
      assert.equal(view.namespace, ns);
      assert.equal(view.generation, primary.generation);
    }
    assert.equal(usageRequests.at(-1).namespace, ns);
    assert(
      await allocationBars(),
      kind + " usage should include requests and limits",
    );
  }
  const count = views.length;
  omitRemote = true;
  await page.evaluate(() => (window.batchSizes = []));
  await releasePrimaryChange();
  await page.waitForFunction(() => window.batchSizes.length === 2, undefined, {
    timeout: 10000,
  });
  assert.deepEqual(
    await page.evaluate(() => window.batchSizes.sort((a, b) => a - b)),
    [9999, 10000],
  );
  await shot("routing-changed");
  assert.deepEqual(
    views
      .slice(count)
      .map((r) => r.view.resource)
      .sort(),
    ["Pod", "Service"],
  );
  for (const item of views.slice(count))
    assert.deepEqual(item.namespaces, ["default", "remote"]);
  assert.deepEqual(
    usageRequests
      .slice(-2)
      .map((v) => v.namespace)
      .sort(),
    ["default", "remote"],
  );
  assert(
    !(await allocationBars()),
    "A missing remote Pod must leave the entire route blank",
  );
  omitRemote = false;
  await click(585, 64);
  await page.keyboard.type("z");
  await pause(500);
  assert.equal(
    views.length,
    count + 2,
    "Filtering out all routes should close every supporting watch",
  );
  await page.keyboard.press("Backspace");
  await shot("routing-restored");
  for (let i = 0; i < 20 && !(await allocationBars()); i++) await pause(150);
  assert(
    await allocationBars(),
    "Clearing search should restore complete multi-namespace totals",
  );
  assert.equal(views.length, count + 4);
  await releasePrimaryChange();
  assert.equal(
    views.length,
    count + 4,
    "Removing every backend must not open a cluster-wide watch",
  );
  assert(!(await allocationBars()));
  denyService = true;
  await click(53, 322);
  await pause(450);
  assert(!(await allocationBars()));
  const denied = views.length;
  await click(585, 64);
  await page.keyboard.type("e");
  await pause(500);
  assert.equal(
    views.length,
    denied,
    "Matching the same route must not retry a denied support watch",
  );
  denyService = false;
  await click(1660, 64);
  await waitForAllocation();
  await shot("routing-retry");
  assert(
    await allocationBars(),
    "Refresh should retry a denied Service lookup",
  );
  assert.deepEqual(errors, []);
}
async function selectorInteractions() {
  await page.setViewportSize({ width: 1720, height: 800 });
  await holdPrimaryChanges();
  for (const [y, kind] of [
    [322, "Service"],
    [296, "NetworkPolicy"],
    [378, "ConfigMap"],
    [406, "PodDisruptionBudget"],
    [434, "Secret"],
  ]) {
    const before = views.length;
    await click(53, y);
    await waitForAllocation();
    await shot("selector-" + kind);
    assert.deepEqual(
      views.slice(before).map((r) => r.view.resource),
      [kind, "Pod"],
    );
    const source = views.at(-1).view;
    assert.equal(source.namespace, "default");
    assert.equal(source.generation, views[before].view.generation);
    assert.deepEqual(usageRequests.at(-1), source);
    assert(
      await allocationBars(),
      kind + " usage should include requests and limits",
    );
    if (kind === "Service") {
      for (const expected of [false, true]) {
        await releasePrimaryChange();
        assert.equal(
          await allocationBars(),
          expected,
          "Recompute after a Service selector change",
        );
      }
    }
  }
  assert(!calls.includes("revealSecret"));
  assert.deepEqual(reads, []);
  assert.deepEqual(errors, []);
}
async function workloadInteractions() {
  await page.evaluate(() => {
    const next = window.gpuiNext;
    let active;
    window.gpuiNext = async (id, paging) => {
      if (id === active) return new Promise(() => {});
      const data = await next(id, paging);
      if (!data || !paging) return data;
      const frame = JSON.parse(data);
      if (frame[1].payload.message === "Watching") {
        active = id;
      }
      return data;
    };
  });
  await click(39, 320);
  for (let i = 0; i < 60 && usageRequests.length === 1; i++) await pause(100);
  await shot("related");
  assert.deepEqual(
    views
      .slice(1)
      .map((r) => r.view.resource)
      .sort(),
    ["Deployment", "Pod", "ReplicaSet"],
  );
  assert(views.slice(1).every((r) => r.view.namespace === "default"));
  assert.deepEqual(
    usageRequests.at(-1),
    views.slice(1).find((r) => r.view.resource === "Pod").view,
  );
  assert(await hasColors(await capture(page), [0x169879, 0x69469b, 0xdf8200]));
  assert(
    await hasColors(
      await capture(page, {
        clip: { x: 1046, y: 49, width: 53, height: 26 },
      }),
      [0x169879],
    ),
    "The primary watch should remain live",
  );
  if (workloadTimers) {
    await pause(16000);
    assert.equal(
      usageRequests.length,
      2,
      "A manual membership snapshot must not be used by ongoing polls",
    );
  }
  assert(
    await hasColors(
      await capture(page, {
        clip: { x: 316, y: 85, width: 330, height: 18 },
      }),
      [0xac400f],
    ),
    "Indicate manual usage even while the Deployment watch is live",
  );
  await page.mouse.move(800, 142);
  await pause(700);
  await shot("related-hover");
  await click(1145, 65);
  await shot("related-denied");
  assert.equal(usageRequests.length, 2);
  assert(!(await hasColors(await capture(page), [0x69469b])));
  assert(
    await hasColors(await capture(page), [0xdef6eb]),
    "Denied ReplicaSets must leave the Deployment list available",
  );
  await page.evaluate(() => {
    window.holdRelated = true;
  });
  await click(1145, 65);
  assert.equal(await page.evaluate(() => window.loadingRelated), 2);
  await page.evaluate(() => {
    window.holdRelated = false;
  });
  await click(39, 155);
  await shot("related-namespace");
  assert.equal(await page.evaluate(() => window.cancelledRelated), 2);
  assert.deepEqual(
    views.slice(-2).map((r) => r.view.resource),
    ["Namespace", "Pod"],
  );
  assert.equal(usageRequests.at(-1).namespace, null);
  assert(await hasColors(await capture(page), [0x169879, 0x69469b, 0xdf8200]));
  assert.deepEqual(errors, []);
}
async function metricInteractions() {
  await click(724, 515);
  await shot("metrics");
  assert.deepEqual(metricsRequests, [
    { type: "podMetrics", object: reads[0].object },
  ]);
  await click(1135, 556);
  await shot("metrics-history");
  assert(
    await hasColors(
      await capture(page, {
        clip: { x: 232, y: 578, width: 956, height: 138 },
      }),
      [0xe05c20, 0x7960d5],
    ),
    "React CPU and memory colors",
  );

  // Both ends of the live time axis should be visible under the CPU plot.
  for (const x of [247, 565]) {
    const time = await capture(page, {
      clip: { x, y: 685, width: 122, height: 17 },
    });
    const blank = await capture(page, {
      clip: { x: 410, y: 685, width: 122, height: 17 },
    });
    assert(!time.equals(blank), "show both timestamps under the plot");
  }
  const caption = () =>
    capture(page, { clip: { x: 374, y: 609, width: 315, height: 14 } });
  const peakCaption = await caption();
  await page.mouse.move(273, 635, { steps: 5 });
  await shot("metrics-hover");
  const earlyCaption = await caption();
  await click(268, 635);
  await page.keyboard.press("Home");
  await shot("metrics-first");
  const homeCaption = await caption();
  await page.keyboard.press("End");
  await shot("metrics-end");
  const endCaption = await caption();
  assert(!earlyCaption.equals(peakCaption));
  assert(homeCaption.equals(earlyCaption));
  assert(!endCaption.equals(homeCaption));
  await page.keyboard.press("ArrowLeft");
  await shot("metrics-arrow");
  assert((await caption()).equals(earlyCaption));
  await page.keyboard.press("Escape");
  await shot("metrics-reset");
  assert((await caption()).equals(peakCaption));
  assert.equal(metricsRequests.length, 2);
  await click(1105, 477);
  await shot("metrics-partial");
  assert.equal(metricsRequests.length, 3);
}
async function cloudInteractions() {
  hosted = true;
  const before = calls.length;
  await page.goto("http://127.0.0.1:4197/assets/gpui.html");
  for (let n = 0; n < 60 && calls.length === before; n++) await pause(200);
  await pause(500);
  await connectGoogle();
  await click(39, 126);
  await shot("info-cloud");
  assert.deepEqual(historyRequests, [
    { type: "clusterHistory", view: nodeRequests.at(-1).view },
  ]);
  const plot = async () => {
    await pause(250);
    return capture(page, {
      clip: { x: 574, y: 273, width: 272, height: 73 },
    });
  };
  const initial = await plot();
  assert(await hasColors(initial, [0xe05c20]));
  await click(690, 296);
  const hover = await plot();
  assert(!initial.equals(hover));
  await page.keyboard.press("Home");
  const first = await plot();
  await shot("info-first");
  assert(!hover.equals(first));
  await page.keyboard.press("End");
  assert(!first.equals(await plot()));
  await click(640, 129);
  assert(
    initial.equals(await plot()),
    "Clicking outside the chart should clear keyboard inspection",
  );
  await click(710, 285);
  await page.keyboard.press("Home");
  await page.keyboard.press("Escape");
  assert(
    initial.equals(await plot()),
    "Escape should restore the peak caption",
  );
  if (process.argv.includes("--cloud-timers")) {
    await pause(63000);
    assert(nodeRequests.length >= 6);
    assert.equal(historyRequests.length, 2);
    await pause(62000);
    assert(nodeRequests.length >= 10);
    assert.equal(
      historyRequests.length,
      2,
      "A denied history read must not retry automatically",
    );
  } else {
    await click(1145, 65);
  }
  await shot("info-fallback");
  assert.equal(historyRequests.length, 2);
  assert(
    await hasColors(
      await capture(page, {
        clip: { x: 565, y: 242, width: 290, height: 18 },
      }),
      [0xe05c20],
    ),
  );
  await page.evaluate(() => {
    window.holdHistory = true;
  });
  await click(1145, 65);
  assert(await page.evaluate(() => window.loadingHistory));
  await click(409, 162);
  await shot("info-local");
  assert(await page.evaluate(() => window.cancelledHistory));
  await page.evaluate(() => {
    window.holdHistory = false;
    window.cancelledHistory = false;
  });
  await click(310, 162);
  assert.equal(historyRequests.length, 3);
  assert(await hasColors(await plot(), [0xe05c20]));
  await page.evaluate(() => {
    window.holdHistory = true;
    window.loadingHistory = false;
  });
  await click(1145, 65);
  assert(await page.evaluate(() => window.loadingHistory));
  await click(39, 236);
  assert(await page.evaluate(() => window.cancelledHistory));
  assert.deepEqual(errors, []);
}
async function infoInteractions() {
  await click(39, 126);
  await shot("info");
  assert.equal(nodeRequests.length, 2);
  assert(
    await hasColors(
      await capture(page),
      [0x169879, 0xe05c20, 0x7960d5, 0xee9b19, 0x9b2039, 0xdf8200, 0x69469b],
    ),
  );
  if (process.argv.includes("--info-timers")) {
    await page.evaluate(() => {
      window.holdNodes = true;
    });
    await page.waitForFunction(() => window.loadingNodes === 2, undefined, {
      timeout: 36000,
    });
    await shot("info-refreshing");
    await click(1145, 65);
    assert.equal(
      await page.evaluate(() => window.loadingNodes),
      2,
      "A pending poll must block manual refresh",
    );
    await click(39, 236);
    assert.equal(await page.evaluate(() => window.cancelledNodes), 2);
    assert.deepEqual(errors, []);
    return;
  }
  await page.mouse.move(380, 710);
  const rows = () =>
    capture(page, { clip: { x: 240, y: 685, width: 180, height: 105 } });
  const first = await rows();
  await page.mouse.wheel(0, 35000);
  await shot("info-scroll");
  assert(!first.equals(await rows()));
  await page.mouse.move(450, 215);
  await page.mouse.wheel(0, -2000);
  await pause(450);
  await page.setViewportSize({ width: 480, height: 775 });
  await shot("info-mobile");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  await click(1145, 65);
  assert.equal(nodeRequests.length, 4);
  assert(nodeRequests[2].view.generation > nodeRequests[0].view.generation);
  // The trend footer wraps when both localized timestamps do not fit.
  const legendOffset = async () =>
    (await hasColors(
      await capture(page, { clip: { x: 245, y: 559, width: 15, height: 14 } }),
      [0xee9b19],
    ))
      ? 0
      : 18;
  await click(305, 517 + (await legendOffset()));
  await shot("info-pending");
  const statuses = () =>
    capture(page, { clip: { x: 515, y: 140, width: 145, height: 130 } });
  assert(await hasColors(await statuses(), [0xfff1ce]));
  assert(!(await hasColors(await statuses(), [0xdef6eb])));
  assert.equal(views.length, 2);
  assert.equal(views.at(-1).view.resource, "Pod");
  assert.equal(views.at(-1).view.namespace, null);
  for (const [x, y] of [
    [1140, 65],
    [39, 236],
  ]) {
    await click(x, y);
    assert(await hasColors(await statuses(), [0xfff1ce]));
    assert(
      !(await hasColors(await statuses(), [0xdef6eb])),
      "refreshing or reselecting Pods must retain the status",
    );
  }
  await click(348, 100);
  await shot("info-clear");
  assert(await hasColors(await statuses(), [0xdef6eb, 0xfff1ce, 0xffebe8]));
  await click(39, 126);
  await pause(300);
  const before = views.length;
  await click(425, 566 + (await legendOffset()));
  await shot("info-deployments");
  assert.deepEqual(
    views
      .slice(before)
      .map((r) => r.view.resource)
      .sort(),
    ["Deployment", "Pod", "ReplicaSet"],
  );
  assert(views.slice(before).every((r) => r.view.namespace === null));
  await page.evaluate(() => {
    window.holdNodes = true;
  });
  await click(39, 126);
  assert.equal(await page.evaluate(() => window.loadingNodes), 2);
  await click(39, 236);
  assert.equal(await page.evaluate(() => window.cancelledNodes), 2);
  assert.deepEqual(errors, []);
}
async function namespaceInteractions() {
  await page.evaluate(() => {
    const next = window.gpuiNext;
    window.nsPages = 0;
    window.gpuiNext = async (...args) => {
      const result = await next(...args);
      const payload = result && args[1] && JSON.parse(result)?.[1]?.payload;
      if (payload?.type === "snapshotPage" && payload.total === 10000)
        window.nsPages++;
      return result;
    };
  });
  await click(387, 63);
  await page.waitForFunction(() => window.nsPages === 40, undefined, {
    timeout: 10000,
  });
  await shot("namespace-large");
  await page.mouse.move(393, 265);
  await page.mouse.wheel(0, 3200);
  await pause(450);
  await shot("namespace-scrolled");
  await click(393, 265);
  assert.match(views.at(-1).namespaces[1], /^team-00[1-9]/);
  await click(393, 265);
  assert.equal(
    views.at(-1).view.namespace,
    "default",
    "unfiltered scope toggles should preserve scroll",
  );
  await page.keyboard.type("team-0999");
  await pause(300);
  await page.keyboard.press("ArrowUp");
  await shot("namespace-end");
  assert.match(
    await page.getByRole("status").textContent(),
    /team-09999, unchecked/,
  );
  await page.keyboard.press("Enter");
  await pause(650);
  assert.deepEqual(views.at(-1).namespaces, ["default", "team-09999"]);
  await page.keyboard.press("Escape");
  await pause(350);
  await click(387, 63);
  await page.keyboard.type("team");
  await shot("namespace-denied");
  await page.keyboard.press("Enter");
  await pause(500);
  assert.deepEqual(views.at(-1).namespaces, ["default", "team-09999", "team"]);
  const key = async (value) => {
    await page.keyboard.press(value);
    await pause(350);
  };
  await key("ArrowUp");
  await key("Space");
  assert.deepEqual(
    views.at(-1).namespaces,
    ["default", "team-09999"],
    "removing a manual namespace restores search focus",
  );
  await key("ArrowDown");
  await key("Space");
  await shot("namespace-all");
  assert.equal(views.at(-1).view.namespace, null);
  assert(!views.at(-1).namespaces?.length);
  const allCount = views.length;
  await key("Space");
  assert.equal(
    views.length,
    allCount,
    "selecting All twice keeps the existing watch",
  );
  await key("Escape");
  await key("ArrowDown");
  await page.waitForFunction(() => window.nsPages === 80);
  await key("ArrowDown");
  await key("ArrowDown");
  const beforeScroll = views.length;
  await page.mouse.move(393, 265);
  await page.mouse.wheel(0, 3200);
  await pause(500);
  await key("Space");
  assert.equal(
    views.length,
    beforeScroll,
    "reveal a hidden checkbox before toggling it",
  );
  await key("Space");
  assert.equal(views.at(-1).view.namespace, "team-00000");
  await key("ArrowDown");
  await key("Space");
  assert.deepEqual(views.at(-1).namespaces, ["team-00000", "team-00001"]);
  await shot("namespace-checked");
  await key("Escape");
  await key("ArrowUp");
  await page.waitForFunction(() => window.nsPages === 120);
  await page.keyboard.type("team-0999");
  await key("Escape");
  await key("ArrowDown");
  await page.waitForFunction(() => window.nsPages === 160);
  await key("Tab");
  await key("Tab");
  await key("Space");
  assert.equal(
    views.at(-1).view.namespace,
    "team-00001",
    "Escape with text closes, and Tab reaches the first unfiltered row",
  );
  await key("Escape");
  await page.evaluate(() => {
    window.holdNamespace = true;
  });
  for (const [index, action] of ["Escape", "toggle", "Shift+Tab"].entries()) {
    if (action === "Shift+Tab") await key("ArrowDown");
    else await click(387, 63);
    assert.equal(await page.evaluate(() => window.loadingNamespace), index + 1);
    if (action === "toggle") await click(387, 63);
    else await page.keyboard.press(action);
    await pause(450);
    assert.equal(
      await page.evaluate(() => window.cancelledNamespace),
      index + 1,
      action + " should cancel discovery",
    );
    assert.equal(
      await page.evaluate(() => window.loadingNamespace),
      index + 1,
      action + " should leave the picker closed",
    );
  }
  assert.deepEqual(errors, []);
  console.log(
    "Namespace discovery, 40 pages, manual selection and cancellation verified",
  );
}
async function catalogInteractions() {
  const sidebar = () =>
    capture(page, { clip: { x: 12, y: 94, width: 192, height: 652 } });
  const top = await sidebar();
  await page.mouse.move(86, 373);
  await page.mouse.wheel(0, 20000);
  await pause(500);
  await shot("nav-scroll");
  assert(!top.equals(await sidebar()), "resource sidebar should scroll");
  await click(66, 63);
  await page.keyboard.press("Enter");
  await pause(250);
  assert.equal(views.at(-1).view.resource, "Pod");
  await page.keyboard.type("addon0999");
  await shot("nav-filter");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await pause(550);
  assert.equal(views.at(-1).view.resource, "Addon09991");
  await shot("nav-picked");
  await click(240, 63);
  await click(83, 63);
  await shot("nav-menu");
  await page.keyboard.type("widget");
  await shot("nav-menu-filter");
  await page.keyboard.press("Enter");
  await pause(600);
  assert.equal(views.at(-1).view.resource, "Widget");
  await shot("nav-final");
  await page.setViewportSize({ width: 740, height: 720 });
  await pause(400);
  await click(21, 62);
  await page.keyboard.press("Escape"); // clear retained sidebar filter
  await page.keyboard.type("addon0999");
  await shot("nav-overlay");
  await page.keyboard.press("Enter");
  await pause(550);
  assert.equal(views.at(-1).view.resource, "Addon09990");
  await click(21, 62);
  await page.keyboard.press("Shift+Tab");
  await pause(450);
  await shot("nav-tab-out");
  const area = await capture(page, {
    clip: { x: 9, y: 145, width: 194, height: 190 },
  });
  assert(
    !(await hasColors(area, [0x29252f])),
    "Tab leaving navigation should close its overlay",
  );

  await click(21, 62);
  await click(21, 62);
  const closed = await capture(page, {
    clip: { x: 9, y: 145, width: 194, height: 190 },
  });
  assert(
    !(await hasColors(closed, [0x29252f])),
    "second toggle click should close sidebar",
  );
  assert.deepEqual(
    panelWrites,
    [{ open: false }],
    "only collapsing the wide sidebar persists",
  );
  assert.deepEqual(errors, []);
}

async function graphInteractions() {
  const key = async (k) => {
    await page.keyboard.press(k);
    await pause(330);
  };
  const refresh = async () => {
    await click(1151, 65);
    await pause(230);
  };
  await click(53, 211);
  await shot("graph-tree");
  await click(1160, 195);
  await shot("graph");
  assert.equal(graphRequests.length, 1);
  const parent = graphRequests[0].object;
  assert.equal(parent.uid, "frontend-uid");
  assert.equal(parent.view.resource, "Kustomization");
  assert.equal(parent.view.namespace, "delivery");
  assert.equal(parent.view.connection, fluxRequests[0].view.connection);
  assert(await hasColors(await capture(page), [0xfff6ee, 0xdef6eb]));
  const cardImage = () =>
    capture(page, { clip: { x: 382, y: 214, width: 316, height: 166 } });
  const before = await cardImage();
  await click(271, 747);
  assert(!(await cardImage()).equals(before), "zoom in");
  await click(303, 747);
  assert((await cardImage()).equals(before), "fit");
  await page.mouse.move(350, 550);
  await page.mouse.down();
  await page.mouse.move(480, 615, { steps: 5 });
  await page.mouse.up();
  await pause(450);
  assert(!(await cardImage()).equals(before), "drag graph");
  await click(303, 747);
  await page.mouse.move(800, 435);
  await page.mouse.wheel(0, 200);
  await pause(400);
  assert(!(await cardImage()).equals(before), "wheel");
  await click(303, 747);
  assert((await cardImage()).equals(before), "restore viewport");
  if (process.argv.includes("--graph-omission")) {
    await click(501, 300);
    assert.equal(reads[0]?.object.uid, "api-uid");
    graphScenario = "omitted";
    await refresh();
    assert.equal(reads.length, 2);
    assert.deepEqual(reads[0].object, reads[1].object);
    await shot("graph-omission");
    await page.evaluate(() => (window.holdDetails = true));
    await refresh();
    assert(await page.evaluate(() => window.pendingDetails));
    await key("Escape");
    assert(await page.evaluate(() => window.cancelledDetails));
    await page.evaluate(() => (window.holdDetails = false));
    graphScenario = "ready";
    await refresh();
    await click(501, 300);
    assert.equal(reads.length, 3);
    graphScenario = "omitted";
    missingGraphNode = true;
    await refresh();
    assert.equal(reads.length, 4);
    await shot("graph-removed");
    missingGraphNode = false;
    await key("Escape");
    assert.equal(
      fluxRequests.length,
      2,
      "Escape leaves graph after confirmed deletion",
    );
    assert.deepEqual(
      errors.filter((e) => !e.includes("404 (Not Found)")),
      [],
    );
    return;
  }
  if (process.argv.includes("--graph-timers")) {
    await click(612, 564);
    assert.equal(graphRequests[1]?.object.uid, "storage-uid");
    await pause(31000);
    assert.deepEqual(
      graphRequests.map((r) => r.object.name),
      ["frontend", "storage", "frontend", "storage"],
    );
    assert.equal(fluxRequests.length, 1, "tree stays paused");
    assert.deepEqual(errors, []);
    return;
  }
  await page.evaluate(() => (window.holdRelated = true));
  await click(612, 564);
  assert.equal(await page.evaluate(() => window.loadingRelated), 1);
  await click(612, 564);
  assert.equal(await page.evaluate(() => window.cancelledRelated), 1);
  await page.evaluate(() => (window.holdRelated = false));
  await click(612, 564);
  await shot("graph-release");
  assert.equal(graphRequests[1]?.object.uid, "storage-uid");
  assert.equal(graphRequests[1]?.object.view.resource, "HelmRelease");
  assert.equal(reads.length, 0);
  await refresh();
  assert.deepEqual(
    graphRequests.map((r) => r.object.name),
    ["frontend", "storage", "frontend", "storage"],
  );
  await click(310, 105);
  await page.keyboard.type("api-02");
  await key("Enter");
  await shot("graph-search");
  await click(700, 452);
  await shot("graph-details");
  assert.equal(reads.at(-1)?.object.uid, "api-02-uid");
  assert.equal(reads.at(-1)?.object.view.resource, "Pod");
  await key("Escape");
  await click(1178, 108);
  await click(1007, 108);
  await shot("graph-filter");
  await key("ArrowDown");
  await key("Enter");
  await key("ArrowRight");
  await key("Enter");
  assert.equal(reads.at(-1)?.object.uid, "api-02-uid");
  await key("Escape");
  graphScenario = "stale";
  await refresh();
  await shot("graph-stale");
  assert(await hasColors(await capture(page), [0xfff7e6]));
  assert.equal(
    graphRequests.length,
    5,
    "mismatched graph does not trigger child refresh",
  );
  graphScenario = "partial";
  await refresh();
  await shot("graph-partial");
  assert.equal(graphRequests.length, 6);
  await click(1179, 155);
  graphScenario = "large";
  await refresh();
  await pause(900);
  await click(301, 744);
  await shot("graph-large");
  await click(312, 108);
  await page.keyboard.type("api-09999");
  await key("Enter");
  await shot("graph-large-last");
  await click(705, 452);
  assert.equal(reads.at(-1)?.object.uid, "api-09999-uid");
  await key("Escape");
  await page.setViewportSize({ width: 540, height: 740 });
  await shot("graph-narrow");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(380);
  await page.evaluate(() => (window.holdRelated = true));
  await refresh();
  await page.evaluate(() => (window.holdRelated = false));
  await click(258, 65);
  assert.equal(await page.evaluate(() => window.cancelledRelated), 2);
  assert.equal(fluxRequests.length, 2);
  await key("ArrowDown");
  await key("g");
  assert.equal(graphRequests.at(-1)?.object.uid, "storage-uid");
  await key("Escape");
  assert.equal(fluxRequests.length, 3);
  assert.deepEqual(errors, []);
}
async function fluxInteractions() {
  await click(53, 211);
  await shot("flux");
  assert.equal(fluxRequests.length, 1);
  assert.equal(fluxRequests[0].parent, null);
  const connection = fluxRequests[0].view.connection;
  const refresh = () => click(1144, 65);
  const key = async (k) => {
    await page.keyboard.press(k);
    await pause(380);
  };
  assert(
    await hasColors(
      await capture(page),
      [0xffebe8, 0xdef6eb, 0xfff1ce, 0xfff7e6],
    ),
  );
  await page.evaluate(() => (window.holdRelated = true));
  await click(266, 196);
  assert.equal(await page.evaluate(() => window.loadingRelated), 1);
  if (process.argv.includes("--flux-stall")) {
    await pause(26000);
    assert.equal(await page.evaluate(() => window.cancelledRelated), 1);
    await page.evaluate(() => (window.holdRelated = false));
    await pause(4800);
    assert.deepEqual(
      fluxRequests.map((r) => r.parent?.uid),
      [undefined, undefined, "frontend-uid"],
    );
    assert.deepEqual(errors, []);
    return;
  }
  await click(266, 196);
  assert.equal(await page.evaluate(() => window.cancelledRelated), 1);
  await page.evaluate(() => (window.holdRelated = false));
  await key("ArrowRight");
  await shot("flux-open");
  assert.deepEqual(fluxRequests[1].parent, {
    name: "frontend",
    uid: "frontend-uid",
    namespace: "delivery",
    view: {
      connection,
      generation: fluxRequests[1].view.generation,
      namespace: "delivery",
      resource: "Kustomization",
    },
  });
  await click(332, 305);
  assert.equal(reads.length, 0, "Secret details stay disabled");
  await key("ArrowDown");
  await key("Enter");
  await shot("flux-details");
  assert.equal(reads[0]?.object.uid, "worker-uid");
  assert.equal(reads[0]?.object.view.resource, "Deployment");
  assert.equal(reads[0]?.object.view.namespace, "delivery");
  await click(288, 246);
  assert.equal(fluxRequests[2]?.parent.uid, "worker-uid");
  await shot("flux-cycle");
  assert.equal(
    fluxRequests.length,
    3,
    "cycle reference cannot fetch recursively",
  );
  if (process.argv.includes("--flux-timers")) {
    await pause(31000);
    assert.deepEqual(
      fluxRequests.slice(3).map((r) => r.parent?.uid),
      [undefined, "frontend-uid", "worker-uid"],
    );
    assert.equal(
      reads.length,
      1,
      "refresh should preserve the scoped inspector",
    );
    assert.deepEqual(errors, []);
    return;
  }
  fluxScenario = "broken";
  await refresh();
  await shot("flux-stale");
  assert.equal(fluxRequests.length, 4, "bad summary never triggers a branch");
  fluxScenario = "ready";
  await refresh();
  assert.deepEqual(
    fluxRequests.slice(4).map((r) => r.parent?.uid),
    [undefined, "frontend-uid", "worker-uid"],
  );
  fluxScenario = "partial";
  await refresh();
  await shot("flux-partial");
  assert.equal(fluxRequests.length, 8);
  assert(await hasColors(await capture(page), [0xfff7e6]));
  fluxScenario = "large";
  await refresh();
  await pause(900);
  await click(318, 156);
  await key("End");
  await key("Enter");
  await shot("flux-end");
  assert.equal(reads.at(-1)?.object.uid, "source-09999-uid");
  await key("Escape");
  await page.setViewportSize({ width: 540, height: 740 });
  await shot("flux-narrow");
  assert(
    await hasColors(
      await capture(page, {
        clip: { x: 250, y: 590, width: 280, height: 150 },
      }),
      [0xffebe8],
    ),
    "keep last row in view after compact resize",
  );
  await key("ArrowUp");
  await key("Enter");
  assert.equal(reads.at(-1)?.object.uid, "source-09998-uid");
  await key("Escape");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(380);
  await page.evaluate(() => (window.holdRelated = true));
  await refresh();
  await page.evaluate(() => (window.holdRelated = false));
  const oldViews = views.length;
  await click(51, 267);
  assert(views.length > oldViews);
  assert.equal(await page.evaluate(() => window.cancelledRelated), 2);
  assert.equal(views.at(-1).view.resource, "Pod");
  assert.deepEqual(errors, []);
}
async function calendarInteractions() {
  await click(53, 266);
  await shot("cron-list");
  assert(views.some((v) => v.view.resource === "CronJob"));
  await click(320, 130);
  await shot("calendar");
  const dates = () =>
    capture(page, { clip: { x: 271, y: 163, width: 162, height: 22 } });
  const grid = () =>
    capture(page, { clip: { x: 285, y: 385, width: 895, height: 385 } });
  const first = await dates();
  assert(await hasColors(await capture(page), [0xfff3dc, 0xffc293]));
  assert(await hasColors(await grid(), [0xffc293, 0xffebdb]));
  await click(450, 175);
  assert(!(await dates()).equals(first));
  await click(248, 175);
  assert((await dates()).equals(first));
  await click(248, 175);
  await click(514, 175);
  assert((await dates()).equals(first));
  await click(335, 460);
  await shot("calendar-detail");
  const panel = () =>
    capture(page, { clip: { x: 930, y: 380, width: 250, height: 330 } });
  assert(
    await hasColors(await panel(), [0xfff3dc]),
    "Incomplete schedule warning follows the selected hour",
  );
  const hour = await panel();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Enter");
  await shot("calendar-key");
  assert(
    !(await panel()).equals(hour),
    "Arrow and Enter inspect a different hour",
  );
  await page.keyboard.press("Escape");
  await pause(500);
  assert(!(await hasColors(await panel(), [0xfff3dc])));
  await click(655, 62);
  await page.keyboard.type("sync");
  await shot("calendar-filter");
  assert(
    !(await hasColors(await capture(page), [0xfff3dc])),
    "Filtering removes unrelated warnings",
  );
  await page.keyboard.press("Meta+a");
  await page.keyboard.press("Backspace");
  manyJobs = true;
  await click(1145, 64);
  await pause(1300);
  await shot("calendar-many");
  assert(
    await hasColors(await grid(), [0xd7f4e9]),
    "Frequent jobs are excluded from the heatmap",
  );
  await click(340, 385);
  await shot("calendar-many-open");
  const jobs = () =>
    capture(page, { clip: { x: 940, y: 499, width: 232, height: 240 } });
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await pause(450);
  const beginning = await jobs();
  await page.keyboard.press("End");
  await shot("calendar-many-last");
  assert(
    !(await jobs()).equals(beginning),
    "End reaches the final frequent jobs",
  );
  await page.keyboard.press("Home");
  await pause(400);
  assert(
    (await jobs()).equals(beginning),
    "Home restores the first frequent jobs",
  );
  await page.keyboard.press("Escape");
  await page.setViewportSize({ width: 416, height: 850 });
  await pause(400);
  for (let i = 0; i < 6; i++) await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Enter");
  await shot("calendar-narrow");
  assert(
    await hasColors(
      await capture(page, { clip: { x: 335, y: 345, width: 74, height: 198 } }),
      [0x29252f],
    ),
    "Sunday scrolls into view with keyboard focus",
  );
  await page.keyboard.press("Escape");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  await click(250, 126);
  await shot("calendar-return");
  assert(
    !(await hasColors(await grid(), [0xd7f4e9])),
    "List restores the resource table",
  );
  assert.equal(reads.length, 0);
  assert.deepEqual(errors, []);
}
// Count actual command submissions, not animation callbacks. The browser
// can schedule callbacks even when no GPUI view is invalidated.
async function idleInteractions() {
  await page.evaluate(() => {
    window.submissions = 0;
    for (const [type, method] of [
      [window.GPUQueue, "submit"],
      [window.WebGL2RenderingContext, "clear"],
    ]) {
      if (!type) continue;
      const draw = type.prototype[method];
      type.prototype[method] = function (...args) {
        window.submissions++;
        return draw.apply(this, args);
      };
    }
  });
  const sample = async () => {
    await pause(750);
    await page.evaluate(() => {
      window.submissions = 0;
    });
    await pause(3200);
    return page.evaluate(() => window.submissions);
  };
  const old = await sample();
  youngPod = true;
  await click(1140, 65);
  const recent = await sample();
  await page.setViewportSize({ width: 540, height: 800 });
  await pause(500);
  const age = page
    .getByRole("table")
    .getByRole("row")
    .nth(1)
    .getByRole("cell")
    .last();
  const firstAge = await age.textContent();
  const clipped = await sample();
  assert.match(firstAge, /^\d+s$/);
  assert.notEqual(
    await age.textContent(),
    firstAge,
    "offscreen Age stays current without GPU redraws",
  );
  await page.mouse.move(312, 280);
  await page.mouse.wheel(1140, 0);
  const revealed = await sample();
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  await click(265, 142);
  await click(1140, 477);
  await shot("idle-expanded");
  assert.equal(reads.length, 1);
  const expanded = await sample();
  console.log("GPU activity over 3.2s", {
    old,
    recent,
    clipped,
    revealed,
    expanded,
  });
  assert(
    recent >= 2,
    "A visible Pod younger than a minute still updates every second",
  );
  assert(
    revealed >= 2,
    "The Age column resumes ticking when scrolled into view",
  );
  assert(
    clipped < revealed,
    "A clipped Age column should not schedule a redraw",
  );
  assert(old < recent, "Unchanged ages should not force redraws");
  assert(
    expanded < recent,
    "Hidden rows should not invalidate the expanded inspector",
  );
  assert.deepEqual(errors, []);
}
async function configurationInteractions() {
  // The Files button adds a tab stop before YAML in a combined build.
  const focusBody = async (count) => {
    for (let i = 0; i < count + Number(withFiles); i++)
      await page.keyboard.press("Tab");
  };
  await click(265, 142);
  await click(1140, 477);
  const body = () =>
    capture(page, { clip: { x: 235, y: 195, width: 930, height: 480 } });
  await click(435, 163);
  await shot("networking");
  const network = await body();
  await click(585, 163);
  await shot("scheduling");
  const placement = await body();
  assert(!placement.equals(network));
  await click(510, 163);
  await shot("storage");
  const storage = await body();
  assert(!storage.equals(network) && !storage.equals(placement));
  assert.equal(reads.length, 1, "All tabs use one Pod snapshot");
  await page.setViewportSize({ width: 540, height: 640 });
  await pause(500);
  await click(290, 181);
  const small = () =>
    capture(page, { clip: { x: 18, y: 233, width: 493, height: 390 } });
  await focusBody(6);
  await pause(500);
  const firstVolume = await small();
  await page.keyboard.press("End");
  await shot("storage-compact-end");
  assert(
    !(await hasColors(await small(), [0xac400f])),
    "Focus stays on the page rather than the first long value",
  );
  assert(
    !(await small()).equals(firstVolume),
    "End scrolls an ordinary Storage page",
  );
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(500);
  manyVolumes = true;
  await click(1105, 125);
  await pause(500);
  assert.equal(reads.length, 2);
  await click(510, 163);
  await focusBody(6);
  await shot("storage-grid");
  const start = await body();
  assert(!start.equals(storage));
  await page.keyboard.press("End");
  await shot("storage-end");
  assert(!(await body()).equals(start), "End reveals the last volumes");
  await page.keyboard.press("Home");
  await pause(500);
  assert((await body()).equals(start), "Home restores the first group");
  await page.mouse.move(469, 408);
  await page.mouse.wheel(0, 2500);
  await pause(500);
  assert(!(await body()).equals(start), "The large grid scrolls");
  await page.setViewportSize({ width: 540, height: 900 });
  await shot("storage-narrow");
  const narrow = () =>
    capture(page, { clip: { x: 20, y: 237, width: 495, height: 600 } });
  const middle = await narrow();
  await page.keyboard.press("Home");
  await shot("storage-top");
  assert(
    !(await narrow()).equals(middle),
    "Resize preserves the current group",
  );
  manyVolumes = false;
  manyBindings = true;
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  await click(1105, 125);
  await pause(500);
  for (const [x, tabs, side, name] of [
    [510, 7, 585, "mounts"],
    [435, 8, 734, "ports"],
  ]) {
    await click(x, 163);
    await focusBody(tabs);
    await shot("many-" + name);
    const group = () =>
      capture(page, { clip: { x: side, y: 335, width: 275, height: 203 } });
    const first = await group();
    await page.keyboard.press("End");
    await shot("last-" + name);
    assert(!(await group()).equals(first), "End reaches the final " + name);
    await page.keyboard.press("Home");
    await pause(500);
    assert((await group()).equals(first), "Home restores the first " + name);
  }
  assert.deepEqual(errors, []);
}
async function eventInteractions() {
  await click(265, 142);
  // Observe only the fixture timestamps actually formatted by visible rows.
  await page.evaluate(
    ({ start, count }) => {
      const format = window.gpuiTimestamp;
      window.eventRows = new Set();
      window.gpuiTimestamp = (ms) => {
        const row = (ms - start) / 1000;
        if (row >= -1 && row < count) window.eventRows.add(row);
        return format(ms);
      };
    },
    { start: eventStart, count: eventCount },
  );
  const seen = () => page.evaluate(() => Array.from(window.eventRows));
  const reset = () => page.evaluate(() => window.eventRows.clear());
  await click(663, 515);
  await shot("events-pod");
  assert.equal(reads.at(-1).type, "events");
  const rows = await seen();
  assert(rows.includes(eventCount - 1), "Pods start with the latest event");
  assert(rows.length < 40, "only format visible events and nearby rows");
  console.log(
    "Initial Pod event rows formatted",
    rows.length,
    "of",
    eventCount,
  );
  await click(394, 644);
  await reset();
  await page.keyboard.press("End");
  await shot("events-end");
  assert((await seen()).includes(0), "End reaches the oldest event");
  assert(
    !(await seen()).includes(-1),
    "exclude earlier objects with the same name",
  );
  await reset();
  await page.keyboard.press("PageUp");
  await shot("events-up");
  const previous = await seen();
  assert(
    previous.some((i) => i > 0) && Math.max(...previous) < 40,
    "Page Up stays near the oldest events after End",
  );
  await reset();
  await page.keyboard.press("PageDown");
  await pause(350);
  assert((await seen()).includes(0), "Page Down returns to the oldest event");
  await reset();
  await page.keyboard.press("Home");
  await shot("events-home");
  assert((await seen()).includes(eventCount - 1));
  await page.setViewportSize({ width: 430, height: 844 });
  await shot("events-narrow");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  assert.equal(reads.length, 2, "scrolling and reflow do not request events");
  // A refresh keeps the old list visible until its replacement arrives.
  // Measure only the settled result by reopening the cached tab.
  const refresh = async (mode, name) => {
    eventMode = mode;
    const before = reads.length;
    await click(1105, 477);
    await click(265, 515);
    await reset();
    await click(663, 515);
    await shot(name);
    assert.equal(reads.length, before + 1);
    assert.equal(reads.at(-1).type, "events");
  };
  await refresh("denied", "events-denied");
  assert(
    (await seen()).includes(eventCount - 1),
    "failed refresh retains the last snapshot",
  );
  await refresh("few", "events-short");
  assert.deepEqual((await seen()).sort(), [0, 1, 2]);
  await refresh("empty", "events-empty");
  assert.deepEqual(await seen(), []);
  eventMode = "many";
  await click(52, 434);
  await click(265, 142);
  assert.match(
    await page.getByRole("status").textContent(),
    /Ready: False, 1 of 1$/,
  );
  await reset();
  await click(401, 515);
  await shot("events-resource");
  assert.equal(reads.at(-1).type, "events");
  assert.equal(reads.at(-1).object.view.resource, "Widget");
  const resources = await seen();
  assert(
    resources.includes(0) && resources.length < 40,
    "other resources retain host order",
  );
  assert.deepEqual(errors, []);
}

async function podPageInteractions() {
  await click(265, 142);
  await click(1140, 477);
  await shot("pod-denied");
  assert(
    (
      await capture(page, { clip: { x: 235, y: 249, width: 410, height: 270 } })
    ).equals(
      await capture(page, {
        clip: { x: 730, y: 249, width: 410, height: 270 },
      }),
    ),
    "A denied read must not render a watch row as the Pod snapshot",
  );
  await click(1105, 125);
  await shot("pod-overview");
  assert(await hasColors(await capture(page), [0xfff5ee, 0xdb6f38]));
  await click(1118, 206);
  await shot("pod-page-events");
  assert.equal(reads.at(-1).type, "events");
  await click(260, 163);
  await click(1118, 252);
  await shot("pod-inspect");
  assert(!(await hasColors(await capture(page), [0xfff5ee])));
  await click(260, 163);
  await page.setViewportSize({ width: 540, height: 900 });
  await shot("pod-overview-narrow");
  await click(476, 229);
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await shot("pod-tab-metrics");
  assert.equal(
    metricsRequests.length,
    1,
    "Focus moves to Events and Tab reaches Metrics",
  );
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await shot("pod-tab-yaml");
  assert(
    await hasColors(
      await capture(page, { clip: { x: 486, y: 148, width: 54, height: 31 } }),
      [0xac400f],
    ),
    "Tab scrolls the focused YAML header into view",
  );
  assert.equal(
    reads.length,
    3,
    "Reuse the overview snapshot and cached events",
  );
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  await click(260, 163);
  longPod = true;
  await click(1105, 125);
  await click(832, 163);
  await click(260, 163);
  for (let i = 0; i < 12; i++) await page.keyboard.press("Tab");
  await shot("pod-message");
  const message = () =>
    capture(page, { clip: { x: 359, y: 399, width: 161, height: 166 } });
  const first = await message();
  await page.keyboard.press("End");
  await shot("pod-message-end");
  assert(!(await message()).equals(first), "End scrolls the focused message");
  await page.keyboard.press("Home");
  await pause(400);
  assert((await message()).equals(first), "Home returns to the first line");
  assert.deepEqual(errors, []);
}
async function metadataInteractions() {
  await click(265, 142);
  await click(1140, 477);
  await page.setViewportSize({ width: 1200, height: 1160 });
  await shot("metadata");
  const labelRows = async () =>
    capture(page, { clip: { x: 235, y: 446, width: 444, height: 275 } });
  const value = async () =>
    capture(page, { clip: { x: 727, y: 494, width: 420, height: 133 } });
  const original = await labelRows();
  const hidden = await value();
  await click(305, 768);
  await page.keyboard.press("Shift+Tab");
  await pause(250);
  const expanded = await labelRows();
  await page.keyboard.press("End");
  await shot("metadata-end");
  assert(!(await labelRows()).equals(expanded), "End navigates the full group");
  await page.keyboard.press("Home");
  await pause(400);
  assert(
    (await labelRows()).equals(expanded),
    "Home restores the first group rows",
  );
  await page.mouse.move(350, 582);
  await page.mouse.wheel(0, 6000);
  await shot("metadata-all");
  assert(
    !(await labelRows()).equals(original),
    "Show more mounts a scrollable label list",
  );
  await click(984, 445);
  await shot("metadata-open");
  const opened = await value();
  assert(!opened.equals(hidden));
  assert(await hasColors(opened, [0xfaf8f7]));
  await page.keyboard.press("Tab");
  await page.keyboard.press("End");
  await pause(450);
  assert(
    !(await value()).equals(opened),
    "End reveals the final annotation rows",
  );
  await page.keyboard.press("Home");
  await pause(400);
  assert((await value()).equals(opened), "Home returns to the first line");
  await page.mouse.move(865, 580);
  await page.mouse.wheel(0, 700);
  await shot("metadata-scroll");
  assert(!(await value()).equals(opened), "Read long annotations by scrolling");
  await click(760, 465);
  await page.mouse.move(250, 220);
  await pause(250);
  assert(
    (await value()).equals(hidden),
    "Hide returns to the original metadata",
  );
  await click(975, 531);
  await shot("metadata-last");
  assert(!(await value()).equals(hidden));
  await click(1105, 125);
  await pause(500);
  assert.equal(reads.length, 2);
  assert(
    (await value()).equals(hidden),
    "Refresh collapses previously revealed configuration",
  );
  assert(
    (await labelRows()).equals(original),
    "Refresh restores the label preview",
  );
  await page.setViewportSize({ width: 540, height: 1160 });
  await shot("metadata-narrow");
  assert.deepEqual(errors, []);
}
async function tableInteractions() {
  const table = page.getByRole("table", { name: "Pods", exact: true });
  assert.equal(await table.count(), 1);
  assert.equal(await table.getAttribute("aria-rowcount"), "514");
  const rows = table.getByRole("row");
  assert((await rows.count()) > 2 && (await rows.count()) < 50);
  assert.equal(await rows.nth(1).getAttribute("aria-rowindex"), "2");
  assert.match(
    await rows.nth(1).getByRole("cell").first().innerText(),
    /checkout-api-.*s7nzh/,
  );
  assert.match(
    await rows.nth(2).getByRole("cell").nth(2).innerText(),
    /bootstrap/,
  );
  const heading = (name) =>
    table.getByRole("columnheader", { name, exact: true });
  assert.equal(await heading("Name").getAttribute("aria-sort"), "ascending");
  await page.mouse.move(258, 169);
  await pause(900);
  const clip = { x: 235, y: 152, width: 440, height: 151 };
  assert(
    !(await hasColors(await capture(page, { clip }), [0x29252f])),
    "Do not mask adjacent rows for names that fit",
  );
  await page.mouse.move(258, 142);
  await pause(450);
  await shot("name-tip");
  const popup = await capture(page, { clip });
  assert(await hasColors(popup, [0x29252f]), "Reveal clipped names");
  await page.setViewportSize({ width: 1200, height: 150 });
  await pause(350);
  assert.equal(await rows.count(), 2, "one visible resource and the header");
  await page.setViewportSize({ width: 650, height: 800 });
  await pause(450);
  await click(42, 115);
  await page.mouse.move(642, 69);
  const header = async () => {
    await pause(280);
    return capture(page, { clip: { x: 0, y: 104, width: 650, height: 24 } });
  };
  for (let i = 0; i < 9; i++) await page.keyboard.press("Tab");
  await shot("heading-age");
  assert.equal(
    await page.getByRole("status").textContent(),
    "Age, sort button",
  );
  assert(await hasColors(await header(), [0xffebdb]), "Tab should reveal Age");
  await page.keyboard.press("Enter");
  await pause(250);
  assert(
    await hasColors(
      await capture(page, { clip: { x: 534, y: 104, width: 116, height: 24 } }),
      [0xac400f],
    ),
    "Activate Age sort with Enter",
  );
  assert.equal(await heading("Age").getAttribute("aria-sort"), "ascending");
  assert.equal(await heading("Name").getAttribute("aria-sort"), "none");
  assert.equal(
    await page.getByRole("status").textContent(),
    "Age, ascending, sort button",
  );
  for (let i = 0; i < 9; i++) await page.keyboard.press("Shift+Tab");
  await shot("heading-name");
  assert(
    await hasColors(
      await capture(page, { clip: { x: 0, y: 104, width: 95, height: 24 } }),
      [0xffebdb],
    ),
    "Shift+Tab should reveal Name",
  );
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(500);
  await holdPrimaryChanges();
  await click(53, 434);
  assert.equal(views.at(-1).view.resource, "Widget");
  await click(710, 99);
  await page.keyboard.press("Tab");
  await pause(220);
  await releasePrimaryChange();
  await page.keyboard.press("Enter");
  await shot("heading-status");
  assert.equal(await table.count(), 0);
  assert.equal(
    await page.getByRole("columnheader", { name: "Status" }).count(),
    1,
  );
  assert(
    await hasColors(
      await capture(page, {
        clip: { x: 1029, y: 104, width: 163, height: 24 },
      }),
      [0xac400f],
    ),
    "Age should retain focus when Status appears",
  );
  assert.equal(reads.length, 0);
  assert.deepEqual(errors, []);
}
async function openContext() {
  await click(430, 298);
  await click(430, 426);
}
async function cancelRevokedConnection() {
  // A revoked binding without a snapshot only offers Reload and Cancel.
  await click(501, 164);
}
// A launch belongs to a fresh tab. Reusing the previous document can
// race its session cleanup and redirect in Firefox.
async function newProfile(token) {
  const viewport = page.viewportSize();
  await page.close();
  await openFixturePage(viewport);
  hosted = !token;
  selection = undefined;
  const suffix = token ? "#" + token.repeat(64) : "";
  const start = calls.length;
  const ready = hosted ? "capabilities" : "localChoices";
  await page.goto("http://127.0.0.1:4197/assets/gpui.html" + suffix);
  for (let n = 0; n < 60 && !calls.includes(ready, start); n++)
    await pause(200);
  assert(calls.includes(ready, start), "Missing profile response");
  await pause(500);
}
async function layoutInteractions() {
  const drag = async (x, y, dx, dy) => {
    const count = panelWrites.length;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + dx, y + dy, { steps: 5 });
    await pause(250);
    assert.equal(panelWrites.length, count, "no requests while dragging");
    await page.mouse.up();
    await pause(450);
  };
  await page.evaluate(() => {
    window.gpuiSavePanel("unknown", 310);
    window.gpuiSavePanel("open", 2);
    window.gpuiSavePanel("sidebar", 521);
    window.gpuiSavePanel("overlay", -1);
    window.gpuiSavePanel("details", 65536);
  });
  assert.deepEqual(
    panelWrites,
    [],
    "loading a profile and invalid values do not save it",
  );
  await click(25, 65);
  assert.deepEqual(panelWrites, [{ open: true }]);
  await drag(297, 260, 32, 0);
  assert.deepEqual(panelWrites.at(-1), { sidebar: 332 });
  // Another tab changed this setting since launch.
  savedPanels.sidebar = 412;
  await click(367, 142);
  await drag(470, 522, 0, -36);
  assert.deepEqual(panelWrites.at(-1), { details: 316 });
  await page.mouse.dblclick(470, 486);
  await pause(450);
  assert.deepEqual(panelWrites.at(-1), { details: null });
  await page.setViewportSize({ width: 740, height: 800 });
  await pause(400);
  await click(25, 65);
  await drag(197, 260, 22, 0);
  assert.deepEqual(panelWrites.at(-1), { overlay: 222 });
  await drag(219, 260, -38, 0);
  assert.deepEqual(panelWrites.at(-1), { overlay: 184 });
  assert.equal(panelWrites.length, 6);
  assert.deepEqual(savedPanels, {
    open: true,
    sidebar: 412,
    overlay: 184,
    details: null,
  });
  // A new launch must use the profile over this origin's earlier 332px width.
  await page.setViewportSize({ width: 1200, height: 800 });
  await newProfile("b");
  await openContext();
  await drag(409, 260, -22, 0);
  assert.deepEqual(panelWrites.slice(6), [{ sidebar: 390 }]);

  // While the mouse is held, cross the breakpoint that swaps the handles.
  const crossBreakpoint = async (x, width) => {
    await page.mouse.move(x, 260);
    await page.mouse.down();
    await page.mouse.move(x + 24, 260);
    await pause(250);
    await page.setViewportSize({ width, height: 800 });
    await pause(400);
    await page.mouse.move(x + 36, 260);
    await page.mouse.up();
    await pause(400);
  };
  await crossBreakpoint(387, 910);
  assert.deepEqual(panelWrites.slice(7), [{ sidebar: 414 }]);
  await click(25, 65);
  await crossBreakpoint(181, 1200);
  assert.deepEqual(panelWrites.slice(8), [{ overlay: 208 }]);
  assert.deepEqual(errors, []);
}

async function volumeInteractions() {
  if (volumeStartup) {
    await page.context().route("**/assets/gpui-pods.js", (route) =>
      route.fulfill({
        contentType: "text/javascript",
        body: 'export default function init(){throw Error("synthetic")}',
      }),
    );
    const opening = page.waitForEvent("popup", { timeout: 8000 });
    const id = await page.evaluate(() => window.gpuiReserveVolume());
    const child = await opening;
    await page.evaluate(
      (id) => window.gpuiDeliverVolume(id, "synthetic-ticket", "{}"),
      id,
    );
    await child
      .getByText("Could not start the resource explorer", { exact: false })
      .waitFor({ timeout: 5000 });
    const cleanup = await page.evaluate(
      (id) =>
        Promise.race([
          window.gpuiVolumeCleanup(id),
          new Promise((resolve) =>
            setTimeout(() => resolve("still active"), 2500),
          ),
        ]),
      id,
    );
    assert.deepEqual(
      await child.evaluate(() => [
        typeof window.gpuiVolumeBootstrap,
        typeof window.gpuiCall,
        typeof window.gpuiSubscribe,
      ]),
      ["undefined", "undefined", "undefined"],
      "a failed module must never expose the ticket or host entry points",
    );
    assert.equal(
      cleanup,
      "null",
      "release a failed volume child without waiting for window close",
    );
    assert.deepEqual(volumeCalls, []);
    assert.deepEqual(errors, []);
    await child.close();
    return;
  }
  const denied = (type) =>
    assert.rejects(
      page.evaluate(
        (type) =>
          window.gpuiCall(
            JSON.stringify({ type, object: { view: { connection: "c" } } }),
            0,
            false,
          ),
        type,
      ),
      /Unavailable/,
    );
  if (volumesDisabled) {
    await click(66, 413);
    assert.equal(
      await page.evaluate(() => typeof window.gpuiReserveVolume),
      "undefined",
    );
    for (const command of [
      "inspectVolume",
      "startVolume",
      "claimVolume",
      "createVolumePriority",
    ])
      await denied(command);
    assert.equal(volumeCalls.length, 0);
    return;
  }
  for (const command of ["claimVolume", "endVolume", "extendVolume"])
    await denied(command);
  await page.evaluate(() => {
    const fetch = window.fetch;
    window.fetch = async (url, init) => {
      const response = await fetch(url, init);
      if (
        url === "/api/v1/subscribe" &&
        JSON.parse(init.body).type === "volumeStatus"
      ) {
        const data = new Uint8Array(await response.arrayBuffer());
        return new Response(
          new ReadableStream({
            start(controller) {
              controller.enqueue(data);
              window.dropVolume = () => controller.close();
            },
          }),
        );
      }
      return response;
    };
  });
  if (!process.argv.includes("--volume-recovery")) {
    await click(66, 413);
    await shot("volume-list");
    await click(241, 143);
    await shot("volume-menu");
    await click(282, 176);
    await shot("volume-confirm");
    assert.equal(volumeCalls[0]?.type, "inspectVolume");
    assert.equal(reads.length, 0);
    await click(802, 626);
    assert.equal(volumeCalls.length, 1);
    await click(359, 555);
    await page.evaluate(() => {
      window.originalOpen = window.open;
      window.open = () => null;
    });
    await click(802, 626);
    await shot("volume-blocked");
    assert.equal(volumeCalls.length, 1, "blocked popup started a helper");
    await page.evaluate(() => {
      window.open = window.originalOpen;
    });
    await page.keyboard.press("Escape");
    await pause(300);
    await click(241, 143);
    await click(282, 176);
    await click(359, 555);
    await shot("volume-trusted");
    const childPromise = page.waitForEvent("popup", { timeout: 8000 });
    await click(802, 626);
    const child = await childPromise;
    child.on("pageerror", (e) => errors.push(e.message));
    await child.setViewportSize({ width: 1050, height: 720 });
    const snap = async (name) => {
      await pause(900);
      await capture(child, {
        path: "../../target/live-volume-" + name + ".png",
      });
    };
    await pause(1800);
    await snap("window");
    const operations = (type) => volumeCalls.filter((c) => c.type === type);
    assert.equal(operations("volumeRead").at(-1)?.path, "/");
    assert.deepEqual(operations("startVolume"), [
      { type: "startVolume", offer: "fixture-offer", trusted: true },
    ]);
    assert.equal(
      await child.evaluate(async () => {
        try {
          await window.gpuiCall('{"type":"sources"}', 0, false);
          return false;
        } catch {
          return true;
        }
      }),
      true,
    );
    const choose = async (x, y) => {
      await child.mouse.click(x, y);
      await pause(450);
    };
    await choose(839, 104);
    await snap("hidden");
    await choose(839, 104);
    await choose(44, 168);
    await snap("expanded");
    await choose(44, 168);
    await choose(337, 205);
    await snap("folder");
    await choose(328, 205);
    await snap("preview");
    await child.evaluate(captureCopy);
    await checkConsoleCorner(child, 290, 224);
    await selectText(child, 336, 238, 382, 238);
    assert.equal(await keyboardCopy(child), "example");
    await child.keyboard.press("ControlOrMeta+a");
    assert.equal(
      await keyboardCopy(child),
      "example volume contents\n".repeat(500),
    );
    await choose(472, 202);
    assert.equal(
      await keyboardCopy(child),
      null,
      "page change clears selection",
    );
    assert.deepEqual(
      operations("volumeRead").map((c) => [c.action, c.path]),
      [
        ["list", "/"],
        ["list", "/etc"],
        ["preview", "/etc/config"],
      ],
    );
    await choose(991, 104);
    assert.deepEqual(
      operations("volumeRead")
        .slice(-2)
        .map((c) => c.path),
      ["/etc", "/etc/config"],
    );
    await child.keyboard.press("PageDown");
    await snap("scrolled");
    await choose(901, 22);
    await snap("extended");
    await page.bringToFront();
    await click(60, 432);
    await click(241, 143);
    await click(282, 176);
    await shot("volume-focused");
    await child.bringToFront();
    await choose(982, 23);
    await snap("ended");
    await child.close();
    await shot("volume-cleanup");
    assert.equal(operations("extendVolume").length, 1);
    assert.equal(operations("endVolume").length, 1);
    assert.equal(
      operations("inspectVolume").length,
      2,
      "PV selection should focus the PVC window",
    );
    assert.equal(operations("claimVolume").length, 1);
    assert.equal(operations("volumeStatus").length, 1);
    assert(
      operations("volumeRead").every((c) => c.handle === "private-handle"),
    );
    await click(1172, 62);
  } else await click(60, 432);
  volumeMode = "priority";
  await click(241, 143);
  await click(282, 176);
  await shot("volume-priority");
  const count = () =>
    volumeCalls.filter((c) => c.type === "createVolumePriority").length;
  await click(778, 544);
  assert.equal(count(), 0);
  await click(359, 491);
  await click(778, 544);
  assert.equal(count(), 1);
  await shot("volume-namespace");
  await click(776, 550);
  await shot("volume-rebind");
  const recovery = volumeCalls.at(-1);
  assert.equal(recovery.type, "inspectReleasedVolume");
  assert.equal(recovery.namespace, "default");
  assert.equal(recovery.object.uid, "id-example-persistentvolume");
  assert.equal(recovery.object.namespace, null);
  const starts = () => volumeCalls.filter((c) => c.type === "startVolume");
  const before = starts().length;
  await click(359, 666);
  await click(796, 738);
  assert.equal(starts().length, before, "Rebinding needs separate consent");
  await click(359, 620);
  const opening = page.waitForEvent("popup", { timeout: 9000 });
  await click(796, 738);
  const retained = await opening;
  retained.on("pageerror", (error) => errors.push(error.message));
  for (let i = 0; i < 60 && volumeCalls.at(-1)?.type !== "volumeRead"; i++)
    await pause(150);
  assert.deepEqual(starts().at(-1), {
    type: "startVolume",
    offer: "fixture-offer",
    trusted: true,
    confirmRebind: true,
  });
  assert.equal(volumeCalls.at(-1)?.type, "volumeRead");
  const ends = () => volumeCalls.filter((c) => c.type === "endVolume").length;
  const previous = ends();
  await page.evaluate(() => window.dropVolume());
  for (let i = 0; i < 50 && ends() === previous; i++) await pause(150);
  assert.equal(ends(), previous + 1, "status loss must end the session");
  await pause(500);
  await retained.close();
  await shot("volume-recovery-cleanup");
  assert(await hasColors(await capture(page), [0xfff1ce]));
  volumeMode = "bound";
  await newProfile();
  await connectGoogle();
  for (const type of ["inspectReleasedVolume", "createVolumePriority"])
    await denied(type);
  await click(65, 412);
  await click(241, 143);
  await click(282, 176);
  await shot("volume-hosted");
  assert.equal(volumeCalls.at(-1)?.type, "inspectVolume");
  assert.deepEqual(
    errors.filter((e) => !e.includes("403 (Forbidden)")),
    [],
  );
  assert.equal(reads.length, 0);
}
async function secretInteractions() {
  await holdPrimaryChanges();
  await click(52, 353);
  const target = views.find((r) => r.view.resource === "Secret");
  assert(target);
  await click(285, 143);
  await shot("secret-masked");
  const area = () =>
    capture(page, { clip: { x: 526, y: 540, width: 145, height: 35 } });
  const masked = await area();
  const assertMasked = async () => {
    await pause(360);
    assert(masked.equals(await area()), "First key must be masked");
  };
  assert.equal(reveals.length, 0);
  assert.equal(reads.length, 0);
  await click(1140, 546);
  await shot("secret-reveal");
  assert.deepEqual(reveals, [
    {
      type: "revealSecret",
      key: "a-" + "x".repeat(200) + "-end",
      resourceVersion: "1",
      object: {
        view: target.view,
        name: "example-secret",
        uid: "id-example-secret",
        namespace: "default",
      },
    },
  ]);
  assert(!masked.equals(await area()));
  await click(1160, 554);
  assert.deepEqual(await page.evaluate(() => window.copied), [
    "synthetic line\nnext line\n",
  ]);
  await click(1105, 554);
  await assertMasked();

  revealMode = "wait";
  await click(1159, 554);
  await shot("secret-pending");
  assert(finishReveal);
  await click(1159, 554);
  finishReveal();
  await assertMasked();
  assert.equal(reveals.length, 2);

  revealMode = "denied";
  await click(1159, 554);
  await shot("secret-denied");
  assert(!masked.equals(await area()));
  revealMode = "text";
  await click(1159, 554);
  assert.equal(reveals.length, 4);
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await assertMasked();

  await click(1159, 554);
  revealMode = "binary";
  await click(1159, 624);
  await assertMasked();
  await shot("secret-binary");
  assert.equal(reveals.at(-1).key, "example-key-1");
  await click(1160, 599);
  assert.deepEqual(await page.evaluate(() => window.copied), [
    "synthetic line\nnext line\n",
    "/w==",
  ]);
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));

  revealMode = "wait";
  finishReveal = undefined;
  await click(1159, 554);
  assert(finishReveal);
  await page.evaluate(() => {
    Object.defineProperty(document, "hidden", {
      configurable: true,
      value: true,
    });
    document.dispatchEvent(new Event("visibilitychange"));
  });
  finishReveal();
  await pause(450);
  await page.evaluate(() => {
    delete document.hidden;
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await assertMasked();

  revealMode = "text";
  await click(1159, 554);
  assert(!masked.equals(await area()));
  await click(1160, 554);
  await releasePrimaryChange();
  await assertMasked();
  const prior = reveals.length;
  await page.keyboard.press("Enter");
  await pause(450);
  await shot("secret-rotation");
  assert.equal(reveals.length, prior);
  // Close had focus at rotation. The next click reopens a masked panel.
  assert(!(await area()).equals(masked));
  await click(285, 143);
  await assertMasked();
  revealMode = "wait";
  finishReveal = undefined;
  await click(1159, 554);
  assert(finishReveal);
  assert.equal(reveals.at(-1).resourceVersion, "2");
  assert.equal(reveals.at(-1).key, "changed-2");
  await click(596, 65);
  await releasePrimaryChange();
  finishReveal();
  await assertMasked();
  await page.keyboard.type("missing");
  await pause(360);
  assert(!(await area()).equals(masked), "rotation left focus in search");
  await page.keyboard.press("Escape");
  await pause(360);
  await click(285, 143);
  revealMode = "text";
  await click(1159, 554);
  assert.equal(reveals.at(-1).resourceVersion, "3");
  await click(1145, 65);
  await assertMasked();
  await click(1159, 554);
  assert(!masked.equals(await area()));
  if (process.argv.includes("--timers")) {
    await pause(30400);
    await assertMasked();
  }
  await page.setViewportSize({ width: 390, height: 844 });
  await shot("secret-narrow");
  await page.keyboard.press("Escape");
  await pause(480);
  await shot("secret-closed");
  assert.equal(reads.length, 0);
  assert.deepEqual(errors, []);
}
async function clusterInteractions() {
  const commands = (type) => clusterCalls.filter((c) => c.type === type);
  const key = async (k) => {
    await page.keyboard.press(k);
    await pause(290);
  };
  const menu = () => click(247, 22);
  const action = async (offset) => {
    await menu();
    await key("End");
    for (let i = 0; i < offset; i++) await key("ArrowUp");
    await key("Enter");
  };
  await click(423, 389);
  await shot("cluster-source");
  await click(440, 515);
  await shot("cluster-list");
  assert.deepEqual(selection, sample);
  await menu();
  await shot("cluster-menu");
  await key("Escape");
  await action(3);
  await shot("cluster-save");
  await page.keyboard.type(" Finance ");
  await key("Enter");
  await shot("cluster-save-error");
  assert.deepEqual(commands("saveConnection"), [
    { type: "saveConnection", selection: sample, label: "Finance" },
  ]);
  await key("Escape");
  await action(3);
  rejectSave = false;
  holdSave = true;
  await click(432, 186);
  assert.equal(commands("saveConnection").length, 2);
  await key("Escape");
  await menu();
  await shot("cluster-saving");
  await click(333, 138);
  assert.equal(commands("connect").length, 1);
  assert.equal(commands("disconnect").length, 0);
  holdSave = false;
  finishSave();
  await pause(450);
  await shot("cluster-saved");
  await click(320, 255);
  await shot("cluster-manager");
  await click(790, 357);
  await shot("cluster-edit");
  assert.deepEqual(commands("saveConnection")[1].label, "Finance");
  assert.equal(commands("disconnect").length, 0);
  await page.keyboard.type("Billing");
  await key("Enter");
  await shot("cluster-renamed");
  assert.deepEqual(commands("editConnection"), [
    { type: "editConnection", selection: sample, label: "Billing" },
  ]);
  await click(821, 363);
  await shot("cluster-remove");
  await key("Escape");
  assert.equal(commands("removeConnection").length, 0);
  await click(821, 363);
  await click(798, 480);
  await shot("cluster-removed");
  assert.deepEqual(commands("removeConnection"), [
    { type: "removeConnection", selection: sample },
  ]);
  assert.equal(commands("disconnect").length, 0);
  assert.equal(views.length, 1);
  await click(791, 496);
  await shot("cluster-add");
  await click(460, 481);
  await shot("cluster-add-source");
  assert.equal(commands("disconnect").length, 0);
  await click(438, 520);
  assert(finishStage, "stage is waiting for its connection");
  await click(27, 22);
  await shot("cluster-pending-about");
  finishStage();
  await pause(900);
  await page.keyboard.type("behind");
  await click(921, 85);
  await shot("cluster-offer");
  assert.deepEqual(selection, stage);
  assert.equal(commands("disconnect").length, 1);
  await page.keyboard.type("Staging");
  await key("Enter");
  await shot("cluster-stage");
  assert.deepEqual(commands("saveConnection").at(-1), {
    type: "saveConnection",
    selection: stage,
    label: "Staging",
  });
  await menu();
  await click(315, 258);
  await click(788, 365);
  await click(535, 464);
  await shot("cluster-contexts");
  await click(432, 477);
  await click(786, 530);
  await shot("cluster-edited");
  assert.deepEqual(commands("editConnection").at(-1), {
    type: "editConnection",
    selection: stage,
    label: "Staging",
    context: "sample",
  });
  assert.deepEqual(selection, stage);
  await key("Escape");
  await menu();
  await shot("cluster-switch");
  monitorCluster = true;
  await key("ArrowDown");
  await key("Enter");
  await shot("cluster-switched");
  assert.deepEqual(selection, alternate);
  assert.equal(commands("disconnect").length, 2);
  assert.equal(views.length, 3);
  await page.evaluate(() => {
    window.open = () => ({
      location: { replace: () => {} },
      closed: false,
      close: () => {},
    });
  });
  rejectChoice = "localChoices";
  await action(1);
  await key("Escape");
  rejectChoice = undefined;
  await menu();
  await shot("cluster-reload-error");
  // With Team still saved, three steps up from Disconnect selects the unsaved stage context.
  // Losing the catalog would instead land on Save current cluster.
  await key("End");
  for (let i = 0; i < 3; i++) await key("ArrowUp");
  await key("Enter");
  assert.deepEqual(selection, stage);
  await action(1);
  await click(423, 390);
  await shot("cluster-google");
  await click(459, 416);
  await shot("cluster-google-signin");
  assert(commands("signInStatus").length);
  invalidIdentity = true;
  for (
    let n = 0;
    n < 40 &&
    (commands("disconnect").length < 4 || !commands("signInCancel").length);
    n++
  )
    await pause(200);
  assert.equal(commands("disconnect").length, 4);
  assert.deepEqual(commands("signInCancel"), [
    { type: "signInCancel", attempt: "issued" },
  ]);
  await pause(550);
  await shot("cluster-invalidated");
  const before = clusterCalls.length;
  await newProfile();
  await connectGoogle();
  for (const type of ["saveConnection", "editConnection", "removeConnection"]) {
    await assert.rejects(
      page.evaluate(
        (type) => window.gpuiCall(JSON.stringify({ type }), 0, false),
        type,
      ),
      /Unavailable/,
    );
  }
  await action(3);
  await page.keyboard.type("In this tab");
  await key("Enter");
  await shot("cluster-hosted-save");
  rejectChoice = "capabilities";
  await action(0);
  await shot("cluster-hosted-failure");
  rejectChoice = undefined;
  await click(395, 138);
  await shot("cluster-hosted-restored");
  await click(431, 192);
  assert.equal(
    clusterCalls.filter((c) => c.type === "connect").at(-1).selection.cluster,
    "fixture-cluster",
  );
  assert.equal(
    clusterCalls.slice(before).filter((c) => c.type === "connect").length,
    2,
  );
  await action(2);
  await shot("cluster-hosted-manager");
  await key("Shift+Tab");
  await key("Tab");
  await click(821, 405);
  await click(798, 478);
  await page.setViewportSize({ width: 390, height: 844 });
  await shot("cluster-narrow-manager");
  await key("Escape");
  await click(99, 22);
  await shot("cluster-narrow-menu");
  await key("End");
  await key("Enter");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(500);
  const chooserStart = clusterCalls.length;
  await click(430, 192);
  // A hosted capabilities poll can complete while the picker opens.
  assert.deepEqual(
    clusterCalls
      .slice(chooserStart)
      .filter((c) => c.type !== "capabilities")
      .map((c) => c.type),
    ["projects"],
  );
  assert.equal(
    clusterCalls.slice(before).filter((c) => c.type === "disconnect").length,
    2,
  );
  assert(
    !clusterCalls
      .slice(before)
      .some((c) =>
        [
          "saveConnection",
          "editConnection",
          "removeConnection",
          "localChoices",
        ].includes(c.type),
      ),
  );
  assert.deepEqual(errors, []);
}
async function recoveryInteractions() {
  const commands = (type) => recoveryCalls.filter((c) => c.type === type);
  const local = { source: "s", context: "sample" };
  const expected = { type: "local", ...local };
  const wait = async (type, n) => {
    for (let i = 0; i < 60 && commands(type).length < n; i++) await pause(100);
    assert.equal(commands(type).length, n, type);
    await pause(450);
  };
  unreadableInfo = 1;
  await openContext();
  await shot("oidc-login");
  assert.equal(commands("oidcInfo").length, 3);
  assert.equal(commands("oidcBegin").length, 0);
  assert.deepEqual(commands("oidcInfo").at(-1), { type: "oidcInfo", ...local });
  holdBegin = true;
  await click(379, 201);
  await shot("oidc-wait");
  assert.deepEqual(commands("oidcBegin"), [
    { type: "oidcBegin", ...local, snapshot: "selected-binding" },
  ]);
  await click(627, 201);
  await shot("oidc-cancel");
  holdBegin = false;
  assert.equal(commands("oidcStatus").length, 0);
  assert.equal(commands("connect").length, 1);
  // A pending login can be stopped after the host issues the attempt.
  oidcState = "none";
  await openContext();
  await click(380, 195);
  await click(650, 195);
  await wait("oidcCancel", 1);
  assert.equal(commands("connect").length, 2);
  const polls = commands("oidcStatus").length;
  assert(polls > 0);
  oidcState = "none";
  failedConnection = "oidcTemporary";
  await openContext();
  await shot("oidc-temporary");
  assert.equal(commands("oidcStatus").length, polls);
  assert.equal(commands("oidcBegin").length, 2);
  failedConnection = "oidcLogin";
  await click(349, 242);
  await wait("connect", 4);
  failedConnection = undefined;
  finishLogin = true;
  await click(382, 195);
  await wait("connect", 5);
  assert.deepEqual(selection, expected);
  assert.equal(commands("oidcBegin").length, 3);
  assert(views.length > 0);
  // Even after another connection opens, cancel the delayed attempt by ID.
  releaseBegin();
  await wait("oidcCancel", 2);
  assert.equal(commands("oidcStatus").length, polls + 1);
  assert.deepEqual(commands("oidcCancel")[1], {
    type: "oidcCancel",
    attempt: "late-login",
  });
  await assert.rejects(
    page.evaluate(() =>
      window.gpuiCall(JSON.stringify({ type: "oidcBegin" }), 0, false),
    ),
    /Unavailable/,
  );
  const observe = async (state) => {
    oidcState = state;
    await wait("oidcInfo", commands("oidcInfo").length + 1);
  };
  await observe("noRefresh");
  await shot("oidc-expiry");
  await observe("unsaved");
  await shot("oidc-advisory");
  assert.equal(commands("disconnect").length, 0);
  await click(93, 61);
  await wait("disconnect", 1);
  await shot("oidc-save");
  failSave = true;
  await click(359, 225);
  await shot("oidc-save-failed");
  assert.equal(commands("oidcRetrySave").length, 1);
  failSave = false;
  await click(359, 272);
  await wait("connect", 6);
  assert.deepEqual(
    commands("oidcRetrySave"),
    Array(2).fill({ type: "oidcRetrySave", ...local }),
  );
  assert.equal(commands("oidcBegin").length, 3);
  oidcState = "reconnect";
  await wait("disconnect", 2);
  await shot("oidc-revoked");
  oidcState = "ready";
  await click(529, 195);
  await wait("connect", 7);
  oidcState = "reconnect";
  await wait("disconnect", 3);
  // Once the binding is ready, an unrelated denial must dismiss the old flow.
  const loads = commands("localChoices").length;
  failedConnection = "denied";
  await click(529, 195);
  await wait("localChoices", loads + 1);
  await shot("oidc-denied");
  oidcState = "none";
  unreadableInfo = 2;
  failedConnection = "oidcLogin";
  await openContext();
  await shot("oidc-storage-error");
  assert.equal(unreadableInfo, 0);
  assert(await hasColors(await capture(page), [0xfff8ed]));
  for (const command of commands("connect"))
    assert.deepEqual(command.selection, expected);
  assert.equal(commands("oidcBegin").length, 3);
  assert.deepEqual(
    errors.filter((e) => !e.includes("409 (Conflict)")),
    [],
  );
}
async function credentialInteractions() {
  const commands = (type) => profileCalls.filter((c) => c.type === type);
  await page.evaluate(() => {
    window.opened = [];
    window.open = () => ({
      location: { replace: (url) => window.opened.push(url) },
      closed: false,
      close: () => (window.loginClosed = true),
    });
  });
  await click(420, 192);
  await shot("credentials-google");
  await click(451, 278);
  await shot("credentials-waiting");
  assert.deepEqual(await page.evaluate(() => window.opened), [
    "https://accounts.google.com/o/oauth2/v2/auth?fixture",
  ]);
  await click(810, 514);
  assert.deepEqual(commands("signInCancel"), [
    { type: "signInCancel", attempt: "issued" },
  ]);
  assert(await page.evaluate(() => window.loginClosed));
  await shot("credentials-cancelled");
  assert(await hasColors(await capture(page), [0xfff8ed]));
  assert.equal(commands("projects").length, 0);
  signedIn = true;
  await click(451, 278);
  await shot("credentials-projects");
  assert.deepEqual(commands("projects").at(-1), {
    type: "projects",
    account: "google-new",
  });
  await click(385, 90);
  await shot("credentials-account");
  await click(855, 192);
  await shot("credentials-remove");
  assert(!calls.includes("forget"));
  await click(359, 283);
  assert(!calls.includes("forget"));
  await click(855, 192);
  await click(455, 283);
  assert.deepEqual(commands("forget"), [
    { type: "forget", account: "google-new" },
  ]);
  await click(430, 246);
  await shot("credentials-adc");
  await click(409, 369);
  assert.deepEqual(commands("activateAdc"), [
    { type: "activateAdc", source: "adc-shown" },
  ]);
  assert.deepEqual(commands("projects").at(-1), {
    type: "projects",
    account: "adc-new",
  });
  accounts = [];
  await newProfile("f");
  await click(430, 298);
  await shot("credentials-storage");
  await click(386, 414);
  assert.deepEqual(commands("oidcSet").at(-1), {
    type: "oidcSet",
    source: "s",
    share: true,
    expected: 11,
  });
  rejectChoice = "connect";
  await click(430, 486);
  assert.deepEqual(calls.slice(-2), ["connect", "oidcInfo"]);
  rejectChoice = undefined;
  denyChange = true;
  await click(386, 414);
  await shot("credentials-conflict");
  assert(share);
  denyChange = false;
  await click(386, 414);
  assert.deepEqual(
    commands("oidcSet").map((c) => c.expected),
    [11, 12, 13],
  );
  assert(!share);
  await newProfile();
  await assert.rejects(
    page.evaluate(() => window.gpuiStartLogin()),
    /Unavailable/,
  );
  for (const type of [
    "signInStatus",
    "signInCancel",
    "activateAdc",
    "forget",
    "oidcSet",
    "oidcBegin",
    "oidcStatus",
    "oidcCancel",
    "oidcRetrySave",
  ]) {
    await assert.rejects(
      page.evaluate(
        (type) => window.gpuiCall(JSON.stringify({ type }), 0, false),
        type,
      ),
      /Unavailable/,
    );
  }
  await click(1154, 22);
  await checkSessionEnded("hosted");
  assert(calls.includes("logout"));
  assert.deepEqual(errors, []);
}
async function aboutInteractions() {
  const panel = () =>
    capture(page, { clip: { x: 260, y: 210, width: 665, height: 480 } });
  const header = () =>
    capture(page, { clip: { x: 245, y: 66, width: 710, height: 86 } });
  const first = await header();
  const baseline = calls.length;
  await click(66, 22);
  await shot("about");
  const heading = await header();
  assert(!heading.equals(first), "open About from Connections");
  const announcement = page.getByRole("status");
  assert.equal(await announcement.count(), 1);
  assert.equal(await announcement.textContent(), "Close, button");
  const terms = await panel();
  await page.keyboard.press("Tab");
  await page.keyboard.press("End");
  await shot("about-notices");
  assert(!terms.equals(await panel()), "reach the third-party notices");
  assert.equal(
    await announcement.textContent(),
    "License and third-party notices",
  );
  await page.keyboard.press("Home");
  await pause(300);
  assert(terms.equals(await panel()), "return to the license");
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Escape");
  await pause(350);
  assert(first.equals(await header()), "restore the chooser");
  assert.equal(await announcement.textContent(), "About kubecmdr, button");
  await page.keyboard.press("Enter");
  await pause(350);
  assert(
    !first.equals(await header()),
    "keyboard focus returns to the About button",
  );
  await page.keyboard.press("Enter");
  await pause(350);
  assert(first.equals(await header()), "activate Close with the keyboard");
  assert.equal(calls.length, baseline, "About does not access the host");
  await openContext();
  await shot("about-connected");
  await click(266, 142);
  await pause(300);
  assert.match(await announcement.textContent(), /^Pod example-pod, default, /);
  assert.equal(
    await page
      .getByRole("table")
      .getByRole("row")
      .nth(1)
      .getAttribute("aria-current"),
    "true",
  );
  const subscriptions = views.length;
  const details = reads.length;
  const inspector = () =>
    capture(page, { clip: { x: 230, y: 462, width: 630, height: 64 } });
  const before = await inspector();
  await click(32, 22);
  await shot("about-inspector");
  assert.equal(await page.getByRole("table").count(), 0);
  assert(!before.equals(await inspector()));
  await click(1151, 64);
  await click(1172, 477);
  await click(922, 86);
  assert(
    before.equals(await inspector()),
    "restore the selected Pod and inspector",
  );
  assert.equal(
    views.length,
    subscriptions,
    "no resubscribe or background refresh",
  );
  assert.equal(reads.length, details, "no additional Pod reads");
  assert.equal(calls.filter((c) => c === "connect").length, 1);
  await click(266, 142);
  await page.keyboard.press("ArrowDown");
  await pause(300);
  assert.match(
    await announcement.textContent(),
    /^Pod zz-extra-0, default, .*2 of 513$/,
  );
  assert.equal(
    await page
      .getByRole("table")
      .getByRole("row")
      .nth(2)
      .getAttribute("aria-current"),
    "true",
  );
  await page.setViewportSize({ width: 390, height: 640 });
  await newProfile();
  const compact = () =>
    capture(page, { clip: { x: 16, y: 70, width: 350, height: 410 } });
  const hosted = await compact();
  await click(23, 16);
  await shot("about-hosted");
  assert(
    !hosted.equals(await compact()),
    "show About on narrow hosted windows",
  );
  await page.keyboard.press("Escape");
  await pause(350);
  assert(hosted.equals(await compact()));
  assert.deepEqual(errors, []);
}
async function chooserInteractions() {
  assert(await hasColors(await capture(page), [0xfaf8f7, 0xffebdb, 0x29252f]));
  await click(430, 298);
  await shot("kubeconfig");
  assert(!calls.includes("connect"));
  await click(430, 298);
  await click(580, 776);
  await page.mouse.wheel(0, 400);
  await shot("license");
  await page.setViewportSize({ width: 390, height: 720 });
  await newProfile("b");
  await shot("connections-small");
  await page.setViewportSize({ width: 1200, height: 800 });
  savedProfile = true;
  await newProfile("c");
  await shot("connections-saved");
  assert(!calls.includes("connect"));
  await click(430, 192);
  assert.deepEqual(selection, {
    type: "local",
    source: "s",
    context: "sample",
  });
  savedProfile = false;
  rejectChoice = "connect";
  await newProfile("d");
  await openContext();
  await shot("connections-failed");
  assert.deepEqual(calls.slice(-2), ["connect", "oidcInfo"]);
  assert(await hasColors(await capture(page), [0xfff8ed]));
  const before = calls.length;
  await click(430, 470);
  assert.deepEqual(calls.slice(before), [
    "sources",
    "capabilities",
    "localChoices",
  ]);
  rejectChoice = "capabilities";
  await newProfile();
  await shot("connections-unavailable");
  assert(await hasColors(await capture(page), [0xfff8ed]));
  rejectChoice = undefined;
  const retry = calls.length;
  await click(395, 138);
  await shot("connections-hosted");
  assert.deepEqual(calls.slice(retry), ["sources", "capabilities"]);
  await click(430, 192);
  assert.equal(calls.at(-1), "projects");
  assert.deepEqual(errors, []);
}
async function checkSessionEnded(mode) {
  await page.waitForURL(
    "http://127.0.0.1:4197/assets/gpui.html?ended=" + mode,
    { timeout: 5000 },
  );
  const main = page.getByRole("main");
  await main.waitFor({ timeout: 5000 });
  assert.equal(await page.locator("canvas").count(), 0);
  assert.equal(await page.getByRole("status").count(), 0);
  assert.equal(await page.evaluate(() => typeof window.gpuiCall), "undefined");
  if (mode === "hosted") {
    assert.equal(
      await main
        .getByRole("link", { name: "Reopen kubecmdr" })
        .getAttribute("href"),
      "/assets/gpui.html",
    );
  } else {
    assert.match(await main.innerText(), /Press Enter in the server terminal/);
    assert.equal(await main.getByRole("link").count(), 0);
  }
}
async function connectGoogle() {
  const captureStep = (name) =>
    process.argv.includes("--gke-picker") ? shot(name) : undefined;
  const start = calls.length;
  await click(430, 192);
  assert(calls.includes("projects", start));
  await captureStep("gke-project");
  await click(756, 214);
  await captureStep("gke-suggestions");
  await click(423, 263);
  await captureStep("gke-chosen");
  await click(824, 214);
  await captureStep("gke-results");
  assert(calls.includes("clusters", start));
  await click(431, 263);
  if (process.argv.includes("--gke-picker")) await page.mouse.move(22, 319);
  await captureStep("gke-details");
  assert(!calls.includes("connect", start));
  await click(739, 438);
  assert(calls.includes("connect", start));
}
async function interactions() {
  if (process.argv.includes("--gke-picker")) {
    await newProfile();
    await connectGoogle();
    assert.deepEqual(selection, {
      type: "google",
      account: "g",
      project: "project-a",
      location: "location-a",
      cluster: "fixture-cluster",
      endpoint: "dns",
    });
    const key = async (value) => {
      await page.keyboard.press(value);
      await pause(180);
    };
    const project = async (name) => {
      await click(420, 215);
      await key("ControlOrMeta+a");
      await page.keyboard.type(name);
      await key("Enter");
      await pause(400);
    };
    await click(247, 22);
    await key("End");
    await key("ArrowUp");
    const focus = () => page.getByRole("status").textContent();
    assert.match(await focus(), /Add cluster/);
    await key("Enter");
    await shot("gke-add");
    await click(430, 425);
    await shot("gke-add-form");
    assert.equal(calls.filter((c) => c === "projects").length, 2);
    assert.equal(calls.filter((c) => c === "connect").length, 1);
    await key("Escape");
    assert(!calls.includes("disconnect"));
    await newProfile();
    await click(430, 192);
    await page.evaluate(() => {
      const original = window.fetch;
      window.fetch = (url, init) => {
        if (
          url === "/api/v1/call" &&
          JSON.parse(init.body).project === "pending"
        ) {
          window.pendingClusters = true;
          return new Promise((_, reject) => {
            init.signal.addEventListener("abort", () => {
              window.cancelledClusters = true;
              reject(new DOMException("cancelled", "AbortError"));
            });
          });
        }
        return original(url, init);
      };
    });
    await project("pending");
    assert(await page.evaluate(() => window.pendingClusters));
    await click(382, 90);
    assert(await page.evaluate(() => window.cancelledClusters));
    await click(430, 192);
    await project("empty");
    await shot("gke-empty");
    await project("partial");
    await shot("gke-partial");
    assert(await hasColors(await capture(page), [0xfff8ed]));
    await click(420, 305);
    await shot("gke-unsupported");
    await click(740, 534);
    assert.equal(selection, undefined);
    await click(420, 357);
    await shot("gke-ip");
    await click(740, 534);
    assert.deepEqual(selection, {
      type: "google",
      account: "g",
      project: "partial",
      location: "east",
      cluster: "demo",
      endpoint: "ip",
    });

    rejectChoice = "projects";
    await newProfile();
    await click(430, 192);
    await shot("gke-project-failure");
    assert(await hasColors(await capture(page), [0xfff8ed]));
    rejectChoice = "clusters";
    await project(" manual-team ");
    await shot("gke-failure");
    assert(await hasColors(await capture(page), [0xfff8ed]));
    await page.setViewportSize({ width: 390, height: 720 });
    await shot("gke-narrow");
    await page.setViewportSize({ width: 1200, height: 800 });
    await pause(350);
    await click(402, 359);
    await page.keyboard.type(" west ");
    await key("Tab");
    await page.keyboard.type(" manual ");
    await shot("gke-manual");
    await click(409, 416);
    await shot("gke-endpoints");
    await click(423, 488);
    await page.evaluate(() => {
      const original = window.fetch;
      window.fetch = (url, init) => {
        if (url !== "/api/v1/call" || JSON.parse(init.body).type !== "connect")
          return original(url, init);
        window.fetch = original;
        return new Promise((resolve) => {
          window.denyConnect = () =>
            resolve(
              Response.json({ type: "error", message: "Fixture denied" }),
            );
        });
      };
    });
    await click(701, 359);
    await key("Enter");
    await page.waitForFunction(() => !!window.denyConnect, null, {
      timeout: 3000,
    });
    await page.keyboard.type("changed");
    await click(402, 359);
    await page.keyboard.type("changed");
    await shot("gke-connecting");
    await page.evaluate(() => window.denyConnect());
    await pause(450);
    await shot("gke-retry");
    await click(736, 417);
    assert.deepEqual(selection, {
      type: "google",
      account: "g",
      project: "manual-team",
      location: "west",
      cluster: "manual",
      endpoint: "ip",
    });
    rejectChoice = undefined;
    await newProfile();
    await click(430, 192);
    await click(422, 214);
    await key("ArrowDown");
    await key("End");
    await shot("gke-last-project");
    assert.match(await focus(), /project-999.*1001 of 1001/);
    await key("Enter");
    await key("Enter");
    await pause(450);
    await shot("gke-many");
    await key("Tab");
    await key("Tab");
    await key("Tab");
    await key("End");
    await key("Enter");
    await key("ArrowUp");
    await shot("gke-selected");
    await page.setViewportSize({ width: 390, height: 720 });
    await shot("gke-long");
    await page.setViewportSize({ width: 1200, height: 800 });
    await pause(400);
    await key("Home");
    await key("Shift+Tab");
    await page.mouse.move(434, 316);
    await page.mouse.wheel(0, 100000);
    await pause(450);
    await page.mouse.move(22, 319);
    await key("Tab");
    await shot("gke-wheel-focus");
    assert.match(await focus(), /cluster-per-team-996.*997 of 1000/);
    await key("Space");
    await shot("gke-wheel-selected");
    assert.equal(selection, undefined);
    await click(740, 603);
    assert.deepEqual(selection, {
      type: "google",
      account: "g",
      project: "project-999",
      location: "europe-central2-a",
      cluster: "long-running-example-cluster-per-team-996",
      endpoint: "dns",
    });
    assert.deepEqual(errors, []);
    return;
  }
  if (process.argv.includes("--hosted-logout")) {
    await newProfile();
    await connectGoogle();
    await shot("hosted-connected");
    assert.equal(
      await page.evaluate(() => window.gpuiPanelLayout()),
      undefined,
    );
    await page.evaluate(() => window.gpuiSavePanel("sidebar", 410));
    assert.equal(views.at(-1).view.resource, "Pod");
    await page.setViewportSize({ width: 390, height: 720 });
    await shot("hosted-connected-narrow");
    await page.setViewportSize({ width: 740, height: 540 });
    await shot("hosted-connected-minimum");
    await page.setViewportSize({ width: 320, height: 640 });
    await shot("hosted-connected-small");
    const start = calls.length;
    // Hosted sessions check capabilities every five seconds until logout.
    const commands = () =>
      calls.slice(start).filter((c) => c !== "capabilities");
    rejectChoice = "logout";
    await click(289, 22);
    await shot("hosted-logout-failure");
    assert.deepEqual(commands(), ["disconnect", "logout"]);
    rejectChoice = undefined;
    await page.setViewportSize({ width: 390, height: 720 });
    await pause(450);
    await click(358, 22);
    await checkSessionEnded("hosted");
    assert.deepEqual(commands(), ["disconnect", "logout", "logout"]);
    assert.deepEqual(errors, []);
    return;
  }
  if (process.argv.includes("--session-ended")) {
    for (const mode of ["localWeb", "hosted"]) {
      await newProfile(mode === "localWeb" ? "a" : undefined);
      expire = true;
      await page.evaluate(() => {
        void window
          .gpuiCall(JSON.stringify({ type: "sources" }), 0, false)
          .catch(() => {});
      });
      await checkSessionEnded(mode);
      expire = false;
      assert.equal(
        await page.evaluate(() =>
          performance
            .getEntriesByType("resource")
            .some(
              (entry) =>
                entry.name.includes("/api/v1/") || entry.name.endsWith(".wasm"),
            ),
        ),
        false,
      );
    }
    assert.deepEqual(errors, []);
    return;
  }
  // Start hosted checks directly. A local page can still be sending its
  // authenticated shutdown request while the next page is navigating.
  if (process.argv.includes("--hosted-login")) {
    hosted = true;
    const attempts = [];
    let redirected = false;
    await page.route("**/api/v1/session", (route) =>
      route.fulfill({ status: 401 }),
    );
    await page.route("**/oauth/start?*", (route) => {
      const req = route.request();
      attempts.push([req.method(), new URL(req.url()).search]);
      return route.fulfill({
        json: {
          url:
            attempts.length === 1
              ? "https://example.invalid/rejected"
              : "https://accounts.google.com/test-only",
        },
      });
    });
    await page.route("https://accounts.google.com/test-only", (route) => {
      redirected = true;
      return route.fulfill({
        contentType: "text/html",
        body: "Synthetic provider",
      });
    });
    await page.goto("http://127.0.0.1:4197/assets/gpui.html");
    await page.locator("canvas").first().waitFor({ timeout: 5000 });
    await shot("hosted-login");
    assert.equal(
      await page.evaluate(async () => {
        for (const type of [
          "localChoices",
          "logout",
          "projects",
          "connect",
          "signInStart",
        ]) {
          try {
            await window.gpuiCall(JSON.stringify({ type }), 0, false);
            return false;
          } catch {
            /* signed-out tab */
          }
        }
        return true;
      }),
      true,
    );
    await click(445, 233);
    await shot("hosted-login-error");
    assert.deepEqual(attempts, [["POST", "?ui=gpui"]]);
    assert(!redirected);
    await click(445, 233);
    await page.getByText("Synthetic provider").waitFor({ timeout: 5000 });
    assert(redirected);
    assert.deepEqual(attempts, [
      ["POST", "?ui=gpui"],
      ["POST", "?ui=gpui"],
    ]);
    assert.deepEqual(calls, []);
    assert.deepEqual(errors, []);
    return;
  }
  if (process.argv.includes("--startup-failure")) {
    hosted = true;
    const releases = [];
    await page.route("**/assets/gpui-pods.js", (route) =>
      route.fulfill({
        contentType: "text/javascript",
        body: 'export default function init(){throw Error("synthetic")}',
      }),
    );
    await page.route("**/api/v1/close", (route) => {
      releases.push(route.request().headers()["x-kubecmdr-tab"] === "webtab");
      return route.fulfill({ status: 204 });
    });
    await page.goto("http://127.0.0.1:4197/assets/gpui.html");
    await page
      .getByText("Could not start the resource explorer", { exact: false })
      .waitFor({ timeout: 5000 });
    await pause(5500);
    assert.deepEqual(releases, [true]);
    assert.deepEqual(calls, []);
    assert.deepEqual(errors, []);
    return;
  }
  if (cloudInfo) {
    largeSnapshot = false;
    return cloudInteractions();
  }
  if (process.argv.includes("--catalog")) {
    for (let i = 0; i < 10000; i++) {
      const name = "Addon" + String(i).padStart(5, "0");
      kinds.push({
        kind: name,
        section: "generic",
        group: "extensions.test",
        namespaced: true,
        id: name,
        plural: name.toLowerCase() + "s",
        version: "v1",
        watchable: true,
      });
    }
  }
  await page.goto("http://127.0.0.1:4197/assets/gpui.html#" + "a".repeat(64));
  for (let n = 0; n < 60 && !calls.includes("localChoices"); n++)
    await pause(200);
  await shot("sources");
  assert(!page.url().includes("#"));
  if (process.argv.includes("--about")) return aboutInteractions();
  if (clusterTest) return clusterInteractions();
  if (recovery) return recoveryInteractions();
  if (credentials) return credentialInteractions();
  if (process.argv.includes("--connections")) return chooserInteractions();
  assert(!calls.includes("connect"));
  await page.evaluate(() => {
    const read = window.gpuiReadPage;
    window.pageSizes = [];
    window.gpuiReadPage = async (id) => {
      if (window.holdPage && window.pageSizes.length === 4) {
        await new Promise((resolve) => {
          window.releasePage = resolve;
        });
        const data = await read(id);
        window.discardedPage = data === undefined;
        return data;
      }
      const data = await read(id);
      window.pageSizes.push(JSON.parse(data).length);
      return data;
    };
  });
  if (anchorTest) await holdPrimaryChanges(true);
  await openContext();
  await shot("list");
  assert.deepEqual(await page.evaluate(() => window.pageSizes), [256, 256, 1]);
  largeSnapshot = false;
  assert(
    views.some(
      (r) => r.view.resource === "Pod" && r.view.namespace === "default",
    ),
  );
  assert.deepEqual(usageRequests, [
    views.find((r) => r.view.resource === "Pod").view,
  ]);
  assert(
    !views.some((v) => v.view.resource === "Namespace"),
    "discovery should wait for the namespace picker",
  );
  if (layoutTest) return layoutInteractions();
  if (volumeTest) return volumeInteractions();
  if (secretTest) return secretInteractions();
  if (anchorTest) {
    await page.mouse.move(370, 527);
    await page.mouse.wheel(0, 2741);
    await page.mouse.move(110, 510);
    await shot("anchor-start");
    const firstRow = await page
      .getByRole("table")
      .getByRole("row")
      .nth(1)
      .elementHandle();
    const firstIndex = Number(await firstRow.getAttribute("aria-rowindex"));
    assert(firstIndex > 2);
    const firstName = await firstRow.evaluate(
      (row) => row.cells[0].textContent,
    );
    const names = () =>
      capture(page, { clip: { x: 226, y: 142, width: 101, height: 321 } });
    const cells = () =>
      capture(page, { clip: { x: 436, y: 142, width: 412, height: 321 } });
    const initial = await names();
    const columns = await cells();
    await releasePrimaryChange();
    await shot("anchor-add");
    assert.equal(
      await firstRow.getAttribute("aria-rowindex"),
      String(firstIndex + 1),
    );
    assert.equal(
      await firstRow.evaluate((row) => row.cells[0].textContent),
      firstName,
    );
    assert(
      (await names()).equals(initial),
      "inserting above visible range must preserve names and fractional offset",
    );
    assert(
      !(await cells()).equals(columns),
      "container column grows to fit watched Pod",
    );
    await releasePrimaryChange();
    assert((await names()).equals(initial), "delete above visible range");
    assert(
      (await cells()).equals(columns),
      "reclaim container column after deletion",
    );
    await releasePrimaryChange();
    assert((await names()).equals(initial), "recycle slot");
    await releasePrimaryChange();
    await shot("anchor-relist");
    assert.equal(
      await firstRow.getAttribute("aria-rowindex"),
      String(firstIndex),
    );
    assert.equal(await firstRow.evaluate((row) => row.isConnected), true);
    assert((await names()).equals(initial), "reordered relist rebinds by UID");
    await page.mouse.move(311, 300);
    await page.mouse.wheel(0, -30000);
    await pause(450);
    const second = await page
      .getByRole("table")
      .getByRole("row")
      .nth(2)
      .elementHandle();
    assert.equal(await second.getAttribute("aria-rowindex"), "3");
    await releasePrimaryChange();
    assert.equal(await second.getAttribute("aria-rowindex"), "4");
    assert.equal(
      await second.evaluate(
        (row) => row.isConnected && row.cells[0].textContent,
      ),
      "zz-extra-0",
    );
    await click(271, 128);
    assert.equal(reads.at(-1)?.object.uid, "id-example-pod");
    assert.deepEqual(errors, []);
    return;
  }
  if (forwardTest || fileTest || accessDisabled) return accessInteractions();
  if (consoleWrap) return consoleInteractions();
  if (shellTest || shellDisabled) return shellInteractions();
  if (yamlCopy) return yamlCopyInteractions();
  if (yamlEdit || yamlDenied) return yamlInteractions();
  if (process.argv.includes("--idle")) return idleInteractions();
  if (graphTest) return graphInteractions();
  if (fluxTest) return fluxInteractions();
  if (calendarTest) return calendarInteractions();
  if (configTest) return configurationInteractions();
  if (process.argv.includes("--trends")) {
    await click(265, 142);
    await metricInteractions();
    await page.setViewportSize({ width: 430, height: 844 });
    await shot("metrics-narrow");
    await click(145, 707);
    await page.keyboard.press("Tab");
    await shot("metrics-memory-focus");
    const lowerPlot = () =>
      capture(page, { clip: { x: 24, y: 712, width: 380, height: 128 } });
    assert(
      await hasColors(await lowerPlot(), [0x7960d5, 0xac400f]),
      "Tab reveals the focused memory graph",
    );
    await page.keyboard.press("Shift+Tab");
    await shot("metrics-cpu-focus");
    assert(
      await hasColors(
        await capture(page, {
          clip: { x: 24, y: 565, width: 380, height: 159 },
        }),
        [0xe05c20, 0xac400f],
      ),
      "Shift+Tab brings CPU back into view",
    );
    assert.deepEqual(errors, []);
    return;
  }
  if (eventTest) return eventInteractions();
  if (podPage) return podPageInteractions();
  if (metadataTest) return metadataInteractions();
  if (tableTest) return tableInteractions();
  if (scalerTest) return scalerInteractions();
  if (routeTableTest) return routeTableInteractions();
  if (parentTest) return parentInteractions();
  if (routingTest) return routingInteractions();
  if (selectorTest) return selectorInteractions();
  if (actionTest || actionsDisabled) return actionInteractions();
  if (workloadTest) return workloadInteractions();
  if (infoTest) return infoInteractions();
  if (namespaceTest) return namespaceInteractions();
  if (process.argv.includes("--catalog")) return catalogInteractions();
  const indicators = async () => {
    await pause(230);
    return capture(page, {
      clip: { x: 330, y: 129, width: 500, height: 138 },
    });
  };
  const tip = [0x29252f];
  const plain = await indicators();
  assert(await hasColors(plain, [0xffedc3, 0xf1eafb, 0xe6ded9]));
  assert(!(await hasColors(plain, tip)));
  await page.mouse.move(447, 142);
  await shot("indicator-hover");
  assert(await hasColors(await indicators(), tip));
  await click(1160, 115); // Age is the last sortable column.
  await page.keyboard.press("Tab");
  const first = await indicators();
  const indicatorName = await page.getByRole("status").textContent();
  assert.match(indicatorName, /\(.+\) · .+, image$/);
  assert(await hasColors(first, tip));
  assert(await page.evaluate(() => document.hasFocus()));
  await page.keyboard.press("Tab");
  const next = await indicators();
  assert.notEqual(await page.getByRole("status").textContent(), indicatorName);
  assert(await hasColors(next, tip));
  assert(!first.equals(next));
  await shot("indicator-keyboard");
  await page.keyboard.press("Shift+Tab");
  assert(first.equals(await indicators()));
  await page.keyboard.press("Escape");
  assert(!(await hasColors(await indicators(), tip)));
  assert.equal(reads.length, 0);
  await click(253, 115);
  // Put the Containers column outside the viewport. Tab from Age must
  // reveal it without waiting for the next one-second usage tick.
  await page.setViewportSize({ width: 650, height: 800 });
  await pause(450);
  await page.mouse.move(507, 207);
  await page.mouse.wheel(1100, 0);
  await pause(290);
  await click(609, 115);
  await page.keyboard.press("Tab");
  await pause(230);
  const focusedIcon = await capture(page, {
    clip: { x: 0, y: 132, width: 650, height: 21 },
  });
  assert(
    await hasColors(focusedIcon, [0xd3f4e3, 0xac400f]),
    "Tab should reveal focused container",
  );
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  // Unmount the focused row and check the explorer can still handle keys.
  await page.mouse.move(825, 213);
  await page.mouse.wheel(0, 1250);
  await pause(430);
  assert(!(await hasColors(await indicators(), tip)));
  await page.keyboard.press("ArrowDown");
  await pause(400);
  await shot("details");
  assert.equal(reads.length, 1);
  assert.deepEqual(reads[0].object, {
    view: views.find((r) => r.view.resource === "Pod").view,
    name: "example-pod",
    namespace: "default",
    uid: "id-example-pod",
  });
  await click(355, 515);
  await shot("containers");
  await click(663, 515);
  await shot("events");
  assert.equal(reads.at(-1).type, "events");
  assert.equal(metricsRequests.length, 0);
  await metricInteractions();
  await page.evaluate(() => {
    window.holdMetrics = true;
  });
  await click(1105, 477);
  assert(await page.evaluate(() => window.loadingMetrics));
  await click(780, 515);
  assert(await page.evaluate(() => window.cancelledMetrics));
  await page.evaluate(() => {
    window.holdMetrics = false;
  });
  await shot("logs");
  assert.deepEqual(logRequests, [
    {
      type: "podLogs",
      object: reads[0].object,
      container: "app",
      previous: false,
      follow: false,
    },
  ]);
  const logText = async () => {
    await pause(220);
    return capture(page, {
      clip: { x: 230, y: 602, width: 350, height: 116 },
    });
  };
  const cleanLogs = await logText();
  assert(
    await hasColors(cleanLogs, [0x211e27]),
    "Logs use the React console background",
  );
  await page.keyboard.press("Control+f");
  await page.keyboard.type("a");
  const firstHit = await logText();
  assert(!firstHit.equals(cleanLogs));
  assert(
    await hasColors(firstHit, [0x211e27, 0xff953c]),
    "Selected search hit is visible on the console",
  );
  await page.keyboard.press("Enter");
  const secondHit = await logText();
  assert(!secondHit.equals(firstHit));
  await page.keyboard.press("Shift+Enter");
  assert(firstHit.equals(await logText()));
  await click(823, 585);
  assert(secondHit.equals(await logText()));
  await click(788, 585);
  assert(firstHit.equals(await logText()));
  await shot("log-find");
  await page.keyboard.press("Control+f");
  await page.keyboard.press("Escape");
  assert(cleanLogs.equals(await logText()));
  await page.keyboard.type("PART");
  await click(920, 585);
  assert.deepEqual(await page.evaluate(() => window.copied), [
    "one🌱\npartial\nlast\n",
  ]);
  await page.evaluate(() => {
    window.copied = [];
  });
  await click(667, 585);
  const filteredLogs = await logText();
  assert(!filteredLogs.equals(cleanLogs));
  await shot("log-search");
  await click(714, 585);
  const noMatches = await logText();
  assert(!filteredLogs.equals(noMatches));
  assert(
    await hasColors(noMatches, [0x211e27]),
    "Empty log results keep the console",
  );
  await click(904, 585);
  assert.deepEqual(await page.evaluate(() => window.copied), []);
  await click(714, 585);
  assert(filteredLogs.equals(await logText()));
  await click(910, 585);
  assert.deepEqual(await page.evaluate(() => window.copied), ["partial\n"]);
  await page.evaluate(() => {
    window.copied = [];
  });
  await page.setViewportSize({ width: 400, height: 800 });
  await shot("log-narrow");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(400);
  await click(610, 550);
  assert.equal(
    await page.evaluate(
      () => localStorage.getItem("kubecmdr-gpui-layout")?.split(",")[4],
    ),
    "1",
  );
  await click(420, 550);
  assert.equal(logRequests.at(-1).previous, true);
  await click(532, 550);
  assert.equal(await page.evaluate(() => window.following), 0);
  await click(257, 550);
  await shot("log-containers");
  await click(267, 615);
  assert.equal(logRequests.at(-1).container, "setup");
  assert.equal(logRequests.at(-1).previous, true);
  await click(344, 550);
  assert.equal(logRequests.at(-1).previous, false);
  await click(877, 585);
  assert.deepEqual(await page.evaluate(() => window.copied), [
    "one🌱\npartial\nlast\n",
  ]);
  await page.evaluate(() => {
    window.copied = [];
  });
  await click(545, 550);
  assert.equal(await page.evaluate(() => window.following), 1);
  await click(545, 550);
  assert.equal(await page.evaluate(() => window.stopped), 1);
  await click(545, 550);
  assert.equal(await page.evaluate(() => window.following), 2);
  await click(350, 515);
  assert.equal(await page.evaluate(() => window.stopped), 2);
  const oldLogCount = logRequests.length;
  await click(405, 647);
  assert.equal(logRequests.length, oldLogCount + 1);
  assert.equal(logRequests.at(-1).container, "setup");
  assert.equal(logRequests.at(-1).previous, true);
  await click(350, 515);
  await click(278, 647);
  assert.equal(logRequests.length, oldLogCount + 2);
  assert.equal(logRequests.at(-1).container, "setup");
  assert.equal(logRequests.at(-1).previous, false);
  await click(350, 515);
  await click(490, 647);
  await shot("container-metrics");
  assert.equal(metricsRequests.length, 4);
  await click(350, 515);
  await click(260, 565);
  await shot("container-open");
  const envRow = () =>
    capture(page, { clip: { x: 881, y: 682, width: 290, height: 30 } });
  const hidden = await envRow();
  await click(955, 697);
  await page.mouse.move(1105, 477);
  await shot("variable");
  assert(!(await envRow()).equals(hidden));
  await click(1105, 477);
  assert((await envRow()).equals(hidden));
  await click(955, 697);
  await click(1145, 65);
  assert((await envRow()).equals(hidden));
  await page.setViewportSize({ width: 590, height: 800 });
  await shot("narrow-containers");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  await selectPodYaml();
  await shot("yaml");
  const yamlText = async () => {
    await pause(250);
    return capture(page, {
      clip: { x: 229, y: 631, width: 515, height: 169 },
    });
  };
  const doc = await yamlText();
  assert(
    await hasYamlPalette(doc),
    "YAML keys and string values should use the console palette",
  );
  await page.keyboard.press("Control+f");
  await page.keyboard.type("NAME");
  const firstName = await yamlText();
  assert(!firstName.equals(doc));
  await page.keyboard.press("Enter");
  const secondName = await yamlText();
  assert(!firstName.equals(secondName));
  await page.keyboard.press("Shift+Enter");
  assert(firstName.equals(await yamlText()));
  await shot("yaml-find");
  await click(714, 610);
  assert(doc.equals(await yamlText()));
  await click(714, 610);
  assert(firstName.equals(await yamlText()));
  await page.keyboard.press("Control+f");
  await page.keyboard.press("Escape");
  assert(doc.equals(await yamlText()));
  // Wide glyphs used to exhaust horizontal scrolling before reaching the hit.
  await page.keyboard.type("needle");
  await shot("yaml-wide");
  const area = await capture(page, {
    clip: { x: 229, y: 631, width: 971, height: 169 },
  });
  assert(
    await hasColors(area, [0xff953c]),
    "Find should bring the active highlight into view",
  );
  await page.keyboard.press("Escape");
  assert(doc.equals(await yamlText()));
  await page.keyboard.type("IMAGE");
  await click(667, 610);
  await shot("yaml-search");
  assert(!doc.equals(await yamlText()));
  await click(280, 552);
  assert.deepEqual(await page.evaluate(() => window.copied), [yaml]);
  const previous = reads.length;
  await click(1105, 477);
  assert.equal(reads.length, previous + 1);
  assert.equal(reads.at(-1).type, "details");
  await click(1145, 65);
  await click(280, 552);
  assert.deepEqual(await page.evaluate(() => window.copied), [yaml, yaml]);
  await page.setViewportSize({ width: 700, height: 800 });
  await shot("narrow-details");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  await page.evaluate(() => {
    window.holdDetails = true;
  });
  await click(1105, 477);
  assert(await page.evaluate(() => window.pendingDetails));
  await page.evaluate(() => {
    window.holdDetails = false;
  });
  const pendingCount = reads.length;
  await click(1145, 65);
  assert(await page.evaluate(() => window.cancelledDetails));
  assert.equal(reads.length, pendingCount + 1);
  assert.equal(
    reads.at(-1).object.view.generation,
    views.at(-1).view.generation,
  );
  await page.evaluate(() => {
    window.holdDetails = true;
    window.pendingDetails = false;
    window.cancelledDetails = false;
  });
  await click(1105, 477);
  assert(await page.evaluate(() => window.pendingDetails));
  await click(1172, 477);
  assert(await page.evaluate(() => window.cancelledDetails));
  await page.evaluate(() => {
    window.holdDetails = false;
  });
  const closed = reads.length;
  largeSnapshot = true;
  const beforePaging = usageRequests.length;
  await page.evaluate(() => {
    window.holdPage = true;
  });
  await click(1145, 65);
  await page.waitForFunction(() => !!window.releasePage, undefined, {
    timeout: 5000,
  });
  assert.equal(usageRequests.length, beforePaging);
  largeSnapshot = false;
  await page.evaluate(() => {
    window.holdUsage = true;
  });

  await click(1145, 65);
  assert.equal(reads.length, closed);
  await page.evaluate(() => window.releasePage());
  await page.waitForFunction(() => window.discardedPage, undefined, {
    timeout: 5000,
  });
  assert(await page.evaluate(() => window.loadingUsage));
  assert(views.at(-1).view.generation > views.at(-2).view.generation);
  for (const [y, kind] of [
    [183, "Node"],
    [353, "Secret"],
    [434, "Widget"],
    [296, "Service"],
  ]) {
    const start = views.length;
    await click(52, y);
    const view = views[start].view;
    assert.equal(view.resource, kind);
    if (kind === "Service" || kind === "Secret") {
      assert.deepEqual(
        views.slice(start + 1).map((r) => r.view.resource),
        ["Pod"],
      );
      assert.equal(views.at(-1).view.namespace, view.namespace);
    }
    assert.equal(view.namespace, kind === "Node" ? null : "default");
    if (kind === "Node") {
      assert.deepEqual(nodeRequests.map((r) => r.type).sort(), [
        "clusterInfo",
        "workloads",
      ]);
      for (const request of nodeRequests)
        assert.deepEqual(request.view, {
          connection: "c",
          generation: view.generation,
        });
      await page.setViewportSize({ width: 1640, height: 800 });
      await shot("nodes");
      const row = await capture(page, {
        clip: { x: 240, y: 132, width: 1380, height: 23 },
      });
      assert(
        await hasColors(
          row,
          [0xdef6eb, 0xfff1ce, 0x169879, 0x69469b, 0xdf8200],
        ),
        "node status, usage and allocation markers",
      );
      await page.mouse.move(1195, 142);
      await pause(700);
      await shot("node-usage");
      const popup = await capture(page, {
        clip: { x: 780, y: 156, width: 820, height: 120 },
      });
      assert(await hasColors(popup, tip), "allocation tooltip");
      await page.setViewportSize({ width: 1200, height: 800 });
      await pause(350);
      if (process.argv.includes("--node-timers")) {
        await page.setViewportSize({ width: 1640, height: 800 });
        await page.evaluate(() => {
          window.stallAllocations = true;
        });
        await page.waitForFunction(() => window.loadingNodes === 1, undefined, {
          timeout: 35000,
        });
        await page.waitForFunction(
          () => window.cancelledNodes === 1 && window.loadingNodes === 2,
          undefined,
          { timeout: 35000 },
        );
        await pause(500);
        const timedOut = await capture(page, {
          clip: { x: 240, y: 132, width: 1380, height: 23 },
        });
        assert(
          await hasColors(timedOut, [0x169879]),
          "fresh usage stays visible",
        );
        assert(
          !(await hasColors(timedOut, [0x69469b])),
          "timed out requests must disappear",
        );
        assert(
          !(await hasColors(timedOut, [0xdf8200])),
          "timed out limits must disappear",
        );
        await page.evaluate(() => {
          window.stallAllocations = false;
        });
        await page.setViewportSize({ width: 1200, height: 800 });
        await pause(400);
        console.log(
          "Node allocation timeout and independent usage polling verified",
        );
      }
      await page.evaluate(() => {
        window.holdNodes = true;
      });
      await click(1145, 65);
      assert.equal(
        await page.evaluate(() => window.loadingNodes),
        process.argv.includes("--node-timers") ? 4 : 2,
      );
    }
    if (kind === "Secret") {
      assert.equal(
        await page.evaluate(() => window.cancelledNodes),
        process.argv.includes("--node-timers") ? 4 : 2,
      );
    }
    if (kind === "Widget") {
      const row = await capture(page, {
        clip: { x: 240, y: 132, width: 950, height: 23 },
      });
      assert(
        await hasColors(row, [0xffebe8]),
        "Ready=False should have a red badge",
      );
      await page.mouse.move(807, 143);
      await shot("condition");
      await pause(250);
      const popup = await capture(page, {
        clip: { x: 760, y: 155, width: 300, height: 110 },
      });
      assert(await hasColors(popup, tip), "condition tooltip should open");
    }
    const count = reads.length;
    await click(285, 143);
    if (kind === "Secret") {
      await page.mouse.move(350, 543);
      await pause(650);
      await shot("secret-keys");
      const keyTip = await capture(page, {
        clip: { x: 330, y: 550, width: 440, height: 185 },
      });
      assert(await hasColors(keyTip, tip), "long key tooltip should open");
      await page.mouse.move(270, 477);
      await pause(450);
      const keyRows = () =>
        capture(page, { clip: { x: 235, y: 550, width: 300, height: 180 } });
      const before = await keyRows();
      await page.mouse.move(350, 610);
      await page.mouse.wheel(0, 840);
      await page.mouse.move(270, 477);
      await pause(500);
      assert(!before.equals(await keyRows()), "Secret key names should scroll");
      assert.equal(reads.length, count);
      assert(!calls.includes("revealSecret"));
    } else {
      assert.equal(reads.length, count + 1);
      assert.equal(reads.at(-1).object.view.resource, kind);
    }
  }
  assert(await page.evaluate(() => window.cancelledUsage));
  await page.evaluate(() => {
    window.holdUsage = false;
  });
  assert(usageRequests.every((v) => v.resource === "Pod"));
  await shot("service");
  await click(394, 64);
  await shot("scope");
  await page.keyboard.type("team");
  await pause(250);
  await page.keyboard.press("Enter");
  await pause(450);
  assert.deepEqual(views.at(-1).namespaces, ["default", "team"]);
  await page.keyboard.press("Escape");
  await click(38, 236);
  assert.deepEqual(
    usageRequests
      .slice(-2)
      .map((v) => v.namespace)
      .sort(),
    ["default", "team"],
  );
  await pause(250);
  await click(247, 22);
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await pause(450);
  assert(calls.includes("disconnect"));
  assert.equal(
    (await page.evaluate(() => document.querySelectorAll("canvas").length)) > 0,
    true,
  );
  assert(calls.includes("oidcInfo"));
  await openContext();
  revoked = true;
  for (
    let n = 0;
    n < 40 && calls.filter((c) => c === "disconnect").length < 2;
    n++
  )
    await pause(150);
  assert.equal(calls.filter((c) => c === "disconnect").length, 2);
  await pause(450);
  assert.deepEqual(errors, []);
  expire = true;
  await cancelRevokedConnection();
  await checkSessionEnded("localWeb");
  assert.equal(await page.locator("canvas").count(), 0);
  assert.equal(historyRequests.length, 0);
  hosted = true;
  expire = false;
  const before = calls.length;
  await page.goto("http://127.0.0.1:4197/assets/gpui.html");
  for (let n = 0; n < 60 && calls.length === before; n++) await pause(200);
  await pause(500);
  await connectGoogle();
  assert.deepEqual(selection, {
    type: "google",
    account: "g",
    project: "project-a",
    location: "location-a",
    cluster: "fixture-cluster",
    endpoint: "dns",
  });
  assert(
    !calls
      .slice(before)
      .some((type) => ["oidcInfo", "localChoices"].includes(type)),
  );
  assert.equal(views.at(-1).view.resource, "Pod");
  const count = reads.length;
  await click(280, 143);
  assert.equal(reads.length, count + 1);
  await click(722, 515);
  await shot("gke");
  assert.deepEqual(historyRequests, [
    { type: "podHistory", object: reads.at(-1).object },
  ]);
  if (process.argv.includes("--timers")) {
    const samples = metricsRequests.length;
    const batches = usageRequests.length;
    await pause(65000);
    assert(metricsRequests.length >= samples + 2);
    assert(usageRequests.length >= batches + 4);
    assert.equal(historyRequests.length, 2);
    console.log("Usage, container and Monitoring polls verified");
    const afterDenial = metricsRequests.length;
    await pause(63000);
    assert(metricsRequests.length >= afterDenial + 2);
    assert.equal(await page.locator("canvas").count(), 1);
    assert.equal(historyRequests.length, 2);
    console.log("Automatic retries stopped after denial");
  } else {
    await click(1105, 477);
  }
  await shot("gke-denied");
  assert.equal(historyRequests.length, 2);
  await page.evaluate(() => {
    window.holdHistory = true;
  });
  await click(1105, 477);
  assert(await page.evaluate(() => window.loadingHistory));
  await click(416, 592);
  await shot("gke-live");
  assert(await page.evaluate(() => window.cancelledHistory));
  await page.evaluate(() => {
    window.holdHistory = false;
  });
  await click(320, 592);
  await shot("gke-restored");
  assert.equal(historyRequests.length, 3);
  const oldReads = reads.length;
  await click(355, 680);
  await page.keyboard.press("Home");
  await pause(250);
  await page.keyboard.press("Escape");
  await shot("metrics-escape");
  const trends = () =>
    capture(page, { clip: { x: 235, y: 630, width: 460, height: 136 } });
  assert(await hasColors(await trends(), [0xe05c20]));
  await page.keyboard.press("Escape");
  await shot("metrics-closed");
  assert(!(await hasColors(await trends(), [0xe05c20])));
  await click(280, 143);
  assert.equal(reads.length, oldReads + 1);
  assert.deepEqual(errors, []);
}
const browser = await launch();
function captureCopy() {
  // Capture the browser's real copy shortcut without touching the OS clipboard.
  window.addEventListener(
    "copy",
    (event) => {
      let value;
      Object.defineProperties(event, {
        clipboardData: {
          value: {
            setData(type, text) {
              if (type === "text/plain") value = text;
            },
          },
        },
        preventDefault: {
          value: () => {
            window.manualCopy = value;
          },
        },
      });
    },
    true,
  );
}
async function keyboardCopy(target, trusted = true) {
  await target.evaluate(() => {
    window.manualCopy = null;
  });
  if (trusted) await target.keyboard.press("ControlOrMeta+c");
  else
    await target.evaluate(() =>
      window.dispatchEvent(new ClipboardEvent("copy")),
    );
  return target.evaluate(() => window.manualCopy);
}

async function checkConsoleCorner(target, x, y) {
  const dark = async (left) =>
    hasColors(
      await capture(target, { clip: { x: left, y, width: 2, height: 2 } }),
      [0x211e27],
    );
  assert(!(await dark(x)), "rounded upper-left corner");
  assert(await dark(x + 10), "dark console beside the corner");
}

async function selectText(target, x, y, endX, endY) {
  await target.mouse.move(x, y);
  await target.mouse.down();
  await target.mouse.move(endX, endY, { steps: 6 });
  await target.mouse.up();
  await target.waitForTimeout(200);
}

async function openFixturePage(viewport) {
  page = await browser.newPage({ viewport });
  await page.addInitScript(installSpies);
  if (yamlCopy || fileTest || consoleWrap)
    await page.addInitScript(captureCopy);
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (process.argv.includes("--hosted-login") && m.text().includes("401"))
      return;
    if (expire && m.text().includes("401 (Unauthorized)")) return;
    if (
      actionTest &&
      actionCalls.at(-1)?.type === "restartStatefulSet" &&
      m.location().url.endsWith("/api/v1/call") &&
      m.text().includes("409 (Conflict)")
    )
      return;
    if (m.text().includes("403 (Forbidden)")) {
      const url = m.location().url;
      if (
        (invalidDraft || (editTime && [2, 3].includes(edits.length))) &&
        url.endsWith("/api/v1/yaml/review")
      )
        return;
      if (
        editTime &&
        edits.length === 5 &&
        edits.at(-1)?.type === "applyYaml" &&
        url.endsWith("/api/v1/call")
      )
        return;
    }
    if (m.type() === "error" || m.text().startsWith("pods:"))
      errors.push(m.text().slice(0, 200));
  });
  if (volumeTest) await page.context().route("**/*", handleRoute);
  else await page.route("**/*", handleRoute);
}
try {
  await openFixturePage({ width: 1200, height: 800 });
  if (benchmark) {
    const { measure } = await import("./paging.mjs");
    await measure(page, () => {
      // Each navigation starts disconnected. An earlier OIDC selection
      // would insert the storage controls above the context row.
      selection = undefined;
    });
    assert.deepEqual(errors, []);
  } else await interactions();
} finally {
  console.log({
    calls,
    views: views.map((v) => v.view.resource),
    errors: errors.slice(0, 5),
  });
  await close(browser);
}

async function draftInteractions() {
  const block = () =>
    capture(page, { clip: { x: 45, y: 198, width: 1100, height: 190 } });
  if (tallDraft) {
    await page.keyboard.press("Control+f");
    await page.keyboard.type("needle");
    await shot("draft-wide");
    assert(
      await hasColors(await block(), [0xff953c]),
      "find the end of a wide line",
    );
    await page.keyboard.press("Control+f");
    await page.keyboard.type("a");
    await pause(450);
    assert(
      await hasColors(await block(), [0xffe486]),
      "spaced matches on a wide line",
    );
    await page.keyboard.press("Control+f");
    await page.keyboard.type("kind");
    await pause(400);
    assert(await hasColors(await block(), [0xff953c]), "found the first line");
    for (let i = 0; i < 6; i++) {
      await page.keyboard.press("Tab");
      await pause(100);
    }
    await shot("draft-return");
    const viewport = await capture(page, {
      clip: { x: 45, y: 200, width: 720, height: 460 },
    });
    assert(
      await hasColors(viewport, [0x2eab76]),
      "returning to the draft reveals the caret",
    );
    await page.keyboard.type(" # tail");
    await click(1090, 697);
    assert.equal(edits.at(-1)?.type, "reviewYaml");
    assert(
      edits.at(-1).yaml === baseline + "  labels: {app: demo} # tail",
      "original caret preserved",
    );
    assert.deepEqual(errors, []);
    return;
  }
  await shot("draft-new");
  assert(
    await hasColors(await block(), [0x183f38, 0x2eab76]),
    "changed line in the gutter",
  );
  await page.keyboard.press("Control+f");
  await page.keyboard.type("pod");
  await shot("draft-find");
  const first = await block();
  assert(
    await hasColors(first, [0xff953c, 0xffe486]),
    "all matches highlighted as you type",
  );
  await page.keyboard.press("Enter");
  await shot("draft-next");
  assert(!first.equals(await block()), "Enter advances the match");
  await page.keyboard.press("Shift+Enter");
  await pause(300);
  assert(first.equals(await block()), "Shift+Enter restores the first match");
  await page.keyboard.press("Escape");
  await pause(300);
  assert(
    !(await hasColors(await block(), [0xff953c])),
    "Escape clears the search",
  );
  await page.keyboard.type("DEMO");
  await shot("draft-unsaved");
  assert(await hasColors(await block(), [0xff953c]), "search unsaved edits");
  await click(902, 171);
  await shot("draft-case");
  assert(
    !(await hasColors(await block(), [0xff953c])),
    "Aa requires matching case",
  );
  await page.keyboard.press("Control+f");
  await page.keyboard.type("demo");
  await pause(300);
  assert(await hasColors(await block(), [0xff953c]), "case-sensitive result");
  await click(1040, 171);
  await pause(200);
  assert(!(await hasColors(await block(), [0xff953c])), "clear search");
  await page.keyboard.type("demo");
  await pause(300);
  assert(
    await hasColors(await block(), [0xff953c]),
    "clear restores input focus",
  );
  // Move through case, previous, next, clear and copy into the editor.
  for (let i = 0; i < 6; i++) {
    await page.keyboard.press("Tab");
    await pause(100);
  }
  await shot("draft-focused");
  await page.keyboard.press("Control+z");
  await page.keyboard.press("Control+z");
  await pause(250);
  assert(
    !(await hasColors(await block(), [0xff953c])),
    "undo updates the active results",
  );
  await page.keyboard.press("Control+Shift+z");
  await page.keyboard.press("Control+Shift+z");
  await pause(250);
  assert(await hasColors(await block(), [0xff953c]), "redo restores the match");
  await page.keyboard.type(" # kept");
  await pause(250);
  assert.equal(edits.length, 1, "search does not send anything to the host");
  await click(1090, 697);
  assert.deepEqual(
    edits.at(-1),
    {
      type: "reviewYaml",
      edit: "edit-1",
      yaml: baseline + "  labels: {app: demo} # kept",
    },
    "typing resumes at the original edit position",
  );
  await click(1010, 697);
  await pause(300);
  assert(
    await hasColors(await block(), [0xff953c]),
    "returning from review preserves search",
  );
  await page.setViewportSize({ width: 390, height: 844 });
  await shot("draft-narrow");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(400);
  await page.keyboard.press("Escape");
  await pause(300);
  await click(682, 439);
  assert.equal(edits.at(-1)?.type, "cancelYaml");
  assert.deepEqual(errors, []);
}

// The last Pod tab follows Logs or the optional Files tab. Try the
// rightmost position first so the test never opens Files by mistake.
async function selectPodYaml() {
  for (const x of withFiles ? [875] : [875, 832]) {
    await page.mouse.click(x, 515);
    await page.mouse.move(1105, 477); // Remove the hover background.
    await pause(420);
    const clip = { x: x - 12, y: 505, width: 24, height: 22 };
    if (await hasColors(await capture(page, { clip }), [0xffebdb])) return;
  }
  assert.fail("YAML tab did not become active");
}

async function yamlCopyInteractions() {
  await click(261, 142);
  await selectPodYaml();
  const originalReads = reads.length;
  const copy = () => click(280, 552);
  const manual = (trusted) => keyboardCopy(page, trusted);
  const bar = () =>
    capture(page, { clip: { x: 364, y: 535, width: 427, height: 33 } });
  const idle = await bar();
  await checkConsoleCorner(page, 232, 640);
  await selectText(page, 400, 672, 264, 654);
  await shot("yaml-range");
  assert.equal(await manual(false), null);
  assert.equal(await manual(), "apiVersion: v1\nkind: Pod");
  await page.keyboard.press("ControlOrMeta+a");
  assert.equal(await manual(), yaml);
  await page.keyboard.press("Escape");
  assert.equal(await manual(), null);
  await copy();
  await shot("yaml-copied");
  assert.deepEqual(await page.evaluate(() => window.copied), [yaml]);
  const copied = await bar();
  assert(!copied.equals(idle), "show confirmation beside Copy YAML");
  assert.equal(await manual(), null);
  await page.evaluate(() => {
    navigator.clipboard.writeText = async () => {
      throw new Error("blocked");
    };
  });
  await copy();
  await shot("yaml-selected");
  assert(
    !(await bar()).equals(copied),
    "explain manual copy when permission is denied",
  );
  assert(
    await hasColors(await capture(page), [0x375983]),
    "highlight selected YAML",
  );
  assert.equal(await manual(false), null);
  assert.equal(
    await manual(),
    yaml,
    "keyboard copy uses the exact host snapshot",
  );
  await page.keyboard.press("Control+f");
  await page.keyboard.type("image");
  await pause(350);
  assert.equal(await manual(), null, "search owns the keyboard");
  await click(667, 616);
  await copy();
  assert.equal(await manual(), yaml, "filtered view still copies all lines");
  await page.keyboard.press("Escape");
  await pause(300);
  assert.equal(await manual(), null);
  assert.equal(reads.length, originalReads);
  await page.evaluate(() => {
    navigator.clipboard.writeText = () =>
      new Promise((_, reject) => {
        window.deny = () => reject(new Error("delayed"));
      });
  });
  await copy();
  await page.evaluate(() => {
    window.firstDeny = window.deny;
  });
  await copy();
  await page.evaluate(() => window.firstDeny());
  await pause(300);
  assert.equal(
    await manual(),
    null,
    "a newer request supersedes a pending one",
  );
  await click(1105, 477);
  await page.evaluate(() => window.deny());
  await pause(300);
  assert.equal(reads.length, originalReads + 1);
  assert.equal(
    await manual(),
    null,
    "ignore old clipboard failures after refresh",
  );
  await page.evaluate(() => {
    navigator.clipboard.writeText = async () => {
      throw new Error("blocked");
    };
  });
  await copy();
  assert.equal(await manual(), yaml);
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await pause(300);
  assert.equal(await manual(), null, "window blur clears the selection");
  await copy();
  assert.equal(await manual(), yaml);
  await click(270, 515);
  assert.equal(await manual(), null, "leaving YAML clears the selection");
  await selectPodYaml();
  assert.equal(await manual(), null);
  await page.setViewportSize({ width: 390, height: 844 });
  await shot("yaml-copy-narrow");
  assert.deepEqual(errors, []);
}

async function discardInteractions() {
  const key = async (value) => {
    await page.keyboard.press(value);
    await pause(240);
  };
  const guarded = () =>
    page.evaluate(
      () =>
        !window.dispatchEvent(new Event("beforeunload", { cancelable: true })),
    );
  const commands = () => edits.map((e) => e.type);
  await key("Escape");
  await shot("editor-discard");
  assert(await guarded());
  // The dialog must intercept clicks on Review and trap focus in both directions.
  await click(1090, 697);
  await key("Tab");
  await key("Tab");
  await key("Enter");
  await page.keyboard.type(" # kept");
  await key("Escape");
  await key("Shift+Tab");
  await key("Escape");
  await page.keyboard.type(" twice");
  assert.deepEqual(commands(), ["beginYaml"]);
  await click(1090, 697);
  assert.equal(edits[1]?.yaml, baseline + "  labels: {app: demo} # kept twice");
  await key("Escape");
  await shot("editor-review-discard");
  await click(1105, 697);
  assert.deepEqual(commands(), ["beginYaml", "reviewYaml"]);
  await page.setViewportSize({ width: 390, height: 844 });
  await shot("editor-narrow-discard");
  await key("Shift+Tab");
  await key("Enter");
  assert.deepEqual(commands(), ["beginYaml", "reviewYaml", "cancelYaml"]);
  assert(!(await guarded()));
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(500);
  // Discard and clean cancellation both return to the Edit YAML trigger.
  await key("Enter");
  assert.equal(edits.at(-1)?.type, "beginYaml");
  await key("Escape");
  assert.equal(edits.at(-1)?.type, "cancelYaml");
  await key("Enter");
  assert.equal(edits.at(-1)?.type, "beginYaml");
  assert.equal(edits.length, 6);

  // The host releases a comment-only edit when review finds no changes.
  // Keep the draft whether the user responds before or after the reply.
  for (const keepFirst of [false, true]) {
    if (keepFirst) await key("Enter");
    await key("Control+End");
    await page.keyboard.type("# note");
    finishNoChange = undefined;
    await click(1090, 697);
    await key("Escape");
    if (keepFirst) await key("Enter");
    finishNoChange();
    await pause(500);
    assert(await guarded());
    if (!keepFirst) await key("Escape");
    assert(await guarded(), "keep the draft available to copy");
    await key("Escape");
    await key("Tab");
    await key("Enter");
    assert(!(await guarded()));
    assert.equal(
      edits.length,
      keepFirst ? 9 : 7,
      "the host has already released this edit",
    );
  }
  assert.deepEqual(errors, []);
}

async function yamlInteractions() {
  await click(261, 142);
  await selectPodYaml();
  await shot("editor-tab");
  if (process.argv.includes("--yaml-edit")) {
    await click(395, 552);
    assert.deepEqual(await page.evaluate(() => window.copied), [yaml]);
  }
  await click(280, 552);
  await shot("editor-draft");
  if (yamlDenied) {
    assert.deepEqual(await page.evaluate(() => window.copied), [yaml]);
    await assert.rejects(
      page.evaluate(
        (object) =>
          window.gpuiCall(
            JSON.stringify({ type: "beginYaml", object }),
            0,
            false,
          ),
        reads[0].object,
      ),
      /Unavailable/,
    );
    assert.deepEqual(edits, []);
    assert.deepEqual(errors, []);
    return;
  }
  assert.equal(edits[0]?.type, "beginYaml");
  assert.deepEqual(edits[0].object, reads[0].object);
  if (invalidDraft) {
    await page.keyboard.press("Control+Home");
    for (let i = 0; i < 4; i++) await page.keyboard.press("ArrowDown");
    await page.keyboard.press("End");
    await page.keyboard.press("Enter");
    await page.keyboard.type("app: demo");
    const draft = baseline.replace("    tier:", "    app: demo\n    tier:");
    await page.keyboard.press("Control+End");
    await click(1090, 697);
    await shot("editor-invalid");
    assert.equal(edits[1]?.yaml, draft);
    const gutter = () =>
      capture(page, { clip: { x: 45, y: 200, width: 60, height: 110 } });
    assert(
      await hasColors(await gutter(), [0xc94855, 0x502e3a]),
      "show the invalid line with context",
    );
    await page.keyboard.press("Control+End");
    await page.keyboard.press("Delete");
    await page.keyboard.press("Control+Home");
    await page.keyboard.press("Backspace");
    await pause(350);
    assert(
      await hasColors(await capture(page), [0xc94855]),
      "keep validation when nothing changed",
    );
    await click(1090, 691);
    assert.equal(edits[2]?.yaml, draft);
    await page.keyboard.type("example-");
    await pause(350);
    const fixed = await gutter();
    assert(
      !(await hasColors(fixed, [0xc94855])),
      "clear validation after editing",
    );
    assert(
      await hasColors(fixed, [0x2eab76]),
      "restore the changed line marker",
    );
    await click(1090, 697);
    assert.deepEqual(
      edits.map((e) => e.type),
      ["beginYaml", "reviewYaml", "reviewYaml", "reviewYaml"],
    );
    assert.equal(
      edits[3].yaml,
      draft.replace("app: demo", "example-app: demo"),
    );
    assert.deepEqual(errors, []);
    return;
  }
  await page.keyboard.press("Control+End");
  await page.keyboard.press("Tab");
  await page.keyboard.type("labels: {app: demo}");
  if (editTime) {
    const draft = baseline + "  labels: {app: demo}";
    const review = async () => {
      await click(1090, 697);
      assert.deepEqual(edits.at(-1), {
        type: "reviewYaml",
        edit: "edit-1",
        yaml: draft,
      });
    };
    const failure = async (name) => {
      await shot("editor-time-" + name);
      assert(
        await hasColors(await capture(page), [0xa72935], 5),
        "show the timestamp failure",
      );
      assert(
        await page.evaluate(
          () =>
            !window.dispatchEvent(
              new Event("beforeunload", { cancelable: true }),
            ),
        ),
      );
    };
    await review();
    await failure("review");
    await review();
    await failure("admission");
    await review();
    await click(1105, 697);
    assert.deepEqual(edits.at(-1), { type: "applyYaml", review: "r-4" });
    await failure("apply");
    await review();
    await click(1105, 697);
    assert.deepEqual(edits.at(-1), { type: "applyYaml", review: "r-6" });
    await shot("editor-time-success");
    await click(395, 552);
    assert(
      (await page.evaluate(() => window.copied.at(-1))).includes(
        timeKey + ': "' + serverTime + '"',
      ),
    );
    assert.equal(edits.length, 7);
    assert.equal(reads.length, 1);
    assert.deepEqual(errors, []);
    return;
  }
  if (discardDraft) return discardInteractions();
  if (draftFind) {
    await draftInteractions();
    return;
  }
  if (!stallApply && (process.env.GPUI_ENGINE || "chromium") === "chromium") {
    await page.keyboard.press("Control+a");
    await page.keyboard.press("ControlOrMeta+c");
    assert.equal(
      await page.evaluate(() => window.copied.at(-1)),
      baseline + "  labels: {app: demo}",
    );
    const paste = async (oversized) =>
      page.evaluate(
        ({ oversized, baseline }) => {
          const data = new DataTransfer();
          data.setData(
            "text/plain",
            oversized
              ? "x".repeat(1024 * 1024 + 1)
              : baseline + "  labels: {app: temporary}",
          );
          return !document.activeElement.dispatchEvent(
            new ClipboardEvent("paste", {
              cancelable: true,
              bubbles: true,
              clipboardData: data,
            }),
          );
        },
        { oversized, baseline },
      );
    assert(await paste(true));
    await pause(280);
    const selection = await capture(page, {
      clip: { x: 86, y: 148, width: 180, height: 96 },
    });
    assert(
      await hasColors(selection, [0x375983]),
      "Oversized paste preserves selection",
    );
    assert(await paste(false));
    await pause(230);
    await page.keyboard.press("Control+z");
    await pause(250);
  }
  await shot("editor-changed");
  // A fast second click at the primary button must not submit the new review.
  await page.mouse.click(1105, 697);
  await pause(160);
  await page.mouse.click(1105, 697);
  await shot("editor-preview");
  // Check for the muted explanatory paragraph beneath the resource scope.
  // The field cards and conflict alerts use different foreground colors.
  const timestampVisible = async () =>
    hasColors(
      await capture(page, { clip: { x: 400, y: 222, width: 280, height: 33 } }),
      [0x6d6060],
      5,
    );
  assert(await timestampVisible(), "server review explains the timestamp");
  assert(
    await hasColors(await capture(page), [0x502e3a, 0x183f38]),
    "before and after colors",
  );
  assert.deepEqual(edits[1], {
    type: "reviewYaml",
    edit: "edit-1",
    yaml: baseline + "  labels: {app: demo}",
  });
  const guarded = () =>
    page.evaluate(
      () =>
        !window.dispatchEvent(new Event("beforeunload", { cancelable: true })),
    );
  assert(await guarded());
  assert.equal(edits.length, 2);
  if (localReview) {
    const warning = async () => hasColors(await capture(page), [0xfff8ed]);
    assert(!(await warning()), "ordinary reviews use the server preview");
    for (const [review, local, nextLocal] of [
      ["r-2", false, true],
      ["r-3", true, true],
      ["r-4", true, false],
    ]) {
      const count = edits.length;
      if (review === "r-3") {
        await page.mouse.move(1105, 697);
        await page.mouse.down();
        await pause(160);
        await page.keyboard.press("Enter");
        await pause(500);
        assert.equal(
          edits.length,
          count + 1,
          "Enter confirms the focused local review",
        );
        await page.mouse.up();
      } else {
        await page.mouse.click(1105, 697);
        await pause(160);
        await page.mouse.click(1105, 697);
      }
      await shot("editor-mode-" + review);
      assert(
        await timestampVisible(),
        "timestamp survives a review mode change",
      );
      assert.equal(
        edits.length,
        count + 1,
        "each new review requires a fresh click",
      );
      assert.deepEqual(edits.at(-1), {
        type: "applyYaml",
        review,
        ...(local ? { confirmLocal: true } : {}),
      });
      assert.equal(
        await warning(),
        nextLocal,
        "warning follows the issued review mode",
      );
      assert(await guarded());
      if (review === "r-2") {
        await page.setViewportSize({ width: 390, height: 844 });
        await shot("editor-local-narrow");
        assert(await warning(), "narrow views retain local review warning");
        await page.setViewportSize({ width: 1200, height: 800 });
        await pause(550);
      }
    }
    await click(1105, 697);
    assert.deepEqual(edits.at(-1), { type: "applyYaml", review: "r-5" });
    assert(!(await guarded()));
    assert.deepEqual(errors, []);
    return;
  }
  if (stallApply) {
    await click(1105, 697);
    await page.keyboard.press("Escape");
    await pause(31000);
    await shot("editor-unknown");
    assert(await guarded());
    await page.keyboard.press("Escape");
    await pause(300);
    await click(682, 439);
    assert.deepEqual(edits.slice(2), [
      { type: "applyYaml", review: "r-2" },
      { type: "cancelYaml", edit: "edit-1" },
    ]);
    assert(!(await guarded()));
    assert.deepEqual(errors, []);
    return;
  }
  await click(1010, 697);
  assert.equal(edits.at(-1)?.type, "backToYaml");
  decision = "conflict";
  await click(1090, 697);
  await shot("editor-conflict");
  assert(!(await timestampVisible()), "no Apply notice for a conflict");
  const review = () =>
    capture(page, { clip: { x: 45, y: 155, width: 1100, height: 505 } });
  const first = await review();
  assert(
    await hasColors(first, [0xfff8ed, 0x211e27, 0x502e3a, 0x183f38]),
    "conflict guidance and three values",
  );
  await click(1105, 697);
  assert.equal(edits.length, 4, "conflicts disable Apply");
  await page.keyboard.press("End");
  await shot("editor-conflict-server");
  assert(!first.equals(await review()), "End reveals Kubernetes changes");
  await page.keyboard.press("Home");
  await pause(400);
  assert(first.equals(await review()), "Home restores the review heading");
  if (longReview) {
    await page.keyboard.press("Tab");
    await pause(250);
    const start = await review();
    await page.keyboard.press("ArrowRight");
    await shot("editor-wide");
    assert(!start.equals(await review()), "inspect a long value horizontally");
    await page.keyboard.press("ArrowLeft");
    await pause(250);
    assert(start.equals(await review()), "return to the start of the field");
    await page.keyboard.press("Tab");
    await shot("editor-focused");
    assert(
      !(await hasColors(await review(), [0xfff8ed])),
      "Tab brings the clipped conflict action into view",
    );
    await page.keyboard.press("Home");
    await pause(300);
    await page.keyboard.press("Enter");
    await pause(300);
    assert.equal(
      edits.length,
      4,
      "cannot resolve a conflict with its button offscreen",
    );
    await page.keyboard.press("End");
    await pause(350);
    const end = await review();
    await page.keyboard.press("PageUp");
    await shot("editor-page-up");
    assert(!end.equals(await review()), "move back from the last field");
    assert(
      !(await hasColors(await review(), [0xfff8ed])),
      "Page Up does not jump to the beginning",
    );
    await page.keyboard.press("Escape");
    await pause(350);
    await click(682, 439);
    assert.equal(edits.at(-1)?.type, "cancelYaml");
    assert.deepEqual(errors, []);
    return;
  }
  await click(220, 547);
  assert.deepEqual(edits.at(-1), {
    type: "acceptYamlCurrent",
    edit: "edit-1",
    conflictSet: "c-1",
    index: 1,
  });
  await page.keyboard.press("Escape");
  await shot("editor-discard");
  assert(await guarded());
  await page.keyboard.press("Escape");
  await pause(350);
  decision = "changed";
  await click(1090, 697);
  assert.deepEqual(edits.at(-1), {
    type: "reviewYaml",
    edit: "edit-2",
    yaml: baseline + "  labels: {}",
  });
  await click(1105, 697);
  assert.deepEqual(edits.at(-1), { type: "applyYaml", review: "r-6" });
  await shot("editor-repreview");
  assert(
    await timestampVisible(),
    "changed server review explains the timestamp",
  );
  assert.equal(edits.length, 7);
  await page.setViewportSize({ width: 390, height: 844 });
  await shot("editor-narrow-review");
  assert(
    await hasColors(await capture(page), [0x502e3a, 0x183f38]),
    "narrow review",
  );
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(550);
  decision = "finish";
  await click(1105, 697);
  await shot("editor-success");
  assert.deepEqual(edits.at(-1), { type: "applyYaml", review: "r-new" });
  assert.equal(edits.length, 8);
  assert(!(await guarded()));
  assert.equal(reads.at(-1)?.object.uid, "id-example-pod");
  assert.equal(
    reads.length,
    1,
    "Reuse the confirmed object without another GET",
  );
  await page.keyboard.press("Enter");
  await pause(450);
  assert.equal(
    edits.at(-1)?.type,
    "beginYaml",
    "return to Edit YAML after Apply",
  );
  await page.keyboard.type("#");
  await page.keyboard.press("Escape");
  await pause(300);
  await click(682, 439);
  await pause(220);
  assert.deepEqual(edits.at(-1), { type: "cancelYaml", edit: "edit-1" });
  assert(!(await guarded()));
  assert.deepEqual(errors, []);
}

async function actionInteractions() {
  // Sample the same edges of both banners so changing outcomes cannot move the table.
  const checkNoticeLayout = async (color) => {
    const sample = async (x, y, width, height) =>
      hasColors(await capture(page, { clip: { x, y, width, height } }), [
        color,
      ]);
    assert(await sample(905, 104, 8, 2), "Aligned top edge");
    assert(await sample(905, 135, 8, 2), "Aligned bottom edge");
    assert(!(await sample(905, 140, 8, 6)), "No extra height");
    assert(!(await sample(221, 110, 10, 20)), "Left inset");
    assert(!(await sample(1189, 110, 10, 20)), "Right inset");
  };
  const hasNotice = async (color) =>
    hasColors(
      await capture(page, { clip: { x: 235, y: 102, width: 900, height: 50 } }),
      [color],
    );
  await click(39, 320);
  if (!actionsDisabled) {
    let authorize;
    holdRestart = new Promise((resolve) => {
      authorize = resolve;
    });
    await click(1166, 142);
    await shot("workload-row-menu");
    assert.equal(reads.length, 0, "row actions leave the inspector closed");
    assert.deepEqual(actionCalls.map((c) => c.type).sort(), [
      "checkDeploymentDelete",
      "checkDeploymentRestart",
      "checkDeploymentScale",
    ]);
    const row = actionCalls[0].object;
    assert.equal(row.uid, "id-example-deployment");
    assert.equal(row.namespace, "default");
    assert.equal(row.view.resource, "Deployment");
    for (const cmd of actionCalls) assert.deepEqual(cmd.object, row);
    const status = page.getByRole("status");
    assert.match(await status.textContent(), /Scale/);
    authorize();
    holdRestart = undefined;
    await pause(450);
    assert.match(
      await status.textContent(),
      /Scale/,
      "late authorization preserves the highlighted action",
    );
    await page.keyboard.press("ArrowUp");
    await pause(250);
    assert.match(await status.textContent(), /Restart/);
    await page.keyboard.press("ArrowDown");
    await pause(250);
    assert.match(await status.textContent(), /Scale/);
    await page.keyboard.press("Enter");
    await pause(400);
    assert.deepEqual(actionCalls.at(-1), {
      type: "readDeploymentScale",
      object: row,
    });
    await page.keyboard.press("Escape");
    await pause(400);
    assert.equal(reads.length, 0);
    assert.match(
      await status.textContent(),
      /Actions for example-deployment in default/,
    );
    await page.keyboard.press("Enter");
    await pause(400);
    assert.equal(actionCalls.length, 7);
    await click(410, 320);
    assert.equal(reads.length, 0);
    await click(1166, 142);
    await page.keyboard.press("Escape");
    await pause(400);
    assert.equal(actionCalls.length, 10);
    assert(
      actionCalls.every(
        (c) => c.type.startsWith("check") || c.type.startsWith("read"),
      ),
    );
    actionCalls.length = 0;
  }
  await click(285, 142);
  await shot("action-panel");
  assert.equal(reads.at(-1)?.object.view.resource, "Deployment");
  await click(1033, 477);
  await shot("action-menu");
  if (actionsDisabled) {
    await assert.rejects(
      page.evaluate(
        (object) =>
          window.gpuiCall(
            JSON.stringify({ type: "checkDeploymentRestart", object }),
            0,
            false,
          ),
        reads.at(-1).object,
      ),
      /Unavailable/,
    );
    assert.deepEqual(actionCalls, []);
    assert.deepEqual(errors, []);
    return;
  }
  assert.equal(actionCalls.length, 3);
  assert.deepEqual(actionCalls.map((c) => c.type).sort(), [
    "checkDeploymentDelete",
    "checkDeploymentRestart",
    "checkDeploymentScale",
  ]);
  for (const cmd of actionCalls)
    assert.deepEqual(cmd.object, reads.at(-1).object);
  await click(444, 473);
  await click(444, 433);
  await shot("action-scale");
  assert.equal(actionCalls.at(-1)?.type, "readDeploymentScale");
  const target = reads.at(-1).object;
  await page.keyboard.type("0");
  await shot("action-zero");
  for (let i = 0; i < 3; i++) await page.keyboard.press("Tab");
  await pause(250);
  assert.match(
    await page.getByRole("status").textContent(),
    /Scale Deployment example-deployment.*From 3 to 0 replicas.*stop all replicas/,
  );
  const deploymentViews = () =>
    views.filter((request) => request.view.resource === "Deployment").length;
  const beforeScale = deploymentViews();
  await click(785, 512);
  await shot("action-scaled");
  assert.deepEqual(actionCalls.at(-1), {
    type: "scaleDeployment",
    object: target,
    replicas: 0,
    resourceVersion: "42",
  });
  assert.equal(actionCalls.length, 5);
  assert.equal(deploymentViews(), beforeScale + 1, "Refresh once after submit");
  assert(await hasNotice(0xebfaf5), "Scale status appears above the table");
  await checkNoticeLayout(0xebfaf5);
  await click(1164, 121);
  assert(!(await hasNotice(0xebfaf5)), "Dismiss scale status");
  denied = false;
  await click(63, 406);
  await click(286, 142);
  await shot("action-stateful");
  const set = reads.at(-1).object;
  assert.equal(set.view.resource, "StatefulSet");
  await click(1050, 477);
  await click(440, 482);
  await shot("action-delete");
  await page.keyboard.type(set.name + "x");
  await click(780, 520);
  assert.equal(actionCalls.length, 8);

  await page.keyboard.press("Control+a");
  await page.keyboard.type(set.name);
  await shot("action-confirm");
  await page.keyboard.press("Tab");
  await pause(250);
  assert.match(
    await page.getByRole("status").textContent(),
    /Delete StatefulSet .*persistent volume claims/,
  );
  let refreshed;
  holdWorkloadRefresh = new Promise((resolve) => {
    refreshed = resolve;
  });
  await click(780, 520);
  assert.deepEqual(actionCalls.at(-1), {
    type: "deleteStatefulSet",
    object: set,
  });
  assert.equal(actionCalls.length, 9);
  assert(await hasNotice(0xebfaf5), "Deletion status");
  await page.keyboard.press("Enter");
  await pause(250);
  assert.equal(actionCalls.length, 9, "disabled while data is refreshing");
  refreshed();
  holdWorkloadRefresh = undefined;
  await pause(450);
  assert.equal(
    await page.getByRole("status").textContent(),
    "Workload actions, button",
  );
  await page.keyboard.press("Enter");
  await pause(450);
  assert.equal(actionCalls.length, 12, "Return focus to Actions after refresh");
  await click(433, 399);
  await shot("action-restart");
  const latest = reads.at(-1).object;
  assert.equal(actionCalls.length, 12);
  await click(780, 487);
  assert.deepEqual(actionCalls.at(-1), {
    type: "restartStatefulSet",
    object: latest,
  });
  assert.equal(actionCalls.length, 13);
  await shot("action-rejected");
  assert(
    await hasNotice(0xfff8ed),
    "Rejected restart replaces deletion status",
  );
  assert(!(await hasNotice(0xebfaf5)));
  await checkNoticeLayout(0xfff8ed);
  await click(39, 320);
  assert(!(await hasNotice(0xfff8ed)), "Clear notification on navigation");
  assert.equal(actionCalls.length, 13, "Never retry a mutation");
  // A failed host response forwards the stable code only, never the body.
  const code = await page.evaluate(async (object) => {
    const original = window.fetch;
    window.fetch = (url, options) => {
      if (
        url === "/api/v1/call" &&
        JSON.parse(options.body).type === "readStatefulSetScale"
      )
        return Promise.resolve(
          Response.json(
            { code: "rejected", message: "fixture failure" },
            { status: 409 },
          ),
        );
      return original(url, options);
    };
    try {
      await window.gpuiCall(
        JSON.stringify({ type: "readStatefulSetScale", object }),
        0,
        false,
      );
    } catch (error) {
      return error;
    } finally {
      window.fetch = original;
    }
  }, latest);
  assert.equal(code, "rejected");

  // Row actions must never switch to the object in the inspector.
  await click(285, 142);
  const inspected = reads.at(-1).object;
  assert.equal(inspected.uid, "id-example-deployment");
  const readCount = reads.length;
  await click(1166, 169);
  await shot("row-second-menu");
  assert.equal(reads.length, readCount);
  assert.equal(actionCalls.length, 16);
  const second = actionCalls.at(-1).object;
  assert.equal(second.uid, "second");
  assert.equal(second.name, "second-deployment");
  assert.deepEqual(second.view, inspected.view);
  await click(1012, 205);
  await shot("row-restart");
  assert.match(
    await page.getByRole("status").textContent(),
    /^Cancel\. Restart Deployment second-deployment in namespace default, cluster sample · sandbox\..*rollout strategy/,
  );
  assert.equal(actionCalls.length, 16, "opening a confirmation never writes");
  await click(780, 487);
  await shot("row-restarted");
  assert.deepEqual(actionCalls.at(-1), {
    type: "restartDeployment",
    object: second,
  });
  assert.equal(actionCalls.length, 17);
  assert(reads.length > readCount, "refresh the inspector after a row action");
  assert.equal(reads.at(-1).object.uid, inspected.uid);
  assert.deepEqual(errors, []);
}

async function consoleInteractions() {
  await click(265, 142);
  await click(780, 515);
  await shot("console-wide");
  assert.equal(logRequests.length, 1);
  await selectText(page, 241, 690, 261, 707);
  await shot("console-range");
  assert.equal(await keyboardCopy(page), "one🌱\npar");
  await page.keyboard.press("ControlOrMeta+a");
  assert.equal(
    await keyboardCopy(page),
    "界".repeat(48) +
      "wide-hit\n" +
      "W".repeat(280) +
      "far-hit\none🌱\npartial\nlast\n",
  );
  await page.keyboard.press("Control+f");
  await page.keyboard.type("wide-hit");
  await page.setViewportSize({ width: 390, height: 800 });
  await shot("console-wrap");
  const highlighted = async (x, y, width, height) =>
    hasColors(
      await capture(page, { clip: { x, y, width, height } }),
      [0xff953c],
    );
  assert(
    await highlighted(12, 663, 365, 115),
    "Full-width glyphs wrap before the hit",
  );
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  await click(610, 550);
  await page.keyboard.press("Control+f");
  await page.keyboard.press("Control+a");
  await page.keyboard.type("far-hit");
  await shot("console-unwrapped");
  assert(
    await highlighted(750, 609, 438, 160),
    "Reveal the distant hit in monospace text",
  );
  assert.equal(logRequests.length, 1, "Reflow keeps the stream");
  await page.evaluate(() => {
    window.streamFixture = true;
  });
  await page.keyboard.press("Control+f");
  await page.keyboard.press("Escape");
  await click(532, 550);
  await shot("console-follow");
  await click(247, 621);
  await page.keyboard.press("ControlOrMeta+a");
  await page.evaluate(() => window.appendLog(" part\nthird\n"));
  await pause(350);
  assert.equal(await keyboardCopy(page), "first\nsecond");
  await page.keyboard.press("ControlOrMeta+a");
  assert.equal(await keyboardCopy(page), "first\nsecond part\nthird\n");
  assert.deepEqual(errors, []);
}

async function shellInteractions() {
  await page.evaluate(() => {
    const original = window.fetch;
    window.shells = [];
    window.controls = [];
    window.fetch = (url, init) => {
      const body = init?.body && JSON.parse(init.body);
      if (
        url === "/api/v1/call" &&
        ["shellInput", "shellResize", "shellClose"].includes(body.type)
      ) {
        window.controls.push(body);
        return Promise.resolve(Response.json({ type: "shellAck" }));
      }
      if (url !== "/api/v1/subscribe" || body.type !== "podShell")
        return original(url, init);
      const id = "tty-" + (window.shells.length + 1);
      const record = { body, id, sequence: 0, aborted: false };
      window.shells.push(record);
      init.signal.addEventListener("abort", () => (record.aborted = true));
      const stream = new ReadableStream({
        start(controller) {
          record.send = (payload) => {
            const frame = {
              subscription: id,
              generation: body.object.view.generation,
              sequence: ++record.sequence,
              payload,
            };
            controller.enqueue(
              new TextEncoder().encode(JSON.stringify(frame) + "\n"),
            );
          };
          record.ready = () => {
            record.send({ type: "shellReady" });
            record.send({
              type: "shellOutput",
              data: btoa("\x1b[32mfixture\x1b[0m $ "),
            });
          };
        },
      });
      return Promise.resolve(
        new Response(stream, {
          headers: { "Content-Type": "application/x-ndjson" },
        }),
      );
    };
  });
  const commands = () => page.evaluate(() => window.controls);
  const launches = () => page.evaluate(() => window.shells.map((s) => s.body));
  const assertBlocked = async () => {
    assert.equal(await page.evaluate(() => window.gpuiShells()), false);
    await assert.rejects(
      page.evaluate(() =>
        window.gpuiSubscribe(JSON.stringify({ type: "podShell" }), false),
      ),
      /Unavailable/,
    );
    await assert.rejects(
      page.evaluate(() =>
        window.gpuiCall(JSON.stringify({ type: "shellInput" }), 0, false),
      ),
      /Unavailable/,
    );
  };
  await click(265, 142);
  await click(343, 515);
  await click(609, 647);
  assert.deepEqual(await launches(), [], "Waiting container must not launch");
  await click(267, 565);
  await shot("shell-start");
  await click(605, 605);
  await shot("shell-pending");
  if (shellDisabled) {
    await assertBlocked();
    assert.deepEqual(await launches(), []);
    assert.deepEqual(errors, []);
    return;
  }
  assert.deepEqual(await launches(), [
    { type: "podShell", object: reads[0].object, container: "app" },
  ]);
  await page.keyboard.type("early");
  assert.deepEqual(await commands(), []);
  await page.evaluate(() => window.shells[0].ready());
  await shot("shell-ready");
  await page.keyboard.type("abc");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Control+c");
  await page.keyboard.press("Control+Backspace");
  await page.keyboard.press("Shift+F2");
  await page.keyboard.press("Enter");
  await pause(500);
  const controls = await commands();
  assert.equal(controls[0]?.type, "shellResize");
  assert(controls[0].cols > 20 && controls[0].rows > 4);
  for (const cmd of controls) {
    assert.equal(cmd.shell, "tty-1");
    assert.equal(cmd.connection, "c");
  }
  const input = controls
    .filter((c) => c.type === "shellInput")
    .map((c) => atob(c.data))
    .join("");
  assert.equal(input, "abc\x1b[A\t\x03\x08\x1b[1;2Q\r");
  const inputs = async () =>
    (await commands()).filter((c) => c.type === "shellInput");
  await page.keyboard.press("Shift+Tab");
  await pause(180);
  assert.equal(
    (await inputs()).length,
    controls.filter((c) => c.type === "shellInput").length,
  );
  const initialSize = controls.filter((c) => c.type === "shellResize").at(-1);
  const output = async (data, tab = 0) => {
    await page.evaluate(
      ([data, tab]) =>
        window.shells[tab].send({ type: "shellOutput", data: btoa(data) }),
      [data, tab],
    );
    await pause(250);
  };
  const sent = async () =>
    (await inputs())
      .map((c) => atob(c.data))
      .join("")
      .slice(input.length);
  const drag = async () => {
    await page.mouse.move(24, 621);
    await page.mouse.down();
    await page.mouse.move(51, 635);
    await page.mouse.up();
    await pause(300);
  };
  await drag();
  assert.equal(await sent(), "", "ordinary programs keep local selection");
  await output("\x1b[?1002h\x1b[?1006h");
  await drag();
  const reported = "\x1b[<0;1;1M\x1b[<32;5;2M\x1b[<0;5;2m";
  assert.equal(await sent(), reported, "drag reports terminal cells");
  await page.mouse.wheel(0, 100);
  await pause(300);
  assert.equal(await sent(), reported + "\x1b[<65;5;2M", "wheel down");
  await page.keyboard.down("Shift");
  await drag();
  await page.keyboard.up("Shift");
  await shot("shell-selection");
  assert(
    await hasColors(await capture(page), [0x655076]),
    "drag selects text when Shift is held",
  );
  assert.equal(
    await sent(),
    reported + "\x1b[<65;5;2M",
    "Shift keeps selection local",
  );
  await output("\x1b[?1002l");
  await click(24, 621);
  assert.equal(await sent(), reported + "\x1b[<65;5;2M", "tracking disabled");
  await output("row\r\n".repeat(90) + "live prompt $ ");
  const grid = () =>
    capture(page, { clip: { x: 21, y: 614, width: 300, height: 168 } });
  const bottom = await grid();
  const resizes = async () =>
    (await commands()).filter((c) => c.type === "shellResize").length;
  const beforeScroll = await resizes();
  await page.mouse.wheel(0, -110);
  await pause(450);
  assert(!bottom.equals(await grid()), "scroll through terminal history");
  await page.mouse.wheel(0, 200);
  await pause(450);
  assert.equal(
    await resizes(),
    beforeScroll,
    "reading scrollback must not resize the remote TTY",
  );
  assert(
    bottom.equals(await grid()),
    "the latest prompt survives local scrolling",
  );
  const beforePixels = (await sent()).length;
  await page.keyboard.press("Shift+PageUp");
  await pause(250);
  assert(!bottom.equals(await grid()), "Shift+PageUp reads older output");
  await page.keyboard.press("Shift+PageDown");
  await pause(250);
  assert(bottom.equals(await grid()), "Shift+PageDown restores the prompt");
  assert.equal((await sent()).length, beforePixels, "history keys stay local");
  await output("\x1b[?1002;1016h");
  await drag();
  const pixels = (await sent()).slice(beforePixels);
  const press = /^\x1b\[<0;(\d+);(\d+)M/.exec(pixels);
  assert(press, "pixel drag starts with a button press");
  const x = Number(press[1]);
  const y = Number(press[2]);
  assert(x < 7 && y < 14, "press is inside the first terminal cell");
  const end = [x + 27, y + 14].join(";");
  assert.equal(pixels, press[0] + "\x1b[<32;" + end + "M\x1b[<0;" + end + "m");
  await output("\x1b[?1016l\x1b[?1002l");
  const beforeFocus = (await sent()).length;
  await output("\x1b[?1004h");
  await page.keyboard.press("Shift+Tab");
  await pause(250);
  await click(24, 621);
  assert.equal(
    (await sent()).slice(beforeFocus),
    "\x1b[I\x1b[O\x1b[I",
    "focus mode reports the current state and both transitions",
  );
  await output("\x1b[?1004l");
  await click(605, 457);
  assert.equal((await launches()).length, 2);
  await page.evaluate(() => window.shells[1].ready());
  await shot("shell-second");
  const dock = await capture(page, {
    clip: { x: 12, y: 542, width: 1176, height: 248 },
  });
  assert(
    await hasColors(dock, [0x211e27, 0xffebdb, 0xe4a178]),
    "React terminal and selected tab colors",
  );
  await click(605, 457);
  assert.equal((await launches()).length, 2, "browser session limit");
  await click(236, 562);
  await page.keyboard.type("y");
  await pause(300);
  assert.equal((await inputs()).at(-1).shell, "tty-2");
  const tabKey = async (key) => {
    await page.keyboard.press(key);
    await pause(140);
  };
  const focusTab = async () => {
    for (let i = 0; i < 4; i++) await tabKey("Shift+Tab");
  };
  const beforeKeys = (await inputs()).length;
  await focusTab();
  await tabKey("ArrowLeft");
  await shot("shell-tab-focus");
  await tabKey("Enter");
  assert.equal(
    (await inputs()).length,
    beforeKeys,
    "tab navigation stays out of the TTY",
  );
  await page.keyboard.type("x");
  await pause(300);
  assert.equal((await inputs()).at(-1).shell, "tty-1");
  assert.equal(atob((await inputs()).at(-1).data), "x");
  await click(1145, 561);
  await shot("shell-max");
  const size = () =>
    commands().then((cs) =>
      cs.filter((c) => c.type === "shellResize" && c.shell === "tty-1").at(-1),
    );
  assert(
    (await size()).rows > initialSize.rows,
    "maximize resizes the active TTY",
  );
  await click(1145, 68);
  assert.equal((await size()).rows, initialSize.rows);
  await click(1175, 561);
  const count = (await inputs()).length;
  await page.keyboard.type("z");
  await pause(300);
  assert.equal(
    (await inputs()).length,
    count,
    "hidden terminal must not accept input",
  );
  await shot("shell-collapsed");
  await click(1160, 781);
  await shot("shell-expanded");
  await output(
    "row\r\n".repeat(90) + "\x1b[48;2;43;190;199mfinal line\x1b[0m",
    1,
  );
  await page.evaluate(() => {
    let s = window.shells[1];
    s.send({ type: "shellExit", code: 0 });
    s.send({ type: "end" });
  });
  await pause(450);
  await click(236, 562);
  await shot("shell-exited");
  assert(
    await hasColors(await grid(), [0x2bbec7]),
    "exit status leaves the final line visible",
  );
  await page.keyboard.type("q");
  await pause(200);
  assert.equal((await inputs()).length, count);
  await click(105, 562);
  await click(630, 65);
  await click(346, 562);
  await page.keyboard.type("d");
  await pause(250);
  assert.equal(
    (await inputs()).length,
    count,
    "closing another tab must not focus the live shell",
  );
  await click(600, 538);
  await tabKey("Home");
  assert(
    (await size()).rows < initialSize.rows,
    "minimize dock height with Home",
  );
  await tabKey("End");
  assert((await size()).rows > initialSize.rows, "grow dock height with End");
  await shot("shell-tall");
  await click(70, 450);
  await focusTab();
  await tabKey("Delete");
  const closes = () =>
    commands().then((cs) =>
      cs.filter((c) => c.type === "shellClose").map((c) => c.shell),
    );
  assert.deepEqual(await closes(), ["tty-1"]);
  assert.equal(await page.evaluate(() => window.shells[0].aborted), true);
  await click(605, 605);
  assert.equal((await launches()).length, 3);
  await page.evaluate(() => window.shells[2].ready());
  await pause(350);
  await click(831, 368);
  await click(106, 562);
  await page.keyboard.press("Meta+f");
  await page.keyboard.type("b");
  await pause(350);
  assert.equal((await inputs()).at(-1).shell, "tty-3");
  assert.equal(atob((await inputs()).at(-1).data), "b");
  revoked = true;
  await page.waitForFunction(() => window.shells[2].aborted, undefined, {
    timeout: 7500,
  });
  for (let n = 0; n < 40 && !calls.includes("disconnect"); n++)
    await pause(100);
  assert.deepEqual(await closes(), ["tty-1", "tty-3"]);
  // Complete the local disconnect and chooser refresh before switching the
  // simulated origin's authentication mode. Late local requests use a bearer token.
  await pause(450);
  expire = true;
  await cancelRevokedConnection();
  await checkSessionEnded("localWeb");
  expire = false;
  assert(calls.includes("disconnect"));
  revoked = false;
  hosted = true;
  await page.goto("http://127.0.0.1:4197/assets/gpui.html");
  await page.waitForFunction(() => !!window.gpuiShells);
  await assertBlocked();
  assert.deepEqual(errors, []);
}
async function forwardAlertInteractions() {
  const hasAlert = async (y) =>
    hasColors(
      await capture(page, { clip: { x: 2, y, width: 360, height: 24 } }),
      [0xfff8ed],
    );
  const reads = () => localOps.filter((c) => c.type === "listForwards").length;
  await click(955, 143);
  await click(735, 550);
  assert.equal(listeners.length, 1);
  await page.keyboard.press("Escape");
  await pause(450);
  assert(!(await hasAlert(58)));
  const before = reads();
  forwardFailures = [
    {
      id: listeners[0].id,
      message: "Port forward stopped. The selected Pod is unavailable.",
    },
    {
      id: "other",
      message: "Port forward stopped. Check port-forward permissions.",
    },
  ];
  listeners = [];
  for (let n = 0; n < 50 && reads() === before; n++) await pause(100);
  assert(reads() > before);
  await shot("port-failures");
  assert(
    await hasAlert(58),
    "a stopped listener is visible outside Port Forwards",
  );
  assert(await hasAlert(111), "failures have separate alerts");
  await page.setViewportSize({ width: 1200, height: 540 });
  await pause(450);
  await click(387, 151);
  await page.mouse.move(900, 400);
  await pause(650);
  await page.keyboard.press("ArrowUp");
  await shot("port-alert-picker");
  assert(
    await hasColors(
      await capture(page, { clip: { x: 345, y: 465, width: 230, height: 72 } }),
      [0xac400f],
    ),
    "Last highlighted namespace stays visible below stacked alerts",
  );
  await page.keyboard.press("Escape");
  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  const second = await capture(page, {
    clip: { x: 12, y: 91, width: 480, height: 35 },
  });
  await click(1164, 67);
  assert(await hasAlert(58));
  assert(!(await hasAlert(111)));
  assert(
    (
      await capture(page, { clip: { x: 12, y: 50, width: 480, height: 35 } })
    ).equals(second),
    "dismiss only the selected listener",
  );
  const count = reads();
  await click(64, 340);
  assert(reads() > count, "reopen Port Forwards to refresh the snapshot");
  await page.keyboard.press("Escape");
  await pause(450);
  assert(!(await hasAlert(111)), "refresh keeps the first alert dismissed");
  await page.setViewportSize({ width: 390, height: 720 });
  await shot("port-failure-narrow");
  await click(354, 76);
  assert(!(await hasAlert(58)));

  await page.setViewportSize({ width: 1200, height: 800 });
  await pause(450);
  forwardFailures = Array.from({ length: 5 }, (_, i) => ({
    id: "failure-" + i,
    message: "Port forward stopped for Pod " + (i + 1) + ".",
  }));
  await click(64, 293);
  await page.keyboard.press("Escape");
  await pause(450);
  assert(await hasAlert(58));
  await click(250, 22);
  await page.keyboard.press("Escape");
  await page.mouse.move(900, 400);
  const visibleFocus = async () =>
    hasColors(
      await capture(page, { clip: { x: 1140, y: 45, width: 48, height: 128 } }),
      [0xffbc7a],
    );
  const tab = async (key) => {
    await page.keyboard.press(key);
    await pause(200);
  };
  for (let i = 0; i < 8 && !(await visibleFocus()); i++) await tab("Tab");
  assert(await visibleFocus(), "Focus reaches the first dismiss button");
  for (const key of ["Tab", "Shift+Tab"]) {
    for (let i = 0; i < 4; i++) {
      await tab(key);
      assert(
        await visibleFocus(),
        key + " reveals the focused alert " + (i + 1),
      );
    }
    await shot(key === "Tab" ? "port-alert-last" : "port-alert-first");
  }
  assert.equal(localOps.filter((c) => c.type === "startForward").length, 1);
  assert(!localOps.some((c) => c.type === "stopForward"));
  assert.deepEqual(errors, []);
}

async function accessInteractions() {
  if (forwardAlerts) return forwardAlertInteractions();
  if (accessDisabled) {
    for (const type of [
      "fileAccess",
      "listForwards",
      "startForward",
      "stopForward",
    ]) {
      await assert.rejects(
        page.evaluate(
          (type) =>
            window.gpuiCall(
              JSON.stringify({
                type,
                connection: "c",
                object: { view: { connection: "c" } },
              }),
              0,
              false,
            ),
          type,
        ),
        /Unavailable/,
      );
    }
    await assert.rejects(
      page.evaluate(() =>
        window.gpuiSubscribe(JSON.stringify({ type: "podFiles" }), false),
      ),
      /Unavailable/,
    );
    assert.deepEqual(localOps, []);
    return;
  }
  if (forwardTest) {
    await shot("port-table");
    assert.equal(localOps[0]?.type, "listForwards");
    await click(955, 143);
    await shot("port-start");
    await page.keyboard.type("65536");
    await click(735, 550);
    assert.equal(listeners.length, 0);
    await page.keyboard.press("Escape");
    await pause(250);
    await click(955, 143);
    await click(735, 550);
    await shot("port-running");
    assert.equal(listeners.length, 1);
    await page.keyboard.press("Escape");
    await pause(250);
    await click(64, 293);
    await shot("port-list");
    const start = localOps.find((c) => c.type === "startForward");
    assert.equal(start.local, null);
    assert.equal(start.scheme, "http");
    assert.equal(start.remote, 80);
    assert.deepEqual(start.object, {
      name: "example-pod",
      namespace: "default",
      uid: "id-example-pod",
      view: views[0].view,
    });
    await page.evaluate(() => {
      window.testUrls = [];
      window.open = () => ({
        closed: false,
        opener: null,
        location: { replace: (url) => window.testUrls.push(url) },
      });
    });
    await assert.rejects(
      page.evaluate(() =>
        window.gpuiOpenForward("other", "issued-example-pod"),
      ),
    );
    await click(706, 425);
    assert.deepEqual(await page.evaluate(() => window.testUrls), [
      "http://127.0.0.1:41000",
    ]);
    await click(810, 425);
    assert.equal(listeners.length, 0);
    assert.deepEqual(
      localOps.find((c) => c.type === "stopForward"),
      { type: "stopForward", connection: "c", id: "issued-example-pod" },
    );
    await assert.rejects(
      page.evaluate(() => window.gpuiOpenForward("c", "issued-example-pod")),
    );
    await page.keyboard.press("Escape");
    await pause(250);
    await click(52, 322);
    await shot("service-port-table");
    await click(955, 143);
    await page.keyboard.type("43001");
    await click(388, 460);
    await click(735, 550);
    await shot("service-active");
    const service = localOps.filter((c) => c.type === "startForward").at(-1);
    assert.equal(service.object.view.resource, "Service");
    assert.equal(service.local, 43001);
    assert.equal(service.scheme, "https");
    assert.equal(service.remote, 443);
    assert.deepEqual(await page.evaluate(() => window.testUrls), [
      "http://127.0.0.1:41000",
      "https://127.0.0.1:43001",
    ]);
    await page.keyboard.press("Escape");
    await pause(250);
    await click(1014, 144);
    assert.equal(localOps.filter((c) => c.type === "startForward").length, 2);
    revoked = true;
    for (let n = 0; n < 60 && !calls.includes("disconnect"); n++)
      await pause(120);
    assert(calls.includes("disconnect"));
    await assert.rejects(
      page.evaluate(() =>
        window.gpuiOpenForward("c", "issued-example-service"),
      ),
    );
    await pause(450);
    expire = true;
    await cancelRevokedConnection();
    await checkSessionEnded("localWeb");
    expire = false;
    revoked = false;
    hosted = true;
    await page.goto("http://127.0.0.1:4197/assets/gpui.html");
    await page.waitForFunction(() => !!window.gpuiCall);
    await assert.rejects(
      page.evaluate(() =>
        window.gpuiCall(
          JSON.stringify({ type: "listForwards", connection: "c" }),
          0,
          false,
        ),
      ),
      /Unavailable/,
    );
  } else {
    await click(265, 142);
    await click(830, 515);
    await shot("file-access");
    assert.deepEqual(localOps, [
      { type: "fileAccess", connection: "c", enable: false },
    ]);
    await click(281, 656);
    await shot("file-root");
    assert.equal(localOps[1].enable, true);
    assert.equal(localOps[2].path, "/");
    assert.equal(localOps[2].container, "app");
    assert.deepEqual(localOps[2].object, reads[0].object);
    await click(943, 598);
    assert.equal(localOps.at(-1).action, "usage");
    await click(304, 673);
    assert.equal(localOps.length, 4, "metadata only for links");
    await click(304, 647);
    assert.equal(localOps.at(-1).path, "/data");
    await page.evaluate(() => {
      const previous = window.fetch;
      window.fetch = (url, init) => {
        if (
          url === "/api/v1/subscribe" &&
          JSON.parse(init.body).type === "podFiles"
        ) {
          if (JSON.parse(init.body).action !== window.stallFileAction)
            return previous(url, init);
          window.fileAttempts = (window.fileAttempts || 0) + 1;
          window.fileWaiting = true;
          return new Promise((_, reject) =>
            init.signal.addEventListener("abort", () => {
              window.fileCancelled = true;
              reject(new DOMException("cancelled", "AbortError"));
            }),
          );
        }
        return previous(url, init);
      };
    });
    const checkCancelled = async () => {
      await page.waitForFunction(() => window.fileCancelled, undefined, {
        timeout: 4000,
      });
      await page.evaluate(() => {
        window.fileCancelled = false;
        window.fileWaiting = false;
      });
    };
    await page.evaluate(() => {
      window.stallFileAction = "preview";
    });
    await click(306, 699);
    assert(await page.evaluate(() => window.fileWaiting));
    await click(639, 650);
    await checkCancelled();
    await page.evaluate(() => {
      window.stallFileAction = "";
    });
    await click(306, 699);
    await shot("file-preview");
    assert.equal(localOps.at(-1).path, "/plain");
    assert.equal(localOps.at(-1).action, "preview");
    fileScenario = "omit";
    const beforeRefresh = localOps.length;
    await click(1151, 553);
    await shot("file-partial");
    assert.equal(localOps.length, beforeRefresh + 1);
    assert.equal(localOps.at(-1).action, "list");
    fileScenario = "";
    await click(1151, 553);
    assert.deepEqual(
      localOps.slice(-2).map((c) => c.action),
      ["list", "preview"],
    );
    const preview = () =>
      capture(page, { clip: { x: 565, y: 585, width: 590, height: 190 } });
    const first = await preview();
    const beforePage = localOps.length;
    const numbers = () =>
      capture(page, { clip: { x: 541, y: 700, width: 54, height: 75 } });
    const topLines = await numbers();
    await page.keyboard.press("PageDown");
    await shot("file-scroll");
    assert(
      !topLines.equals(await numbers()),
      "scroll inside the docked preview",
    );
    await page.keyboard.press("Home");
    await pause(300);
    assert(topLines.equals(await numbers()), "return to the first line");
    await click(727, 677);
    assert(!first.equals(await preview()), "show page two");
    await click(579, 677);
    await page.mouse.move(260, 621);
    await pause(250);
    assert.equal(
      localOps.length,
      beforePage,
      "paging does not reread the container",
    );
    await page.evaluate(() => {
      window.stallFileAction = "list";
    });
    await click(259, 621);
    assert(await page.evaluate(() => window.fileWaiting));
    await click(259, 621);
    await checkCancelled();
    assert.equal(
      await page.evaluate(() => window.fileAttempts),
      2,
      "collapse cancels without a second list",
    );
    await page.evaluate(() => {
      window.stallFileAction = "";
    });
    fileScenario = "invalid";
    await click(259, 621);
    assert(
      first.equals(await preview()),
      "failed expansion keeps the open file",
    );
    fileScenario = "";
    await click(259, 621);
    await shot("file-expanded");
    assert.equal(localOps.at(-1).path, "/etc");
    assert(
      first.equals(await preview()),
      "expanding a folder preserves the preview",
    );
    fileScenario = "link";
    const beforeLink = localOps.length;
    await click(1151, 553);
    assert.equal(
      localOps.length,
      beforeLink + 1,
      "do not preview a replacement link",
    );
    assert.equal(localOps.at(-1).action, "list");
    fileScenario = "";
    await click(259, 621);
    await click(320, 647);
    await shot("file-yaml");
    assert.equal(localOps.at(-1).path, "/etc/demo.yaml");
    assert(await hasYamlPalette(await preview()), "YAML palette");
    await checkConsoleCorner(page, 545, 638);
    await selectText(page, 617, 652, 710, 652);
    assert.equal(await keyboardCopy(page), "example");
    await page.keyboard.press("Shift+Tab");
    await pause(120);
    assert.equal(await keyboardCopy(page), null);
    await page.keyboard.press("Tab");
    await pause(120);
    await page.keyboard.press("ControlOrMeta+a");
    assert.equal(await keyboardCopy(page), "name: example\ncount: 2\n");
    const count = localOps.length;
    await click(299, 621);
    await click(283, 594);
    assert.equal(localOps.length, count, "reuse the parent listings");
    await click(357, 555);
    await shot("file-picker");
    await click(275, 618);
    assert.equal(localOps.at(-1).container, "setup");
    assert.equal(localOps.at(-1).path, "/");
    await click(324, 555);
    await page.keyboard.press("ArrowUp");
    await pause(200);
    await page.keyboard.press("Enter");
    await pause(420);
    assert.equal(localOps.at(-1).container, "app");
    await click(1050, 555);
    await click(305, 647);
    assert.equal(localOps.at(-1).path, "/.hidden");
    await click(1050, 555);
    await shot("file-hidden-off");
    await page.evaluate(() => {
      window.stallFileAction = "usage";
    });
    await click(943, 598);
    assert(await page.evaluate(() => window.fileWaiting));
    await shot("file-waiting");
    await click(983, 599);
    await checkCancelled();
    await click(943, 598);
    assert(await page.evaluate(() => window.fileWaiting));
    await click(356, 556);
    await click(275, 618);
    await checkCancelled();
    assert.equal(localOps.at(-1).container, "setup");
    await click(943, 598);
    assert(await page.evaluate(() => window.fileWaiting));
    const oldGeneration = localOps.at(-1).object.view.generation;
    await page.evaluate(() => {
      const next = window.gpuiNext;
      window.gpuiNext = async (id, paging) => {
        const data = await next(id, paging);
        if (data && paging) {
          const frame = JSON.parse(data)[1];
          if (
            frame.payload.type === "status" &&
            ["Reconnecting", "Watching"].includes(frame.payload.message)
          ) {
            await new Promise((resolve) => {
              window.releasePrimary = () => {
                delete window.releasePrimary;
                resolve();
              };
            });
          }
        }
        return data;
      };
    });
    await click(1136, 64);
    await page.waitForFunction(() => window.fileCancelled, undefined, {
      timeout: 4000,
    });
    for (
      let n = 0;
      n < 30 && !(localOps.at(-1).object?.view.generation > oldGeneration);
      n++
    )
      await pause(100);
    assert(localOps.at(-1).object.view.generation > oldGeneration);
    await releasePrimaryChange();
    const beforeRecovery = localOps.length;
    await releasePrimaryChange();
    for (let n = 0; n < 40 && localOps.length < beforeRecovery + 2; n++)
      await pause(100);
    assert.deepEqual(
      localOps.slice(beforeRecovery).map((c) => c.type),
      ["fileAccess", "podFiles"],
    );
    assert.equal(localOps.at(-1).action, "list");
    await page.evaluate(() => {
      window.fileCancelled = false;
      window.fileWaiting = false;
    });
    await click(943, 598);
    assert(await page.evaluate(() => window.fileWaiting));
    await click(260, 515);
    await page.waitForFunction(() => window.fileCancelled, undefined, {
      timeout: 4000,
    });
    fileAllowed = false;
    enabled = false;
    await click(830, 515);
    await shot("file-denied");
    assert.equal(localOps.at(-1).enable, false);
    assert.equal(localOps.filter((c) => c.enable).length, 1);
  }
  assert.deepEqual(errors, []);
}
