// The light of the rows and lists in the copy of the menu, and of the sections in the taskbar, with its own
// styles, after src/ui/light.rs; loaded at the first touch of the pointer or a key.
// --x is the pointer, --c the colour of the icon; without it the light is white.
import { joints, levels } from "./menu.js";

document.head.append(Object.assign(document.createElement("style"), { textContent: `
@media (forced-colors: none) {
  .lit :is(.row, .item, .field) {
    --icon: calc(22 * var(--u));
    --at: var(--x, var(--icon));
    --glow: radial-gradient(var(--far, 70%) 99rem at var(--at) 50%, #ffffff1c, var(--none, #ffffff0f));
    --rim: radial-gradient(var(--far, 70%) 99rem at var(--at) 50%, #ffffff8c, #ffffff59 50%, var(--joint, #ffffff38));
  }
  .lit :is([style*="--c"], .red, .green, .amber) {
    --glow: radial-gradient(var(--far, calc(3.9 * var(--row))) 150% at var(--at) 50%, rgb(var(--c) / .95), rgb(var(--c) / .62) 40%, var(--none, rgb(var(--c) / .22))), linear-gradient(var(--none, #ffffff0d) 0 0);
    --rim: radial-gradient(var(--far, 70%) 99rem at var(--at) 50%, color-mix(in srgb, rgb(var(--c) / .95) 35%, #fffffff2), color-mix(in srgb, rgb(var(--c) / .5) 60%, #ffffff80) 50%, var(--joint, #ffffff38));
  }
  /* A control keeps its shading and its edge under the light, and no part of it gets darker */
  .lit :is(.face:not(.open), .field) {
    --glow: radial-gradient(70% 99rem at var(--at) 50%, #ffffff09, #ffffff05), linear-gradient(#ffffff1b, #ffffff17 50%, #ffffff15 75%, #ffffff1f);
    --rim: radial-gradient(70% 99rem at var(--at) 50%, #ffffff8c, #ffffff59 50%, #ffffff38), linear-gradient(149deg, var(--a, #ffffff6b), var(--b, #ffffff1a) calc(19 * var(--u)), var(--z, #fff4) calc(42 * var(--u)));
  }
  .red { --c: 190 44 30; }
  .green { --c: 38 111 44; }
  .amber { --c: 150 82 0; }
  .lit .foot:not(.power) { --icon: 50%; }
  .lit:has(.keys) :is(.row, .item), .lit .open { --at: var(--icon); }
  /* Towards its list the light of a row fades, and both edges end alike; --far is about the way from the icon to it */
  .lit :is(.to-left, .to-right) { --none: #fff0; --joint: #ffffff5c; --far: 91%; }
  .lit .to-left { --at: calc(var(--icon) + var(--from)); --far: 15%; }
  .lit .to-right::after { right: calc(-1 * var(--to)); padding-right: 0; border-start-end-radius: 0; border-end-end-radius: 0; }
  .lit .to-left::after { left: calc(-1 * var(--from)); padding-left: 0; border-start-start-radius: 0; border-end-start-radius: 0; }

  .lit :is(.row:is(.hot, .open):not(.held), .field:hover) { --fill: var(--glow); --ring: var(--rim); }
  .lit .list::after { mask: linear-gradient(#000 0 0) content-box exclude, linear-gradient(#000 0 0) 0 var(--lt) / 1px var(--lh) no-repeat exclude, linear-gradient(#000 0 0) 100% var(--rt) / 1px var(--rh) no-repeat exclude, linear-gradient(#000 0 0); border: 0; padding: 1px; background: linear-gradient(to bottom right, #ffffff5c, #ffffff30 40%, #ffffff60); }
  .lit .small::after { background: linear-gradient(to bottom right, #ffffff80, #ffffff30 40%, #ffffff60); }
  .lit .base { background: #0006; }
  .lit .list:not(.simple) .item:is(.hot, .open) { background: var(--glow) #0006; }
  .lit .list:not(.simple) .item:is(.hot, .open)::before { border-image: var(--rim) 1; }
  .taskbar a[style*="--x"] {
    background: radial-gradient(9.75rem 150% at var(--x) 50%, rgb(var(--c) / .95), rgb(var(--c) / .62) 40%, rgb(var(--c) / .22)), #ffffff0d;
  }
  .taskbar a[style*="--x"]:not([aria-current])::after {
    background: radial-gradient(70% 99rem at var(--x) 50%, color-mix(in srgb, rgb(var(--c) / .95) 35%, #fffffff2), color-mix(in srgb, rgb(var(--c) / .5) 60%, #ffffff80) 50%, #ffffff38);
  }
}
` }));

/** The light goes with the pointer, also while the selection waits for a hand on its way into the open list: `follow` in menulook.rs. */
function follow(e) {
  if (e.pointerType === "touch" || !document.querySelector(".lit") || !matchMedia("(forced-colors: none)").matches) return;
  const over = e.type === "pointermove" ? document.elementFromPoint(e.x, e.y) : null;
  levels.slice(1).forEach((list, n) => {
    if (!list.grown || list.el.matches(".simple")) return;
    const { from, left, joined } = list, up = levels[n], row = over?.closest(".row, .item");
    const off = up.el.contains(over) && row !== from;
    if (!off && !list.off) return;
    list.off = off;
    up.el.querySelector(".hot")?.classList.remove("hot");
    const lit = off ? row : from, { icon } = up.items[lit?.dataset.n] ?? {};
    lit?.classList.add("hot");
    if (icon) lit.style.setProperty("--c", colours[icon]);
    from.classList.toggle("open", !off);
    if (!joined) return;
    from.classList.toggle(left ? "to-left" : "to-right", !off);
    // The two are not one shape now: the rim goes on where the row stood open.
    joints();
    if (off) (n ? up : list).el.style.setProperty(!n === left ? "--rh" : "--lh", "0px");
  });
}
for (const type of ["pointermove", "pointerout", "keydown"]) addEventListener(type, (e) => (type !== "pointerout" || !e.relatedTarget) && follow(e));

// The strongest hue of each drawing, dark enough for white text: after src/ui/light.rs.
const colours = {
  photos: "14 107 226", calc: "43 123 111", terminal: "94 113 143", paint: "134 106 52", snip: "47 116 168",
  media: "207 40 109", edge: "12 117 178", store: "21 108 219", notepad: "36 118 164", help: "31 120 159",
  magnifier: "44 115 179", narrator: "22 107 219", gauge: "220 23 23", clean: "147 104 23", clock: "38 111 207",
  log: "210 51 45", info: "34 110 209", perf: "220 23 23", services: "92 114 143", pc: "31 119 156",
  folder: "143 106 24", explorer: "143 105 24", docs: "73 116 153", down: "12 126 98", pics: "28 113 187",
  video: "147 58 253", music: "189 76 38", bin: "54 116 173", settings: "38 110 203", run: "17 119 162",
  file: "66 115 162", recent: "18 107 221",
};
export default colours;

// Not by :hover: that would stay after a tap.
for (const tile of document.querySelectorAll('.taskbar a ~ [href^="#"]')) {
  tile.style.setProperty("--c", colours[tile.querySelector("use").href.baseVal.split("#i-")[1]]);
  tile.onpointermove = (e) => e.pointerType !== "touch" && tile.style.setProperty("--x", `${e.x - tile.getBoundingClientRect().x}px`);
  tile.onpointerleave = () => tile.style.removeProperty("--x");
}
