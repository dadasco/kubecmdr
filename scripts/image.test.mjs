import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

test("image runs with no host credentials or desktop runtime", () => {
  const dockerfile = readFileSync("Dockerfile", "utf8");
  const runtime = dockerfile.split(/^FROM /m).at(-1);
  assert.match(
    dockerfile,
    /^FROM gcr\.io\/distroless\/static-debian13:nonroot@sha256:[0-9a-f]{64} AS upstream$/m,
  );
  assert.match(dockerfile, /^COPY --from=upstream \/ \/runtime\/$/m);
  assert.match(runtime, /^scratch\n/);
  assert.match(runtime, /^WORKDIR \/home\/nonroot$/m);
  assert.match(
    runtime,
    /^ENV SSL_CERT_FILE=\/etc\/ssl\/certs\/ca-certificates\.crt$/m,
  );
  assert.match(runtime, /^USER 65532:65532$/m);
  assert.match(
    runtime,
    /^ENTRYPOINT \["\/kubecmdr-server", "hosted", "--config", "\/etc\/kubecmdr\/hosted.toml"\]$/m,
  );
  assert.doesNotMatch(runtime, /tauri|kubeconfig|gcloud/i);
  assert.deepEqual(runtime.match(/^COPY .+$/gm), [
    "COPY --from=filtered /runtime/ /",
    "COPY --from=server /app/target/release/kubecmdr-server /kubecmdr-server",
  ]);
  const manifest = (name) =>
    JSON.parse(readFileSync("deploy/" + name + ".yaml"));
  const deployment = manifest("deployment");
  const podSpec = deployment.spec.template.spec;
  assert.equal(deployment.spec.replicas, 1);
  assert.equal(deployment.spec.strategy.type, "Recreate");
  assert.equal(podSpec.automountServiceAccountToken, false);
  assert.equal(podSpec.securityContext.runAsNonRoot, true);
  assert.ok(podSpec.volumes.every((v) => v.configMap || v.secret));
  const [container] = podSpec.containers;
  assert.equal(container.securityContext.readOnlyRootFilesystem, true);
  for (const [path, kind, key] of [
    ["/etc/kubecmdr", "configMap", "hosted.toml"],
    ["/run/secrets/google", "secret", "client-secret"],
  ]) {
    const mount = container.volumeMounts.find((v) => v.mountPath === path);
    assert.equal(mount.readOnly, true);
    const volume = podSpec.volumes.find((v) => v.name === mount.name);
    assert.deepEqual(volume[kind].items, [{ key, path: key }]);
  }
  const service = manifest("service").spec;
  assert.equal(service.type, "ClusterIP");
  assert.deepEqual(service.selector, deployment.spec.template.metadata.labels);
  assert.equal(
    service.ports[0].targetPort,
    podSpec.containers[0].ports[0].containerPort,
  );
});

test("hosted web build includes the runtime dependency policy plugin", () => {
  const dockerfile = readFileSync("Dockerfile", "utf8");
  const allow = readFileSync(".dockerignore", "utf8").split(/\r?\n/);
  assert(allow.includes("!vite.config.runtime.ts"));
  assert.match(
    dockerfile,
    /^COPY index\.html .*vite\.config\.runtime\.ts .*\.\/$/m,
  );
});

test("opt-in hosted GPUI target embeds only the standalone GPUI build", () => {
  const release = readFileSync("Dockerfile", "utf8");
  assert.doesNotMatch(release, /gpui/);
  const file = readFileSync("experiments/gpui-pods/Dockerfile", "utf8");
  const stage = (name) => {
    const source = file
      .split(/^FROM /m)
      .find((s) => s.split("\n", 1)[0].endsWith(" AS " + name));
    assert(source, "missing " + name);
    return source;
  };
  const assets = stage("gpui-web");
  assert.match(assets, /npm run build:gpui -- web --full/);
  const server = stage("gpui-server");
  assert.match(server, /COPY --from=gpui-web \/app\/dist\/gpui dist\/gpui/);
  assert.match(server, /--features gpui-only/);
  assert.doesNotMatch(assets + server, /build:web|dist\/web|\.tsx/);
  const image = stage("gpui-preview");
  assert.match(
    image,
    /COPY --from=gpui-server \/app\/target\/release\/kubecmdr-server \/kubecmdr-server/,
  );
  const filtered = (source) =>
    source.match(
      /^FROM gcr\.io[\s\S]*?(?=\n\n(?:# Local development|FROM scratch))/m,
    )?.[0];
  assert.ok(filtered(release));
  assert.equal(filtered(file), filtered(release));
  const runtime = release
    .split(/^FROM /m)
    .at(-1)
    .replace("from=server ", "from=gpui-server ");
  assert.equal(image.replace(" AS gpui-preview", "").trim(), runtime.trim());
});
