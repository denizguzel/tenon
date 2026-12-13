// Copies the README's pictures and the app icon into public/, so the site and the README
// share one set of files and the repository keeps no second copy. A file that is already
// there with the same content is left alone: rewriting it makes a running dev server
// lose it (it answers 404 until restarted).
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync } from "node:fs";

const root = new URL("../../", import.meta.url);
const pub = new URL("../public/", import.meta.url);

function copy(from, to) {
  if (existsSync(to) && readFileSync(from).equals(readFileSync(to))) return;
  copyFileSync(from, to);
}

mkdirSync(new URL("images/", pub), { recursive: true });
for (const name of readdirSync(new URL("docs/images/", root))) {
  copy(new URL(`docs/images/${name}`, root), new URL(`images/${name}`, pub));
}
copy(new URL("crates/tenon/assets/tenon.png", root), new URL("tenon.png", pub));
