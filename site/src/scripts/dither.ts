// The dithered drawings of the site, in one color through an ordered (Bayer 8x8) dither:
//
// - `mark`, beside the hero's text: Tenon's mark, the two pieces of a joint, shaded by a
//   light that follows the pointer and circles slowly when there is none.
// - `edge`, at the bottom of the closing section: a solid field that dissolves upward.
//
// <canvas data-dither="mark|edge"> takes the size of its parent; the color is its CSS
// `color`. Everything stands still for visitors who prefer reduced motion, and the loop
// sleeps while the canvas is off screen.

const BAYER = [
  0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36,
  14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41,
  51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23,
  61, 29, 53, 21,
].map((value) => (value + 0.5) / 64);

const PIXEL = 4; // CSS pixels per dither pixel
const FRAME_MS = 40; // frame interval

// The pointer in cells of the canvas; `near` is false when it is away from the canvas.
type Pointer = { x: number; y: number; near: boolean };

// One drawing: told the canvas size (in cells), then per frame the time and the pointer,
// then asked how much ink (0..1) each cell takes.
type Scene = {
  resize: (width: number, height: number, canvas: HTMLCanvasElement) => void;
  frame: (seconds: number, pointer: Pointer, still: boolean) => void;
  ink: (x: number, y: number) => number;
};

// Distance to a rounded square around (cx, cy); negative inside.
const roundedSquare = (
  x: number,
  y: number,
  cx: number,
  cy: number,
  half: number,
  radius: number,
) => {
  const qx = Math.abs(x - cx) - (half - radius);
  const qy = Math.abs(y - cy) - (half - radius);
  const outside = Math.hypot(Math.max(qx, 0), Math.max(qy, 0));
  return outside + Math.min(Math.max(qx, qy), 0) - radius;
};

function mark(): Scene {
  const FOLLOW = 0.12; // how fast the light follows the pointer, per frame
  const GAP = 2; // cells left empty around the piece in front, and around the tile
  let size = 0; // the mark's side, in cells
  let left = 0;
  let top = 0;
  const light = { x: 0, y: 0, set: false };

  return {
    resize(width, height) {
      size = Math.min(width * 0.74, height * 0.74);
      left = (width - size) / 2;
      top = (height - size) / 2;
    },
    frame(seconds, pointer, still) {
      // With no pointer the light circles the upper left piece.
      let x = left + size * (0.34 + 0.3 * Math.cos(seconds * 0.4));
      let y = top + size * (0.34 + 0.3 * Math.sin(seconds * 0.4));
      if (pointer.near) ({ x, y } = pointer);
      if (still || !light.set) {
        light.x = left + size * 0.2;
        light.y = top + size * 0.2;
        light.set = true;
        if (still) return;
      }
      light.x += (x - light.x) * FOLLOW;
      light.y += (y - light.y) * FOLLOW;
    },
    ink(x, y) {
      const side = size * 0.62;
      const half = side / 2;
      const radius = side * 0.24;
      const far = roundedSquare(x, y, left + half, top + half, half, radius);
      const near = roundedSquare(
        x,
        y,
        left + size - half,
        top + size - half,
        half,
        radius,
      );
      const tile = roundedSquare(
        x,
        y,
        left + size / 2,
        top + size / 2,
        size * 0.075,
        size * 0.02,
      );
      const distance = Math.hypot(x - light.x, y - light.y) / size;
      const lit = Math.exp(-distance * distance * 2.2);
      if (tile <= 0) return 1;
      if (tile <= GAP) return 0;
      if (near <= 0) return 0.1 + 0.6 * lit;
      if (near <= GAP) return 0;
      if (far <= 0) return 0.3 + 0.7 * lit;
      // A faint glow on the page around the light.
      return 0.11 * Math.exp(-distance * distance * 9);
    },
  };
}

function edge(): Scene {
  const CURVE = 1.7; // above 1 keeps the upper part of the ramp sparse for longer
  const SWELL = 22; // CSS px the edge rolls up and down on its own
  const LIFT = 120; // CSS px the edge rises under the pointer
  const REACH = 240; // CSS px radius of the pointer's pull
  const FOLLOW = 0.16; // how fast the pull follows the pointer, per frame
  const FADE = 0.07; // how fast the pull changes strength, per frame
  let from = 0; // where the ramp starts (no ink) and where it is solid, in cells
  let to = 1;
  let swell = new Float32Array(0); // per column, in cells
  const pull = { x: 0, y: 0, strength: 0 };

  return {
    resize(width, height, canvas) {
      // The room below the section's content.
      const content = canvas.nextElementSibling as HTMLElement | null;
      from = content
        ? (content.offsetTop + content.offsetHeight + SWELL) / PIXEL
        : height * 0.5;
      to = Math.max(height * 1.02, from + 1);
      swell = new Float32Array(width);
    },
    frame(seconds, pointer) {
      if (pointer.near) {
        // Jump there when the pull had let go, so it does not sweep across the page.
        const rate = pull.strength < 0.02 ? 1 : FOLLOW;
        pull.x += (pointer.x - pull.x) * rate;
        pull.y += (pointer.y - pull.y) * rate;
      }
      pull.strength += ((pointer.near ? 1 : 0) - pull.strength) * FADE;
      // Two slow waves of different lengths, so the edge never repeats itself visibly.
      for (let x = 0; x < swell.length; x++) {
        swell[x] =
          (SWELL / PIXEL) *
          (0.62 * Math.sin(x * 0.021 + seconds * 0.35) +
            0.38 * Math.sin(x * 0.057 - seconds * 0.23 + 2));
      }
    },
    ink(x, y) {
      const reach = (REACH / PIXEL) ** 2;
      const raised =
        (LIFT / PIXEL) *
        pull.strength *
        Math.exp(-((x - pull.x) ** 2 + (y - pull.y) ** 2) / reach);
      const depth = (y + swell[x] + raised - from) / (to - from);
      if (depth <= 0) return 0;
      return depth >= 1 ? 1 : depth ** CURVE;
    },
  };
}

const SCENES: Record<string, () => Scene> = { mark, edge };

function start(canvas: HTMLCanvasElement) {
  const context = canvas.getContext("2d");
  const scene = SCENES[canvas.dataset.dither ?? ""]?.();
  if (!context || !scene) return;
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const client = { x: 0, y: 0, inside: false }; // the pointer in client pixels
  let color = [0, 0, 0];
  let visible = true;
  let last = 0;

  const readColor = () => {
    const match = getComputedStyle(canvas).color.match(/[\d.]+/g);
    if (match) color = match.slice(0, 3).map(Number);
  };

  const draw = () => {
    const width = canvas.width;
    const height = canvas.height;
    if (!width || !height) return;
    const image = context.createImageData(width, height);
    const data = image.data;
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        if (scene.ink(x, y) > BAYER[(y & 7) * 8 + (x & 7)]) {
          const at = (y * width + x) * 4;
          data[at] = color[0];
          data[at + 1] = color[1];
          data[at + 2] = color[2];
          data[at + 3] = 255;
        }
      }
    }
    context.putImageData(image, 0, 0);
  };

  const frame = (seconds: number) => {
    const box = canvas.getBoundingClientRect();
    const margin = box.height * 0.6;
    scene.frame(
      seconds,
      {
        x: (client.x - box.left) / PIXEL,
        y: (client.y - box.top) / PIXEL,
        near:
          client.inside &&
          client.y > box.top - margin &&
          client.y < box.bottom + margin,
      },
      still,
    );
    draw();
  };

  const resize = () => {
    canvas.width = Math.ceil(canvas.clientWidth / PIXEL);
    canvas.height = Math.ceil(canvas.clientHeight / PIXEL);
    scene.resize(canvas.width, canvas.height, canvas);
    frame(last / 1000);
  };

  const tick = (now: number) => {
    requestAnimationFrame(tick);
    if (!visible || now - last < FRAME_MS) return;
    last = now;
    frame(now / 1000);
  };

  readColor();
  resize();
  new ResizeObserver(resize).observe(canvas);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
    readColor();
    draw();
  });
  if (!still) {
    new IntersectionObserver(
      ([entry]) => (visible = entry.isIntersecting),
    ).observe(canvas);
    // The canvas sits under the content and takes no pointer events, so listen on the page.
    window.addEventListener(
      "pointermove",
      (event) => {
        if (event.pointerType === "touch") return;
        client.x = event.clientX;
        client.y = event.clientY;
        client.inside = true;
      },
      { passive: true },
    );
    document.documentElement.addEventListener(
      "pointerleave",
      () => (client.inside = false),
    );
    window.addEventListener("blur", () => (client.inside = false));
    requestAnimationFrame(tick);
  }
}

document
  .querySelectorAll<HTMLCanvasElement>("canvas[data-dither]")
  .forEach(start);
