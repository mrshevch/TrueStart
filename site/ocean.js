// Moves where style.css shows the button; elsewhere it stands, but bubbles pop
// Lengths: units of a picture of 1920 x 1000 from the window's corner; U: one in px
const { sin, cos, abs, min, max, sign, hypot, random, PI } = Math;
const $ = (s) => document.querySelector(s), root = document.documentElement, intro = $(".intro"), still = $(".still");
const clamp = (x, lo, hi) => min(hi, max(lo, x)), mix = (a, b, t) => a + (b - a) * clamp(t, 0, 1), rnd = (a, b) => mix(a, b, random());

const art = await (await fetch(new URL("fish.svg", import.meta.url))).text(), [defs] = art.match(/<defs>.*<\/defs>/s);
const picture = async (box, body, zoom) => {
  const img = new Image(), [, , w, h] = box.split(" ");
  img.src = "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}" width="${w * zoom}" height="${h * zoom}">${body}</svg>`);
  await img.decode();
  return createImageBitmap(img);
};
const FISH = ["-44 -36 92 70", defs + '<use href="#a" transform="scale(-1 1)"/>'];
const [bigArt, smallArt, bubbleArt, sheet] = await Promise.all([picture(...FISH, 8), picture(...FISH, 2), picture("-11 -11 22 22", defs + '<use href="#b"/>', 6), picture("0 0 900 1000", art, 2)]);
const [back, sea] = ["water", "life"].map((name) => {
  const canvas = document.createElement("canvas");
  canvas.className = "sea " + name; canvas.ariaHidden = "true";
  return canvas.getContext("2d");
});

let t = 0, W = 1920, H = 1000, U, X0, Y0, scale, bar, text, column, room, high, low;
const drops = []; // small bubbles
const guide = { x: 1510, dir: -1 }, mouse = { rest: 9 }, fish = { yaw: PI, dir: -1, vy: 0, pitch: 0, bend: 0, wait: 0, hold: 0, fear: 0 };
const school = [[-138, -15, .52], [-82, -45], [-5, -25, .52], [-60, 7], [10, 27], [68, -8], [87, 50, .52], [140, 14]].map(([dx, dy, size = .4], i) => ({ ...fish, x: 1510 + dx, y: 115 + dy, dx, dy, size, phase: i }));
const big = { ...fish, x: 1450, y: 743, size: 1.6, phase: 0, breath: 4 };
const measure = () => {
  const old = [W, H], range = document.createRange();
  U = max(innerWidth / 1920, innerHeight / 1000); scale = devicePixelRatio * U;
  W = root.clientWidth / U; H = innerHeight / U; X0 = innerWidth / 2 / U - 960; Y0 = H / 2 - 500;
  bar = H - $(".taskbar").offsetHeight / U;
  const lines = [...intro.children].flatMap((el) => { range.selectNodeContents(el); return [...range.getClientRects()]; });
  const edge = (find, side, y) => find(...lines.map((line) => line[side] + y)) / U;
  text = { l: edge(min, "left", 0), r: edge(max, "right", 12), t: edge(min, "top", scrollY - 12), b: edge(max, "bottom", scrollY + 12) };
  column = max(text.r + 10, X0 + 1500); room = min(W - 10 - column, 330);
  // Where they begin: at the text if they fit there, or beside it; 0: no room
  high = text.t > 100 ? text.l : text.r; if (W - high < 486 || H < 500) high = 0;
  const gap = bar - text.b; big.size = gap > 100 ? min(1.6, gap / 90) : 1.6;
  low = gap > 100 ? text.l : text.r; if (W - low < 426) low = 0;
  for (const f of [...school, big, guide, ...drops]) { f.x *= W / old[0]; f.y *= H / old[1]; }
  for (const [{ canvas }, k] of [[back, .67 * U], [sea, scale]]) { canvas.width = W * k; canvas.height = H * k; }
  sea.imageSmoothingQuality = "high";
};

const shade = (fill, ...stops) => { while (stops[0]) fill.addColorStop(...stops.splice(0, 2).reverse()); return fill; };
const drawWater = () => {
  const g = back, k = U * .67;
  g.setTransform(k, 0, 0, k, X0 * k, Y0 * k);
  g.fillStyle = shade(g.createLinearGradient(0, 0, 0, 1000), "#0c7db6", 0, "#075089", .3, "#053465", .7, "#031d42", 1);
  g.fillRect(0, 0, 1920, 1000);
  g.save(); g.translate(1180 + 60 * sin(t / 5), -10); g.scale(1000, 300 + 24 * sin(t / 2.3));
  g.fillStyle = shade(g.createRadialGradient(0, 0, 0, 0, 0, 1), "#e6fdff", 0, "#8ff0fabf", .15, "#2fc0dc4c", .5, "#2fc0dc00", 1);
  g.fillRect(-1, -1, 2, 2); g.restore();
  g.fillStyle = shade(g.createLinearGradient(0, 0, 0, 1150), "#d5fbff66", 0, "#8fe9ff0f", .6, "#8fe9ff00", 1);
  [[790, 60, -354, .7], [960, 80, -192, .5], [1130, 60, 36, .25], [1285, 90, 224, .25], [1455, 70, 372, .4], [1600, 80, 548, .6]].forEach(([x, w, lean, light], i) => {
    const end = x + lean + 90 * sin(t * .42 + i * 1.9) + 45 * sin(t * .77 + i * 4.1);
    g.globalAlpha = light * (.62 + .38 * sin(t * (.55 + i * .07) + i * 2.4));
    g.beginPath(); g.moveTo(x - w / 2, -10); g.lineTo(x + w / 2, -10); g.lineTo(end + w * 1.5, 1140); g.lineTo(end - w * 1.5, 1140); g.fill();
  });
  g.globalAlpha = 1;
  const current = (y, tall, speed, size, ...colors) => {
    const edge = (x, turn) => y + size * (sin(x / 330 - t * speed) + .4 * sin(x / 170 - t * speed * 1.7 + turn)) - x * .05;
    g.fillStyle = shade(g.createLinearGradient(0, 0, 1920, 0), ...colors); g.beginPath();
    for (let x = 0; x <= 1920; x += 32) g.lineTo(x, edge(x, 0));
    for (let x = 1920; x >= 0; x -= 32) g.lineTo(x, edge(x, 1) + tall * (1 + .3 * sin(x / 400 + t * .3)));
    g.fill();
  };
  current(800, 110, .55, 62, "#22e0c01a", 0, "#2fe3c466", .55, "#8af25e59", 1);
  current(930, 80, .8, 34, "#36b8ff33", 0, "#3fd2ff66", .5, "#36b8ff1a", 1);
  [[300, 700, 26], [700, 940, 43], [830, 860, 60], [980, 900, 33], [1130, 960, 50], [1400, 900, 67], [1650, 950, 57], [1700, 560, 30], [1750, 330, 47]].forEach(([x, y, r], i) => {
    const dx = X0 + x, dy = Y0 + y; r += 24;
    if (dx + r > text.l && dx - r < text.r && dy + r > text.t && dy - r < text.b) return; // never behind the text
    r -= 24; x += 22 * sin(t * .3 + i); y += 16 * sin(t * .23 + i * 2);
    g.fillStyle = shade(g.createRadialGradient(x, y, 0, x, y, r), "#8ff0ff1a", 0, "#8ff0ff33", .85, "#8ff0ff00", 1);
    g.beginPath(); g.arc(x, y, r, 0, 7); g.fill();
  });
};

const bubbles = [3.2, .8, 1.5, .7, 1.9, 1.2, .7, 1, 1.2, .8, 2.4, 1.1, .7, 1.4].map((s, i) => ({ s, r: 11 * s, at: (i + .5) / 14, lane: i * .618 % 1, seed: i * 1.7 }));
const drawBubble = (x, y, r, wobble, alpha = 1) => {
  sea.globalAlpha = alpha; sea.setTransform(scale * (1 + wobble), 0, 0, scale * (1 - wobble), x * scale, y * scale);
  sea.drawImage(bubbleArt, -r, -r, 2 * r, 2 * r); sea.globalAlpha = 1;
};
const rise = (dt) => {
  held = room > 100 ? bubbles : [];
  for (const b of held) {
    b.at += dt * (38 + 16 * b.s ** .5) / 1100;
    if (b.at > 1) { b.at = 0; b.lane = random(); }
    b.x = column + b.r + 8 + b.lane * (room - 2 * b.r - 16) + 7 * sin(t * 2.1 + b.seed);
    b.y = H + b.r - b.at * (H + 2 * b.r);
    drawBubble(b.x, b.y, b.r, .05 * sin(t * 5 + b.seed));
  }
};
const drop = (x, y, vx, s, life) => drops.push({ x, y, vx, r: 11 * s, life, under: x < text.r, free: !goes() });
const drift = (moved, rest) => {
  for (const d of drops) {
    const dt = d.free ? rest : moved;
    d.life -= dt; d.y -= 60 * dt; d.x += d.vx * dt; d.vx *= 1 - 2 * dt;
    if (!d.under) d.x = clamp(d.x, text.r + d.r + 4, W - d.r - 4);
    const alpha = min(1, d.life * 2, d.under ? (d.y - d.r - text.b) / 20 : 1); // under the text they end
    if (alpha > 0) drawBubble(d.x + 4 * sin(t * 4 + d.y / 30), d.y, d.r, 0, alpha); else d.life = 0;
  }
  drops.splice(0, drops.length, ...drops.filter((d) => d.life > 0));
};

// Bubbles of fish.svg: x, y, scale. The last two are the big fish's
const drawn = [...art.matchAll(/#b" transform="translate\((\d+) (\d+)\)scale\(([.\d]+)/g)].map((b) => b.slice(1).map(Number)), popped = new Set();
const layers = [["main", "::before", 0, 300, []], ["main", "::after", 0, 0, drawn.slice(-2)], ["body", "::after", 680, 0, drawn.slice(0, -2)]];
let held; // can be popped now
const drawStill = () => {
  held = [];
  for (const [owner, pseudo, x0, y0, list] of layers) {
    const css = getComputedStyle($(owner), pseudo), [left, top, w, h] = ["left", "top", "width", "height"].map((side) => parseFloat(css[side]) / U);
    if (css.display === "none") continue;
    sea.save(); sea.setTransform(scale, 0, 0, scale, scale * (left - x0), scale * (top - y0));
    sea.beginPath(); sea.rect(x0, y0, w, h);
    for (const [x, y, s] of list) {
      if (popped.has(x)) { sea.moveTo(x, y); sea.arc(x, y, s * 10 + 1, 0, 7); }
      else held.push({ x: left + x - x0, y: top + y - y0, s, key: x });
    }
    sea.clip("evenodd"); sea.drawImage(sheet, 0, 0, 900, 1000); sea.restore();
  }
};

// Seen from a little above: strips, a wave runs down to the tail
const drawFish = (f, img, strips) => {
  const k = f.size * scale, step = 92 / strips, sw = img.width / strips, points = [];
  let x = 0, z = 0;
  for (let i = 0; i < strips; i++) {
    const s = (i + .5) / strips, a = f.yaw - f.bend * s * 1.1 + f.wag * (.05 + .95 * s * s) * sin(f.phase - s * 4.2);
    const wide = sign(cos(a)) * max(.2, abs(cos(a))); // never paper-thin
    points.push([x, z, wide, sin(a) * .2, i]);
    x -= wide * step; z -= sin(a) * step * .2;
  }
  const c = cos(f.pitch), n = sin(f.pitch) * (cos(f.yaw) < 0 ? -1 : 1);
  if (z > 0) points.reverse(); // the far end first
  for (const [px, pz, wide, slope, i] of points) {
    const ax = px - x * .42, ay = pz - z * .42;
    sea.setTransform(k * (c * wide - n * slope), k * (n * wide + c * slope), -k * n, k * c, scale * f.x + k * (c * ax - n * ay), scale * f.y + k * (n * ax + c * ay));
    const from = max(0, img.width - (i + 1.15) * sw), to = min(img.width, img.width - (i - .15) * sw), u = 92 / img.width; // overlapping hides seams
    sea.drawImage(img, from, 0, to - from, img.height, (from - img.width + i * sw) * u, -37, (to - from) * u, 70);
  }
};
const steer = (f, dt, want, speed, y, turn) => {
  f.hold -= dt; // one turn at a time
  if (want !== f.dir && f.hold <= 0 && (f.wait -= dt) <= 0) { f.dir = want; f.hold = .6; f.wait = rnd(0, .35); }
  const left = (f.dir > 0 ? 0 : PI) - f.yaw, turned = sign(left) * min(abs(left), turn * dt * (.35 + .9 * min(1, abs(left))));
  f.yaw += turned;
  f.bend += (clamp(turned / (dt || 1) * .42, -1.3, 1.3) - f.bend) * min(1, dt * 7);
  const vx = cos(f.yaw) * speed;
  f.x += vx * dt;
  // Free water; beside the text it opens slowly, so nobody jumps
  const open = (f.x - 50 * f.size - text.r) / 260, [top, bottom] = f === big ? [mix(text.b, H * .54, open), bar - 6] : [6, mix(text.t, H * .52, open)];
  const steep = clamp(((bottom - top) / 2 / f.size - 43) / 47, 0, .32), half = f.size * (43 + 47 * abs(f.pitch));
  f.vy += ((clamp(y, top + half, bottom - half) - f.y) * 1.6 - f.vy) * min(1, dt * 3);
  f.y = clamp(f.y + f.vy * dt, top + half, bottom - half);
  f.pitch = clamp(f.pitch + (Math.atan2(f.vy, max(40, abs(vx))) * .8 - f.pitch) * min(1, dt * 5), -steep, steep);
  f.phase += dt * (f === big ? 3.5 + speed * .055 : 8 + speed * .085);
  f.wag = min(1.15, .5 + speed * .004);
};
const swimSchool = (dt) => {
  const l = high + 185, r = W - 191;
  guide.x = clamp(guide.x + guide.dir * 74 * dt, l, r);
  guide.dir = guide.x === l ? 1 : guide.x === r ? -1 : guide.dir;
  const y = mix(75, 200 + 90 * sin(t * .31), (guide.x - text.r) / 300);
  for (const f of school) {
    const lag = (guide.x + f.dx + 14 * sin(t * .8 + f.dx) - f.x) * guide.dir, reach = 50 * f.size, dx = f.x - mouse.x, dy = f.y - mouse.y;
    let want = lag < (f.dir === guide.dir ? -150 : 0) ? -guide.dir : guide.dir, speed = clamp(74 + 14 * sin(t * 1.1 + f.dx) + lag * .55, 24, 190), to = y + f.dy + 9 * sin(t * 1.2 + f.dx);
    if (mouse.rest < .4 && hypot(dx, dy) < 150) { if (f.fear < .5) f.flee = sign(dx); f.fear = 1; }
    const wall = f.x > W - reach - 16 ? -1 : f.x < high + reach + 10 ? 1 : 0;
    if (wall) want = f.flee = wall;
    if (f.fear > .15) { want = f.flee; f.wait = 0; speed = max(speed, 420 * f.fear); to = f.y + sign(dy) * 110 * f.fear; }
    f.fear = max(0, f.fear - dt * .8);
    steer(f, dt, want, speed, to, f.fear > .5 ? 9 : 4.6);
    f.x = clamp(f.x, high + reach, W - reach - 6);
  }
};
const swimBig = (dt) => {
  const l = low + 90, r = W - 96, stop = max(l, W - 200), y0 = bar - 130;
  if (big.trip === "out") {
    big.rush = min(760, big.rush + dt * 1400);
    steer(big, dt, 1, big.rush, big.y - 40, 8);
    if (big.x > W + 130) { big.trip = "gone"; big.away = 8; }
  } else if (big.trip === "gone") {
    if ((big.away -= dt) < 0) Object.assign(big, fish, { trip: "back", x: W + 130, y: y0 });
  } else if (big.trip) {
    steer(big, dt, -1, clamp((big.x - stop) * .9, 60, 130), y0, 3);
    if (big.x < stop + 3) big.trip = "";
  } else {
    let want = big.dir, speed = 46 + 26 * sin(t * .6), y = bar - 150 - 70 * sin(t * .27), dx = mouse.x - big.x;
    if (mouse.rest < 3 && mouse.y > H * .45 && mouse.x > low) {
      want = abs(dx) > 30 ? sign(dx) : want; speed = clamp((abs(dx) - 95) * 2.5, 0, 560); y = mouse.y;
    }
    steer(big, dt, big.x < l ? 1 : big.x > r ? -1 : want, speed, y, 2.3);
    big.x = clamp(big.x, l - 10, r + 10);
    const mouth = big.x + cos(big.yaw) * 60;
    if ((big.breath -= dt) < 0 && mouth > text.r + 40) {
      big.breath = rnd(4, 7);
      for (const deep of [0, 14, 28]) drop(mouth, big.y + deep, cos(big.yaw) * 25, rnd(.4, .9), 3.2);
    }
  }
};

let last = 0, running = false;
const moves = () => getComputedStyle(still).display !== "none", goes = () => moves() && !root.matches(".paused");
const paint = (dt, rest) => {
  sea.resetTransform(); sea.clearRect(0, 0, 1e5, 1e5);
  if (moves()) {
    t += dt; mouse.rest += dt;
    drawWater();
    if (high) swimSchool(dt); // at dt = 0 too: a new window moves the text
    if (low) swimBig(dt);
    rise(dt);
    if (high) for (const f of school) drawFish(f, smallArt, 23);
    if (low && big.trip !== "gone") drawFish(big, bigArt, 46);
  } else drawStill();
  drift(dt, rest);
};
const frame = (now) => {
  if (!(running = goes() || drops.some((d) => d.free))) return;
  requestAnimationFrame(frame);
  const dt = min(.05, (now - last) / 1000);
  if (dt < .0155) return; // at most 64/s
  last = now; paint(goes() ? dt : 0, dt);
};
const wake = () => {
  paint(0, 0);
  if (!running) { running = true; last = performance.now(); requestAnimationFrame(frame); }
};
const resize = () => { measure(); wake(); }; // a new size clears a canvas

still.onclick = () => { root.classList.toggle("paused"); wake(); };
still.onmousedown = (e) => e.preventDefault(); // no focus: letters go to the search
const WATER = "html, body, main, main > div, .intro";
addEventListener("pointermove", (e) => { if (goes() && e.target.matches(WATER + ", .intro *")) Object.assign(mouse, { x: e.clientX / U, y: e.clientY / U, rest: 0 }); });
addEventListener("mousedown", (e) => {
  if (e.button || !e.target.matches(WATER)) return;
  const far = ({ x, y }) => hypot(e.clientX / U - x, e.clientY / U - y);
  if (goes() && low && !big.trip && far(big) < 74) {
    big.trip = "out"; big.wait = big.hold = 0; big.rush = 120;
    for (let i = 0; i < 9; i++) drop(big.x + rnd(-40, 40), big.y + rnd(-25, 25), rnd(-80, 80), rnd(.3, .8), rnd(1.2, 2.2));
  } else {
    const b = held.find((b) => far(b) <= max(10 * b.s, 14 / U));
    if (!b) return e.detail > 1 && e.preventDefault(); // no selecting
    b.at = 0; // rises again, a still one in 10 s
    if (b.key) { popped.add(b.key); setTimeout(() => { popped.delete(b.key); wake(); }, 1e4); }
    for (let a = 0; a < 6; a += .9) drop(b.x + cos(a) * 8 * b.s, b.y + sin(a) * 8 * b.s, cos(a) * 90, b.s * rnd(.13, .26), rnd(.7, .9));
    wake();
  }
  e.preventDefault();
});

document.body.prepend(back.canvas, sea.canvas);
root.classList.add("ocean");
resize();
addEventListener("resize", resize);
const watch = new ResizeObserver(resize);
watch.observe(intro);
watch.observe(sea.canvas, { box: "device-pixel-content-box" }); // new scaling or contrast
