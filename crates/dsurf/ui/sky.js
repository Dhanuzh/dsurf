/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * The start page sky: a picture printed as an ordered halftone screen at
 * the screen's own pixels, solid above and dissolving into the page below
 * the horizon. Adapted from Zephium (https://github.com/zephium-browser/
 * Zephium, MPL-2.0): frame/src/shared/sky/{dither,place,picture}.ts. The
 * pictures sky-day.avif and sky-night.avif come from the same project. */
"use strict";

(function () {
  // How a scene is printed: each dot keeps the picture's colour, its light
  // screened between steps that rise by `ratio`, from the page's `paper` up.
  const INKS = {
    day: { paper: [241, 241, 243], ratio: 1.12, hold: 0.45, still: [104, 168, 238] },
    night: { paper: [26, 26, 29], ratio: 1.28, hold: 0, still: [10, 30, 54] },
  };
  // Both skies are one place at two hours, framed alike.
  const PICTURE = { width: 1586, height: 992, horizon: 0.72 };

  const lightOf = (r, g, b) => Math.max(1 / 255, (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255);
  const dotSize = (density) => Math.max(2, Math.round(1.5 * density));

  const BAYER = (() => {
    let m = [[0]];
    while (m.length < 8) {
      const n = m.length;
      const next = Array.from({ length: n * 2 }, () => new Array(n * 2).fill(0));
      for (let y = 0; y < n; y++)
        for (let x = 0; x < n; x++) {
          const v = m[y][x] * 4;
          next[y][x] = v; next[y][x + n] = v + 2; next[y + n][x] = v + 3; next[y + n][x + n] = v + 1;
        }
      m = next;
    }
    return Float32Array.from(m.flat(), (v) => (v + 0.5) / 64);
  })();

  // The picture across the page, from above its top, its horizon on the page's.
  function placeSky(width, horizon) {
    const s = Math.max(width / PICTURE.width, horizon / (PICTURE.horizon * PICTURE.height));
    const w = PICTURE.width * s, h = PICTURE.height * s;
    return { x: (width - w) / 2, y: horizon - PICTURE.horizon * h, w, h };
  }

  const pictures = {};
  function loadPicture(scene) {
    if (pictures[scene]) return pictures[scene];
    pictures[scene] = (async () => {
      const im = new Image();
      im.src = `sky-${scene}.avif`;
      await im.decode();
      const c = document.createElement("canvas");
      c.width = im.naturalWidth; c.height = im.naturalHeight;
      const ctx = c.getContext("2d", { willReadFrequently: true });
      ctx.drawImage(im, 0, 0);
      const rgba = ctx.getImageData(0, 0, c.width, c.height).data;
      const data = new Uint8Array(c.width * c.height * 3);
      for (let i = 0, p = 0; p < data.length; i += 4, p += 3) { data[p] = rgba[i]; data[p + 1] = rgba[i + 1]; data[p + 2] = rgba[i + 2]; }
      return { data, width: c.width, height: c.height };
    })();
    pictures[scene].catch(() => { delete pictures[scene]; });
    return pictures[scene];
  }

  function printSky(out, picture, ink, f) {
    const { columns, rows, dot, density, sky, horizon, quiet } = f;
    const { data, width, height } = picture;
    const { paper, ratio, hold, still } = ink;
    const held = quiet && hold > 0 ? quiet : null;
    const floor = lightOf(paper[0], paper[1], paper[2]);
    const rise = Math.log(ratio);
    const step = dot / density;
    const toX = width / sky.w, toY = height / sky.h;
    const horizonRow = horizon / step;
    const fade = Math.max(1, rows - horizonRow);
    const rgb = [0, 0, 0];
    for (let row = 0; row < rows; row++) {
      const y = ((row + 0.5) * step - sky.y) * toY - 0.5;
      const y0 = Math.min(height - 1, Math.max(0, Math.floor(y)));
      const y1 = Math.min(height - 1, y0 + 1);
      const fy = Math.min(1, Math.max(0, y - y0));
      const below = Math.min(1, Math.max(0, (row - horizonRow) / fade) * 1.15);
      const dy = held ? ((row + 0.5) * step - held.y) / held.ry : 0;
      for (let col = 0; col < columns; col++) {
        const x = ((col + 0.5) * step - sky.x) * toX - 0.5;
        const x0 = Math.min(width - 1, Math.max(0, Math.floor(x)));
        const x1 = Math.min(width - 1, x0 + 1);
        const fx = Math.min(1, Math.max(0, x - x0));
        let give = 0;
        if (held) {
          const dx = ((col + 0.5) * step - held.x) / held.rx;
          const near = 1 - dx * dx - dy * dy;
          if (near > 0) give = hold * near * near * (3 - 2 * near);
        }
        for (let c = 0; c < 3; c++) {
          const top = data[(y0 * width + x0) * 3 + c] * (1 - fx) + data[(y0 * width + x1) * 3 + c] * fx;
          const bot = data[(y1 * width + x0) * 3 + c] * (1 - fx) + data[(y1 * width + x1) * 3 + c] * fx;
          let v = top * (1 - fy) + bot * fy;
          v += (still[c] - v) * give;
          rgb[c] = v + (paper[c] - v) * below;
        }
        const light = lightOf(rgb[0], rgb[1], rgb[2]);
        const level = Math.log(light / floor) / rise;
        const base = Math.floor(level);
        const t = BAYER[((row & 7) << 3) | (col & 7)];
        const scale = (Math.exp((base + (level - base > t ? 1 : 0)) * rise) * floor) / light;
        const at = (row * columns + col) * 4;
        out[at] = rgb[0] * scale; out[at + 1] = rgb[1] * scale; out[at + 2] = rgb[2] * scale; out[at + 3] = 255;
      }
    }
  }

  // Draws the sky for `scene` into `canvas`, sized to its parent. `quiet`
  // is where the page's type stands (the day sky is held calmer there).
  async function draw(canvas, scene, quiet) {
    const host = canvas.parentElement;
    // Cover the whole viewport even while a scrollbar is being taken away.
    const width = Math.max(host.clientWidth, window.innerWidth), height = Math.max(host.clientHeight, window.innerHeight);
    if (!width || !height) return;
    const density = window.devicePixelRatio || 1;
    const dot = dotSize(density);
    const columns = Math.ceil((width * density) / dot), rows = Math.ceil((height * density) / dot);
    const horizon = Math.round(height * (height < 600 ? 0.62 : 0.6));
    const picture = await loadPicture(scene);
    const img = new ImageData(columns, rows);
    printSky(img.data, picture, INKS[scene], { columns, rows, dot, density, sky: placeSky(width, horizon), horizon, quiet });
    canvas.width = columns; canvas.height = rows;
    canvas.style.width = (columns * dot) / density + "px";
    canvas.style.height = (rows * dot) / density + "px";
    canvas.getContext("2d").putImageData(img, 0, 0);
  }

  window.dsurfSky = { draw, INKS };
})();
