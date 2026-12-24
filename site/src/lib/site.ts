// What every part of the site shares: links and where its files are.

const base = import.meta.env.BASE_URL.replace(/\/?$/, "/");

/** The address of a file in public/, under the site's base path. */
export const asset = (path: string) => `${base}${path}`;

/** The address of a page ("changelog") or of a section of the home page ("#speed"). */
export const page = (path: string) => `${base}${path}`;

export const repo = "https://github.com/denizguzel/tenon";

/** Classes of a secondary (outlined) button. */
export const secondary =
  "inline-flex h-12 items-center justify-center max-sm:w-full gap-2.5 border border-border bg-background px-6 font-semibold transition-colors hover:bg-muted";
