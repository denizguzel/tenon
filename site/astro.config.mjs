// The website for Tenon, published to GitHub Pages by .github/workflows/pages.yml.
import { defineConfig } from "astro/config";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
  site: "https://denizguzel.github.io",
  base: "/tenon",
  vite: { plugins: [tailwindcss()] },
});
