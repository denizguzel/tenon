// Copies the README's pictures and the app icon into public/, so the site and the README
// share one set of files and the repository keeps no second copy.
import { cpSync, mkdirSync } from "node:fs";

const root = new URL("../../", import.meta.url);
const pub = new URL("../public/", import.meta.url);
mkdirSync(new URL("images/", pub), { recursive: true });
cpSync(new URL("docs/images/", root), new URL("images/", pub), { recursive: true });
cpSync(new URL("crates/tenon/assets/tenon.png", root), new URL("tenon.png", pub));
