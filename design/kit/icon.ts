// Icons from the app's own Phosphor set, served at /icons/<name>.svg.
//   <tn-icon name="sparkle"></tn-icon>   inlines the SVG (currentColor)
//   <i class="ph ph-sparkle"></i>        older demos: masked with the same SVG
const cache = new Map<string, Promise<string>>();

function load(name: string): Promise<string> {
  let svg = cache.get(name);
  if (!svg) {
    svg = fetch(`/icons/${name}.svg`).then((r) => r.text());
    cache.set(name, svg);
  }
  return svg;
}

class TnIcon extends HTMLElement {
  static observedAttributes = ["name"];
  connectedCallback() { void this.render(); }
  attributeChangedCallback() { if (this.isConnected) void this.render(); }
  private async render() {
    const name = this.getAttribute("name");
    if (name) this.innerHTML = await load(name);
  }
}
customElements.define("tn-icon", TnIcon);

/** Gives every `<i class="ph ph-NAME">` its mask. */
function shim(root: ParentNode) {
  for (const el of root.querySelectorAll<HTMLElement>("i.ph")) {
    const name = [...el.classList].find((c) => c.startsWith("ph-"))?.slice(3);
    if (name && el.dataset.ph !== name) {
      el.dataset.ph = name;
      el.style.setProperty("--ph", `url(/icons/${name}.svg)`);
    }
  }
}
shim(document);
new MutationObserver(() => shim(document)).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ["class"] });
