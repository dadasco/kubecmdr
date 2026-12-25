// Reuse the project's locked Lucide artwork during compilation only.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import * as icons from "lucide-react";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
const names =
  "Calculator ShieldAlert Ellipsis File Folder Link2 SquareDashed Boxes Plus SlidersHorizontal Unplug Pencil ListPlus TriangleAlert Trash2 FolderOpen LogOut Bookmark UserRound Cloud KeyRound FileKey2 ArrowRight Server Box Cable FileSliders Database Layers ChevronUp ChevronDown ChevronRight ChevronLeft Search PanelLeftClose PanelLeftOpen RefreshCw ArrowUp ArrowDown Check X Clock CircleHelp Maximize2 Minimize2 ShieldCheck Copy CheckCheck Circle Cpu MemoryStick ArrowLeft Minus Maximize".split(
    " ",
  );
const arms = names.map((name) => {
  const svg = renderToStaticMarkup(
    createElement(icons[name], { stroke: "black", strokeWidth: 1.75 }),
  );
  return '"' + name + '" => ' + JSON.stringify(svg) + ",";
});
writeFileSync(
  join(process.env.OUT_DIR, "icons.rs"),
  "fn artwork(name:&str)->&'static str { match name { " +
    arms.join("\n") +
    " _ => unreachable!() } }",
);
