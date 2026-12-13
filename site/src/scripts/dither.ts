// The dithered textures behind the hero and the closing section: a slow field of waves,
// reduced to one color with an ordered (Bayer 8x8) dither and drawn as big square pixels.
// <canvas data-dither="hero|cta"> takes the size of its parent; the color is its CSS
// `color`. It stands still for visitors who prefer reduced motion and while off screen.

const BAYER = [
  0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60,
  28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47,
  7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
].map((value) => (value + 0.5) / 64);

const PIXEL = 4; // CSS pixels per dither pixel
const FRAME_MS = 90;

type Field = (x: number, y: number, time: number) => number;

// How much ink at (x, y), both 0..1 across the canvas, at `time` seconds.
const FIELDS: Record<string, Field> = {
  // Ink gathers at the two sides and thins out to nothing behind the text in the middle,
  // with slow waves moving through it.
  hero: (x, y, time) => {
    const edge = Math.abs(x - 0.5) * 2;
    const waves =
      Math.sin(y * 9 + time * 0.35 + Math.sin(x * 6 - time * 0.2) * 1.6) * 0.5 +
      Math.sin((x - y) * 7 - time * 0.25) * 0.5;
    const sides = Math.pow(Math.max(0, (edge - 0.52) / 0.48), 1.5);
    return sides * (0.62 - y * 0.3) * (0.8 + waves * 0.35);
  },
  // Rising from the bottom edge.
  cta: (x, y, time) => {
    const waves = Math.sin(x * 9 + time * 0.4 + Math.sin(y * 6 + time * 0.3) * 1.4);
    const rise = Math.pow(Math.max(0, (y - 0.74) / 0.26), 1.3);
    return rise * (0.7 + waves * 0.3);
  },
};

function start(canvas: HTMLCanvasElement) {
  const context = canvas.getContext("2d");
  const field = FIELDS[canvas.dataset.dither ?? ""];
  if (!context || !field) return;
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  let color = [0, 0, 0];
  let visible = true;
  let last = 0;

  const readColor = () => {
    const match = getComputedStyle(canvas).color.match(/[\d.]+/g);
    if (match) color = match.slice(0, 3).map(Number);
  };

  const draw = (time: number) => {
    const width = canvas.width;
    const height = canvas.height;
    if (!width || !height) return;
    const image = context.createImageData(width, height);
    const data = image.data;
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        if (field(x / width, y / height, time) > BAYER[(y & 7) * 8 + (x & 7)]) {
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

  const resize = () => {
    canvas.width = Math.ceil(canvas.clientWidth / PIXEL);
    canvas.height = Math.ceil(canvas.clientHeight / PIXEL);
    draw(last / 1000);
  };

  const tick = (now: number) => {
    if (visible && now - last >= FRAME_MS) {
      last = now;
      draw(now / 1000);
    }
    requestAnimationFrame(tick);
  };

  readColor();
  resize();
  new ResizeObserver(resize).observe(canvas);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
    readColor();
    draw(last / 1000);
  });
  if (!still) {
    new IntersectionObserver(([entry]) => (visible = entry.isIntersecting)).observe(canvas);
    requestAnimationFrame(tick);
  }
}

document.querySelectorAll<HTMLCanvasElement>("canvas[data-dither]").forEach(start);
