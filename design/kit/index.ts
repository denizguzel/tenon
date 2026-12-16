// The start page: every demo as a row, newest first, with a sort switch and a filter box.
import { choice } from "./controls.ts";
import { formatDate, loadPages, matches, type Page } from "./pages.ts";

const pages = await loadPages(); // newest first, as the server sends them
const rows = document.querySelector<HTMLElement>("#rows")!;
const filter = document.querySelector<HTMLInputElement>("#filter")!;
const empty = document.querySelector<HTMLElement>("#empty")!;
let sort = "date";

function draw() {
  let shown = pages.filter((p) => matches(p, filter.value));
  if (sort === "name") shown = [...shown].sort((a, b) => a.title.localeCompare(b.title));
  document.querySelector("#count")!.textContent = filter.value ? `${shown.length} of ${pages.length}` : String(pages.length);
  empty.hidden = shown.length > 0;
  empty.textContent = pages.length ? "No demo matches." : "No demos yet.";
  rows.replaceChildren(
    ...shown.map((p: Page) => {
      const tr = document.createElement("tr");
      tr.innerHTML = `<td class="n"></td><td><a></a><div class="desc"></div></td><td class="date"></td><td class="date"></td>`;
      tr.children[0].textContent = String(pages.indexOf(p) + 1);
      const a = tr.querySelector("a")!;
      a.href = p.href;
      a.textContent = p.title;
      tr.querySelector(".desc")!.textContent = p.description;
      tr.children[2].textContent = formatDate(p.created);
      tr.children[3].textContent = formatDate(p.modified);
      return tr;
    }),
  );
}

choice(document.querySelector("#sort")!, "span", (v) => { sort = v; draw(); });
filter.addEventListener("input", draw);
document.addEventListener("keydown", (e) => {
  if (e.key === "/" && document.activeElement !== filter) { filter.focus(); e.preventDefault(); }
  if (e.key === "Escape") { filter.value = ""; draw(); }
});
draw();
