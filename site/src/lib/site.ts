// What every part of the site shares: links and where its files are.
import { createSiteHelpers, secondaryButton } from "@handcut/site-kit/lib/site";

export const { asset, page } = createSiteHelpers(import.meta.env.BASE_URL);

export const repoSlug = "handcut-sh/tenon";
export const repo = `https://github.com/${repoSlug}`;
export const secondary = secondaryButton;
