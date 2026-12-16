// Small helpers for the interactions demos keep needing.

/** Pick one of several elements (the A/B/C picker, the state stepper): marks it `.on` and reports its value. */
export function choice(box: Element, item: string, onChange: (value: string, el: HTMLElement) => void): void {
  box.addEventListener("click", (e) => {
    const el = (e.target as Element).closest<HTMLElement>(item);
    if (!el || !box.contains(el)) return;
    for (const other of box.querySelectorAll(item)) other.classList.toggle("on", other === el);
    onChange(el.dataset.value ?? el.textContent?.trim() ?? "", el);
  });
}

/** For inline scripts, which Bun does not bundle: `tn.choice(...)`. */
(globalThis as unknown as { tn: unknown }).tn = { choice };

// Switches toggle and segmented controls pick, on every page that loads the kit.
document.addEventListener("click", (e) => {
  const target = e.target as Element;
  target.closest(".switch")?.classList.toggle("on");
  const seg = target.closest(".seg > *");
  if (seg) for (const x of seg.parentElement!.children) x.classList.toggle("on", x === seg);
});
