# Design demos

Throwaway HTML pages that look like Tenon, used to settle an open UI decision before any Rust is written: write a few directions (A/B/C) as one page, serve it, look at it in the browser, pick one. Needs [Bun](https://bun.sh) (no other dependencies, nothing to install).

```sh
cd design && bun run dev     # or: bun --cwd design run dev
# open http://localhost:8765/demos/   (TENON_DESIGN_PORT or `bun server.ts 8766` for another port)
cp template.html demos/my-idea.html  # fix the paths (./kit/ becomes ../kit/), then set its <title> and <meta name="description">
```

- `server.ts` is the server (`Bun.serve` on `localhost` only, with hot reload). Pages are Bun HTML imports, so their TypeScript and CSS are bundled and reload as you edit. It serves `/template.html`, every `demos/*.html` (a new file is picked up on the next load of the index or any page, no restart; a deleted one just leaves the list), `/pages.json` (title, description, dates and size per demo, newest first) and `/icons/<name>.svg`, the app's own Phosphor icons from `crates/tenon-kit/assets/icons` (a name the app does not ship shows a dashed file, with a few aliases such as `gear-six` to `gear`).
- `kit/` is the shared scaffold, in git:
  - `tokens.css` is **generated** from `crates/tenon-kit/themes/tenon.json` by `kit/tokens.ts` (`bun run tokens`; `bun run check` fails when it is stale). Colors are `light-dark()` pairs, so the page follows the system, or the `light`/`dark` class `theme.ts` sets. Do not edit it by hand.
  - `app.css` has the app-looking pieces (window frame, title bar, tabs, toolbar, rail, sidebar rows, buttons, chips, fields, switch, setting cards, menus, picker and stepper) in cascade layers (`tokens`, `base`, `components`, `utilities`). A demo's own `<style>` is unlayered and so wins.
  - `demo.ts` is the one import for a page: `<script type="module" src="../kit/demo.ts">`. It loads `theme.ts` (Light/Dark in `localStorage`), `icon.ts` (`<tn-icon name="sparkle">` inlines the SVG; older `<i class="ph ph-sparkle">` keep working through a mask), `controls.ts` (clickable `.switch` and `.seg`, `choice()` for the A/B/C picker and state stepper, also as `tn.choice` for inline scripts) and `nav.ts` (`<demo-nav>`, the small corner pill: previous/next demo, a searchable list, the Light/Dark toggle, collapsible to a dot; keys `[` `]` or Alt+Left/Right, `/` or Ctrl+K, Esc). `pages.ts` is the shared list from `/pages.json`; `index.ts` draws the start page.
- `template.html` is the starter: a mini window with toolbar, rail and sidebar, a direction picker and a state stepper.
- `demos/` holds the actual demos. **Git ignores it**: they are throwaway, delete them when the decision is made (what was decided goes to `docs/DESIGN.md`).

Rules: take colors from the variables (`var(--primary)`), never hard-code them, so Light and Dark both work. Demos are mock-ups: no real data, no personal names, nothing from other products. Icons come from the vendored set, so pages need no network except for what a demo loads itself (some older ones use the Tailwind CDN).
