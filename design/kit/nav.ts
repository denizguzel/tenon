// <demo-nav>: a small pill in the corner of a demo page: previous/next demo, a searchable
// list of all demos, and the Light/Dark toggle. It collapses to a dot (kept in localStorage).
//   [ or Alt+Left / ] or Alt+Right   previous / next demo (list order, newest first)
//   / or Ctrl+K                      open the list (type to filter, arrows, Enter, Esc)
import { formatDate, loadPages, matches, type Page } from "./pages.ts";
import { isLight, setLight } from "./theme.ts";

const HIDDEN = "tenon-demo-nav-hidden";
const typing = (t: EventTarget | null) => t instanceof HTMLElement && t.closest("input, textarea, select, [contenteditable]") !== null;

class DemoNav extends HTMLElement {
  private pages: Page[] = [];
  private shown: Page[] = [];
  private active = 0;
  private list!: HTMLElement;
  private search!: HTMLInputElement;
  private pop!: HTMLElement;

  async connectedCallback() {
    this.pages = await loadPages();
    this.render();
    document.addEventListener("keydown", (e) => this.keys(e));
    document.addEventListener("click", (e) => { if (!this.contains(e.target as Node)) this.close(); });
  }

  private get index() {
    return this.pages.findIndex((p) => p.href === location.pathname);
  }

  private go(delta: number) {
    const i = this.index;
    const next = this.pages[i + delta];
    if (next) location.href = next.href;
  }

  private render() {
    const i = this.index;
    const hidden = localStorage.getItem(HIDDEN) === "1";
    this.classList.toggle("collapsed", hidden);
    this.innerHTML = `
      <div class="popover" hidden>
        <input class="input" type="search" placeholder="Filter demos" aria-label="Filter demos">
        <ul role="listbox"></ul>
      </div>
      <div class="pill">
        <button data-act="prev" title="Previous demo ([)" ${i <= 0 ? "disabled" : ""}><tn-icon name="caret-left"></tn-icon></button>
        <span class="count">${i < 0 ? "–" : i + 1}/${this.pages.length}</span>
        <button data-act="next" title="Next demo (])" ${i < 0 || i >= this.pages.length - 1 ? "disabled" : ""}><tn-icon name="caret-right"></tn-icon></button>
        <button data-act="list" title="All demos (/)"><tn-icon name="list"></tn-icon></button>
        <button data-act="theme" title="Light / Dark"><tn-icon name="circle-half"></tn-icon></button>
        <button data-act="hide" title="Hide"><tn-icon name="minus"></tn-icon></button>
      </div>
      <button class="dot" data-act="show" title="Show the demo navigator" aria-label="Show the demo navigator"></button>`;
    this.pop = this.querySelector(".popover")!;
    this.search = this.querySelector("input")!;
    this.list = this.querySelector("ul")!;
    this.querySelector(".pill")!.addEventListener("click", (e) => this.act(e));
    this.querySelector(".dot")!.addEventListener("click", (e) => this.act(e));
    this.search.addEventListener("input", () => this.fill());
    this.list.addEventListener("click", (e) => {
      const li = (e.target as Element).closest("li");
      if (li?.dataset.href) location.href = li.dataset.href;
    });
  }

  private act(e: Event) {
    const act = (e.target as Element).closest<HTMLElement>("[data-act]")?.dataset.act;
    if (act === "prev") this.go(-1);
    else if (act === "next") this.go(1);
    else if (act === "list") this.open();
    else if (act === "theme") setLight(!isLight());
    else if (act === "hide" || act === "show") {
      localStorage.setItem(HIDDEN, act === "hide" ? "1" : "0");
      this.classList.toggle("collapsed", act === "hide");
      this.close();
    }
  }

  private open() {
    this.classList.remove("collapsed");
    this.pop.hidden = false;
    this.search.value = "";
    this.fill();
    this.search.focus();
  }

  private close() {
    this.pop.hidden = true;
  }

  private fill() {
    this.shown = this.pages.filter((p) => matches(p, this.search.value));
    this.active = Math.max(0, Math.min(this.active, this.shown.length - 1));
    this.list.replaceChildren(
      ...this.shown.map((p, n) => {
        const li = document.createElement("li");
        li.dataset.href = p.href;
        li.setAttribute("role", "option");
        li.classList.toggle("on", n === this.active);
        if (p.href === location.pathname) li.setAttribute("aria-current", "page");
        const title = document.createElement("span");
        title.textContent = p.title;
        const date = document.createElement("small");
        date.textContent = formatDate(p.created);
        li.append(title, date);
        return li;
      }),
    );
    if (!this.shown.length) this.list.innerHTML = `<li class="empty">No demos match</li>`;
  }

  private keys(e: KeyboardEvent) {
    if (!this.pop.hidden) {
      if (e.key === "Escape") { this.close(); e.preventDefault(); }
      else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        this.active = (this.active + (e.key === "ArrowDown" ? 1 : -1) + this.shown.length) % Math.max(1, this.shown.length);
        this.fill();
        this.list.children[this.active]?.scrollIntoView({ block: "nearest" });
        e.preventDefault();
      } else if (e.key === "Enter" && this.shown[this.active]) location.href = this.shown[this.active].href;
      return;
    }
    if (typing(e.target) || e.metaKey) return;
    if ((e.ctrlKey && e.key === "k") || (!e.ctrlKey && !e.altKey && e.key === "/")) { this.open(); e.preventDefault(); }
    else if (!e.ctrlKey && (e.key === "[" || (e.altKey && e.key === "ArrowLeft"))) this.go(-1);
    else if (!e.ctrlKey && (e.key === "]" || (e.altKey && e.key === "ArrowRight"))) this.go(1);
  }
}
customElements.define("demo-nav", DemoNav);
