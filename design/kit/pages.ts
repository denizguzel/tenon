// The list of demos from the server (/pages.json), newest first, and how to show a date.
export interface Page {
  href: string;
  name: string;
  title: string;
  description: string;
  created: number;
  modified: number;
  size: number;
}

export async function loadPages(): Promise<Page[]> {
  return fetch("/pages.json").then((r) => r.json()).catch(() => []);
}

/** "today 02:35", "yesterday", "12 Dec" (with the year when it is not this one). */
export function formatDate(ms: number, now = new Date()): string {
  const d = new Date(ms);
  const day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((day(now) - day(d)) / 86_400_000);
  if (diff === 0) return `today ${d.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" })}`;
  if (diff === 1) return "yesterday";
  const opts: Intl.DateTimeFormatOptions = { day: "numeric", month: "short" };
  if (d.getFullYear() !== now.getFullYear()) opts.year = "numeric";
  return d.toLocaleDateString("en-GB", opts);
}

/** Lower-case match of every word of `query` in the page's title, name or description. */
export function matches(page: Page, query: string): boolean {
  const hay = `${page.title} ${page.name} ${page.description}`.toLowerCase();
  return query.toLowerCase().split(/\s+/).filter(Boolean).every((w) => hay.includes(w));
}
