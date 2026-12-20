import { execFileSync } from "node:child_process";
import { buildDesktop, profile } from "./build-gpui.mjs";

const { features } = profile(["desktop", "--full"], process.env);
const executable = buildDesktop(features, process.env);
execFileSync(executable, process.argv.slice(2), { stdio: "inherit" });
