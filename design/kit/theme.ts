// Light/Dark for a demo page: the choice is kept in localStorage and written to <html>
// as classes (`dark` always, plus `light` for Light), which kit/tokens.css reads.
const KEY = "tenon-demo-theme";
const root = document.documentElement;

export function isLight(): boolean {
  return root.classList.contains("light");
}

export function setLight(light: boolean): void {
  root.classList.toggle("light", light);
  localStorage.setItem(KEY, light ? "light" : "dark");
  document.dispatchEvent(new CustomEvent("tn-theme", { detail: { light } }));
}

root.classList.add("dark");
root.classList.toggle("light", localStorage.getItem(KEY) === "light");
