// Sitemap generated at build time from the site's static pages and latest release date.
import type { APIRoute } from "astro";
import { releases } from "../lib/changelog";
import { page } from "../lib/site";

export const GET: APIRoute = ({ site }) => {
  const origin = site ?? new URL("https://handcut-sh.github.io");
  const lastmod = releases()[0]?.date;
  const urls = ["", "changelog/"].map((path) => {
    const loc = new URL(page(path), origin).toString();
    const lastmodTag = lastmod ? `\n    <lastmod>${lastmod}</lastmod>` : "";
    return `  <url>\n    <loc>${loc}</loc>${lastmodTag}\n  </url>`;
  });

  const xml = `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join("\n")}\n</urlset>\n`;
  return new Response(xml, {
    headers: { "Content-Type": "application/xml; charset=utf-8" },
  });
};
