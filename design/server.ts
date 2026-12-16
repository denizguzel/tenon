// The design demo server: `bun --hot server.ts [PORT]` (or `bun run dev`).
//
// Pages are Bun HTML imports, so their TypeScript and CSS are bundled and reload in the
// browser when edited. Served: /template.html, /demos/<name>.html (every file in demos/, new ones
// picked up without a restart), /pages.json (what the index and the navigator list), /icons/<name>.svg (the app's own icons) and
// the kit's files under /kit/. Only on localhost.
import { readdir, stat } from "node:fs/promises";
import { basename, join } from "node:path";
import home from "./index.html";
import template from "./template.html";

const dir = import.meta.dir;
const iconDir = join(dir, "../crates/tenon-kit/assets/icons");
const port = Number(Bun.argv[2] ?? process.env.TENON_DESIGN_PORT ?? 8765);

// Icon names the demos use that the app does not ship, mapped to the nearest one it does.
const ALIASES: Record<string, string> = {
  cpu: "robot",
  "gear-six": "gear",
  "linux-logo": "fa-linux",
  "list-checks": "list-numbers",
  "magic-wand": "sparkle",
};

const demoDir = join(dir, "demos");
const routes: Record<string, unknown> = { "/": home, "/demos/": home, "/demos": home, "/template.html": template };
const registered = new Set<string>();

interface Page { href: string; name: string; title: string; description: string; created: number; modified: number; size: number }

const strip = (html: string) =>
  html.replace(/<[^>]*>/g, "").replace(/&quot;/g, '"').replace(/&amp;/g, "&").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/\s+/g, " ").trim();

/** Title, description (meta, else the first lead paragraph) and dates of every demo, newest first. */
async function scan(): Promise<Page[]> {
  const pages: Page[] = [];
  for (const f of await readdir(demoDir, { withFileTypes: true })) {
    if (!f.isFile() || !f.name.endsWith(".html") || f.name === "index.html") continue;
    const path = join(demoDir, f.name);
    const [text, st] = [await Bun.file(path).text(), await stat(path)];
    const title = text.match(/<title>(.*?)<\/title>/s)?.[1];
    const meta = text.match(/<meta\s+name="description"\s+content="([^"]*)"/i)?.[1];
    const lead = text.match(/<p[^>]*class="[^"]*\b(?:lede|lead)\b[^"]*"[^>]*>(.*?)<\/p>/s)?.[1];
    let description = strip(meta ?? lead ?? "");
    if (description.length > 220) description = description.slice(0, 217).trimEnd() + "...";
    pages.push({
      href: `/demos/${f.name}`,
      name: basename(f.name, ".html"),
      title: strip(title ?? basename(f.name, ".html")),
      description,
      created: Math.round(st.birthtimeMs || st.mtimeMs),
      modified: Math.round(st.mtimeMs),
      size: st.size,
    });
  }
  return pages.sort((a, b) => b.created - a.created);
}

/** Routes for demos added since the last look. Returns true when a new route was added. */
async function register(pages: Page[]): Promise<boolean> {
  let added = false;
  for (const p of pages) {
    if (registered.has(p.href)) continue;
    registered.add(p.href);
    routes[p.href] = (await import(join(demoDir, `${p.name}.html`))).default;
    added = true;
  }
  if (added && server) server.reload({ routes: routes as never, fetch: notFound });
  return added;
}

routes["/pages.json"] = async () => {
  const pages = await scan();
  await register(pages);
  return Response.json(pages, { headers: { "Cache-Control": "no-store" } });
};
routes["/icons/:file"] = async (req: Request & { params: { file: string } }) => {
  const name = req.params.file.replace(/\.svg$/, "");
  if (!/^[a-z0-9-]+$/.test(name)) return new Response("bad icon name", { status: 400 });
  let file = Bun.file(join(iconDir, `${ALIASES[name] ?? name}.svg`));
  // A missing icon shows as a dashed file, so a demo is never blocked on one.
  if (!(await file.exists())) file = Bun.file(join(iconDir, "file-dashed.svg"));
  return new Response(file, { headers: { "Content-Type": "image/svg+xml" } });
};

// A demo file added while the server runs: register its route, then ask the browser to retry.
async function notFound(req: Request): Promise<Response> {
  const path = new URL(req.url).pathname;
  if (/^\/demos\/[\w.-]+\.html$/.test(path) && !registered.has(path) && (await register(await scan()))) {
    return Response.redirect(req.url, 302);
  }
  return new Response("Not found", { status: 404 });
}

let server: ReturnType<typeof Bun.serve> | undefined;
server = Bun.serve({
  hostname: "localhost",
  port,
  development: true,
  routes: routes as never,
  fetch: notFound,
});
await register(await scan());
console.log(`Design demos: ${new URL("/demos/", server.url)}  (template: ${new URL("/template.html", server.url)})`);
