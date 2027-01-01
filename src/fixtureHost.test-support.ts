import type { FluxGraphSnapshot, Frame, GraphNode, GraphScope, Subscription } from "./host";

function fluxNode(
  uid: string,
  expandable = false,
  status = "Ready",
): import("./host").FluxNode {
  return {
    resource: expandable ? "k" : "git",
    row: {
      uid,
      name: uid,
      namespace: "default",
      status,
      createdAt: null,
      ageSeconds: null,
      ready: null,
      restarts: null,
    },
    revision: null,
    reason: null,
    expandable,
  };
}
export const fluxRequest = {
  type: "flux",
  view: { generation: 7, connection: "a" },
  parent: {
    uid: "app",
    name: "app",
    namespace: "default",
    view: {
      generation: 7,
      connection: "a",
      namespace: "default",
      resource: "k",
    },
  },
} as const;
export const fluxFrame = {
  generation: 7,
  sequence: 1,
  subscription: "s",
  payload: {
    type: "flux",
    snapshot: {
      nodes: [{ ...fluxNode("demo"), resource: "deploy" }],
      edges: [{ from: "app", to: "demo", relation: "inventory" }],
      issues: [],
    },
  },
} satisfies Frame;
export const routesRequest = {type:"routes" as const,view:{connection:"demo",generation:7},namespaces:["shop"]};
export const routesFrame = {generation:7,sequence:1,subscription:"s",payload:{type:"routes",snapshot:{sources:[],issues:[],truncated:false,matchLimit:64000}}} satisfies Frame;

function graphNode(resource: string, uid: string, scope: GraphScope, status = "Ready"): GraphNode {
  return { scope, node: { ...fluxNode(uid, false, status), resource } };
}

const graphSnapshot: FluxGraphSnapshot = {
  root: { ...fluxNode("checkout", true), resource: "Kustomization" },
  nodes: [
    graphNode("Ingress", "checkout-ingress", "applied"),
    graphNode("Service", "checkout-service", "applied"),
    graphNode("Deployment", "checkout-api", "applied"),
    graphNode("ReplicaSet", "checkout-api-76bf", "descendant"),
    graphNode("Pod", "checkout-api-76bf-ready", "descendant"),
    graphNode("Pod", "checkout-api-76bf-crash", "descendant", "CrashLoopBackOff"),
    graphNode("ConfigMap", "checkout-config", "external", "Unknown"),
  ],
  edges: [
    { from: "checkout-ingress", to: "checkout-service", relation: "routesTo" },
    { from: "checkout-api", to: "checkout-api-76bf", relation: "owner" },
    { from: "checkout-api-76bf", to: "checkout-api-76bf-ready", relation: "owner" },
    { from: "checkout-api-76bf", to: "checkout-api-76bf-crash", relation: "owner" },
    { from: "checkout-service", to: "checkout-api-76bf-ready", relation: "selects" },
    { from: "checkout-service", to: "checkout-api-76bf-crash", relation: "selects" },
    { from: "checkout-api-76bf-crash", to: "checkout-config", relation: "reads" },
  ],
  issues: [],
  truncated: false,
};

export const graphRequest = {
  type: "fluxGraph",
  object: {
    uid: "checkout",
    name: "checkout",
    namespace: "default",
    view: { connection: "a", generation: 7, namespace: "default", resource: "Kustomization" },
  },
} satisfies Subscription;

export const graphFrame = {
  generation: 7,
  sequence: 1,
  subscription: "s",
  payload: { type: "fluxGraph", snapshot: graphSnapshot },
} satisfies Frame;
