// Marks the section on the screen in the taskbar, and loads the pictures below the first screen on scrolling.
// Without this script the links and the pictures still work.
const links = [...document.querySelectorAll('.taskbar a[href^="#"]')];
const load = () => {
  for (const picture of document.querySelectorAll("noscript:not(.menu *)")) picture.outerHTML = picture.textContent;
};
const mark = () => {
  const here = links.findLast((link) => document.querySelector(link.hash).getBoundingClientRect().top < innerHeight / 4);
  for (const link of links) link.ariaCurrent = link === (here ?? links[0]) ? "true" : null;
  if (scrollY) load();
};
addEventListener("scroll", mark, { passive: true });
addEventListener("resize", mark);
addEventListener("beforeprint", load);
mark();

const page = document.documentElement, still = document.querySelector(".still");
still.onclick = () => {
  const paused = page.classList.toggle("paused");
  for (const wait of document.getAnimations()) if (wait.id === "wait") wait[paused ? "pause" : "play"]();
};
still.onmousedown = (e) => e.preventDefault(); // no focus: letters go to the search
page.classList.add("alive");

// The bubbles of fish.svg: x, y, scale. A popped one is a hole in the mask of its layer.
const RISING = [[830, 420, 3.2], [775, 490, 1.5], [860, 540, 1.9], [736, 960, .8], [756, 893, .7], [752, 827, .7], [738, 760, 1], [746, 693, 1.2], [780, 627, 1.2], [732, 560, 1.2]];
const BY_FISH = [[30, 110, 2.4], [80, 88, 1.1]];
const ocean = [
  { owner: document.body, holes: "--rising", left: 680, bubbles: [...RISING, ...RISING.map(([x, y, s]) => [x, y + 1000, s])] },
  { owner: document.querySelector("main"), holes: "--by-fish", left: 0, bubbles: BY_FISH },
];
for (const layer of ocean) Object.assign(layer, { popped: [], css: getComputedStyle(layer.owner, "::after") });

const setPopped = (layer, popped) => {
  layer.popped = popped;
  const hole = ([x, y, s]) => `radial-gradient(circle at ${(x - layer.left) / 100}em ${y / 100}em, #0000 ${(s * 10 + 1) / 100}em, #000 0)`;
  layer.owner.style.setProperty(layer.holes, popped.map(hole).join() || "none");
};
/** Where a bubble is without the motion of its layer, in px of the window. */
const place = ({ css, left }, [x, y]) => {
  const unit = parseFloat(css.fontSize) / 100;
  return { unit, x: parseFloat(css.left) + (x - left) * unit, y: parseFloat(css.top) + y * unit };
};
const draw = (unit, x, y, frames, options) => {
  const el = document.createElement("i");
  el.className = "bubble";
  el.style.cssText = `font-size: ${unit * 100}px; left: ${x}px; top: ${y}px`;
  document.body.append(el);
  return [el, el.animate(frames, options).finished.then(() => el.remove())];
};
const grow = async (layer, bubble) => {
  const sway = document.getAnimations().find(({ effect }) => effect.target === layer.owner && effect.pseudoElement === "::after");
  if (sway) {
    const { unit, x, y } = place(layer, bubble), scale = bubble[2] / 3.2;
    const [el, grown] = draw(unit, x, y, { scale: [0, scale] }, 300);
    el.classList.add("sway");
    el.style.opacity = .8; // as in fish.svg
    el.getAnimations().find((a) => a.animationName).currentTime = sway.currentTime;
    await grown;
  }
  setPopped(layer, layer.popped.filter((b) => b !== bubble));
};
// On pressing: the bubble moves on, and a drag that ends over it pops nothing
addEventListener("mousedown", (e) => {
  if (e.button || !e.target.matches("html, body, main, main > div, .intro")) return;
  for (const layer of ocean) {
    const { css, popped } = layer, move = new DOMMatrix(css.transform);
    const bubble = css.display !== "none" && layer.bubbles.find((b) => {
      const { unit, x, y } = place(layer, b);
      return !popped.includes(b) && Math.hypot(e.clientX - x - move.e, e.clientY - y - move.f) <= Math.max(b[2] * 10 * unit, 14);
    });
    if (!bubble) continue;
    e.preventDefault(); // no selected text, and letters go on to the search
    const { unit, x, y } = place(layer, bubble), s = bubble[2];
    setPopped(layer, [...popped, bubble]);
    [.26, .16, .2, .13, .24, .15, .18].forEach((size, i) => {
      const angle = i * 2 * Math.PI / 7 + .3, dx = Math.cos(angle) * (i % 2 ? 6 : 11) * s, dy = Math.sin(angle) * (i % 2 ? 5 : 9) * s;
      const at = (far, up, scale) => `translate(${dx * far * unit}px, ${(dy * far - up * s) * unit}px) scale(${size * scale * s / 3.2})`;
      draw(unit, x + move.e, y + move.f, [{ transform: at(.6, 0, 1) }, { opacity: 1, offset: .5 }, { transform: at(1.5, 20, .8), opacity: 0 }], { duration: 900, easing: "cubic-bezier(.2, .6, .4, 1)" });
    });
    // A rising one comes again from below. The others wait, as long as the ocean moves
    if (css.animationName === "rise") return;
    const wait = layer.owner.animate(null, { duration: 1e4, id: "wait" });
    if (css.animationPlayState === "paused") wait.pause();
    wait.finished.then(() => grow(layer, bubble));
    return;
  }
});
// After a lap the lower half stands where the upper one was
addEventListener("animationiteration", (e) => {
  if (e.animationName !== "rise") return;
  const [layer] = ocean, { bubbles } = layer;
  setPopped(layer, layer.popped.map((b) => bubbles[bubbles.indexOf(b) - RISING.length]).filter(Boolean));
});
