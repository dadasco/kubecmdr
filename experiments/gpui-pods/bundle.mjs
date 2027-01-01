import { createHash } from "node:crypto";
import {
  mkdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join, resolve } from "node:path";
import ts from "typescript";

const app = import.meta.dirname;
const out = resolve(app, "../../dist/gpui");
const source = (name) => {
  const path = resolve(app, name);
  if (realpathSync(path) !== path)
    throw Error("Unexpected browser source " + name);
  return readFileSync(path, "utf8");
};

// Emit only first-party modules. Never resolve a package or follow arbitrary
// import paths. The generated wasm-bindgen module is supplied by build-gpui.
const allowed = new Set(["stream", "volumeWeb", "webTransport", "timestamp"]);
const binding = "/assets/gpui-pods.js";
export function compile(input, imports) {
  const { outputText } = ts.transpileModule(input, {
    compilerOptions: {
      target: ts.ScriptTarget.ES2022,
      module: ts.ModuleKind.ESNext,
      verbatimModuleSyntax: true,
      removeComments: true,
    },
  });
  const file = ts.createSourceFile(
    "module.js",
    outputText,
    ts.ScriptTarget.ES2022,
  );
  const changes = [];
  function visit(node) {
    if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) {
      const specifier = node.moduleSpecifier;
      if (specifier) {
        const path = imports.get(specifier.text);
        if (!path) throw Error("Unexpected browser import " + specifier.text);
        changes.push([specifier.getStart(file), specifier.end, path]);
      }
    }
    if (
      ts.isCallExpression(node) &&
      node.expression.kind === ts.SyntaxKind.ImportKeyword
    ) {
      const [target] = node.arguments;
      if (!target || !ts.isStringLiteral(target) || target.text !== binding)
        throw Error("Unexpected dynamic browser import");
    }
    ts.forEachChild(node, visit);
  }
  visit(file);
  let result = outputText;
  for (const [start, end, path] of changes.reverse())
    result = result.slice(0, start) + JSON.stringify(path) + result.slice(end);
  return result;
}

function build() {
  const assets = new Map();
  function asset(body, ext) {
    const hash = createHash("sha256").update(body).digest("hex").slice(0, 20);
    const name = "gpui-" + hash + "." + ext;
    assets.set(name, body);
    return "/assets/" + name;
  }
  const modules = new Map();
  for (const name of allowed) {
    const js = compile(source("../../src/" + name + ".ts"), modules);
    modules.set("./" + name, asset(js, "js"));
  }
  const imports = new Map(
    [...modules].map(([key, url]) => ["../../../src/" + key.slice(2), url]),
  );
  const entry = asset(compile(source("live-web/start.ts"), imports), "js");
  const files = new Map([
    ["./start.ts", entry],
    [
      "../../../src/port-side.svg",
      asset(source("../../src/port-side.svg"), "svg"),
    ],
    ["../web/screen.css", asset(source("web/screen.css"), "css")],
    ["./session.css", asset(source("live-web/session.css"), "css")],
  ]);
  let html = source("live-web/index.html");
  for (const [name, url] of files) {
    if (!html.includes(JSON.stringify(name)))
      throw Error("Missing browser asset " + name);
    html = html.replace(JSON.stringify(name), JSON.stringify(url));
  }
  const dist = resolve(app, "../../dist");
  mkdirSync(dist, { recursive: true });
  if (realpathSync(dist) !== dist) throw Error("Unexpected output directory");
  rmSync(out, { recursive: true, force: true });
  mkdirSync(join(out, "assets"), { recursive: true });
  for (const [name, body] of assets)
    writeFileSync(join(out, "assets", name), body);
  writeFileSync(join(out, "index.html"), html);
}
if (import.meta.main) {
  if (!process.argv[2]?.split(",").includes("live"))
    throw Error("Expected live GPUI build");
  build();
}
