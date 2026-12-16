// One import for a demo page: <script type="module" src="../kit/demo.ts"></script>
import "./theme.ts";
import "./icon.ts";
import "./controls.ts";
import "./nav.ts";

const addBar = () => {
  if (document.body.dataset.nav !== "off" && !document.querySelector("demo-nav")) document.body.append(document.createElement("demo-nav"));
};
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", addBar);
else addBar();
