// A working copy of the menu, with the sizes, delays and rules of src/ui. It starts nothing.
const lang = document.documentElement.lang, ru = lang === "ru";
const pick = (texts) => texts[ru ? 0 : 1];

// Letter for letter as in src/ui/strings.rs: tests/site.rs compares them.
const T = {
  PINNED: ["Закреплённые", "Pinned"],
  RECENT: ["Недавние", "Recent"],
  ALL_PROGRAMS: ["Все программы", "All apps"],
  SEARCH_PLACEHOLDER: ["Поиск программ и параметров", "Search for apps and settings"],
  EXPLORER: ["Проводник", "File Explorer"],
  BROWSER: ["Браузер", "Browser"],
  EDITOR: ["Редактор", "Editor"],
  SETTINGS: ["Параметры", "Settings"],
  RECYCLE_BIN: ["Корзина", "Recycle Bin"],
  EMPTY_BIN: ["Очистить корзину", "Empty Recycle Bin"],
  TERMINAL: ["Терминал", "Terminal"],
  SCREENSHOT: ["Скриншот", "Screenshot"],
  RUN: ["Выполнить…", "Run…"],
  POWER: ["Выключение", "Power"],
  LOCK: ["Заблокировать", "Lock"],
  SLEEP: ["Спящий режим", "Sleep"],
  SHUT_DOWN: ["Выключить", "Shut down"],
  RESTART: ["Перезагрузить", "Restart"],
  SIGN_OUT: ["Выйти", "Sign out"],
  CLOSE_LIST: ["Закрыть список", "Close the list"],
  TRAY_SWITCH: ["Стандартный Пуск", "Windows Start menu"],
  TRAY_RETURN: ["Вернуть TrueStart", "Return to TrueStart"],
  TRAY_SIMPLE: ["Простые меню", "Simple menus"],
  TRAY_EXIT: ["Выход", "Exit"],
  TRAY_AWAY: ["TrueStart: работает стандартный Пуск", "TrueStart: the Windows Start menu is active"],
  OPEN: ["Открыть", "Open"],
  OPEN_LOCATION: ["Расположение файла", "Open file location"],
  NEW_WINDOW: ["Открыть новое окно", "Open new window"],
  RUN_AS_ADMIN: ["Запуск от имени администратора", "Run as administrator"],
  PIN: ["Закрепить", "Pin"],
  PIN_ZONE: ["Перетащите сюда, чтобы закрепить", "Drag here to pin"],
  UNPIN: ["Открепить", "Unpin"],
  MOVE_UP: ["Переместить вверх", "Move up"],
  MOVE_DOWN: ["Переместить вниз", "Move down"],
  RENDERING: ["Отрисовка", "Rendering"],
  RENDER_GPU: ["Видеокарта (GPU)", "Graphics card (GPU)"],
  RENDER_CPU: ["Процессор (CPU)", "Processor (CPU)"],
  SETTING_TAG: ["Параметр", "Setting"],
};
for (const name in T) T[name] = pick(T[name]);

// Pages of src/search/settings_pages.rs, compared by the same test.
const PAGES = [
  ["Дисплей", "Display"],
  ["Звук", "Sound"],
  ["Питание и спящий режим", "Power & sleep"],
  ["Bluetooth и устройства", "Bluetooth & devices"],
  ["Принтеры и сканеры", "Printers & scanners"],
  ["Мышь", "Mouse"],
  ["Wi-Fi", "Wi-Fi"],
  ["VPN", "VPN"],
  ["Фон", "Background"],
  ["Цвета", "Colors"],
  ["Панель задач", "Taskbar"],
  ["Установленные приложения", "Installed apps"],
  ["Приложения по умолчанию", "Default apps"],
  ["Автозагрузка", "Startup apps"],
  ["Дата и время", "Date & time"],
  ["Конфиденциальность", "Privacy"],
  ["Микрофон", "Microphone"],
  ["Центр обновления Windows", "Windows Update"],
];

// Names, the ending of "открыл", and whether it is a shortcut: only those have a file and an administrator.
const APPS = {
  photos: ["Фотографии", "Photos", "ись"],
  calc: ["Калькулятор", "Calculator"],
  terminal: ["Терминал", "Terminal"],
  paint: ["Paint", "Paint"],
  snip: ["Ножницы", "Snipping Tool", "ись"],
  media: ["Медиаплеер", "Media Player"],
  edge: ["Microsoft Edge", "Microsoft Edge", "ся", 1],
  store: ["Microsoft Store", "Microsoft Store"],
  notepad: ["Блокнот", "Notepad"],
  help: ["Быстрая помощь", "Quick Assist", "ась"],
  magnifier: ["Экранная лупа", "Magnifier", "ась", 1],
  narrator: ["Экранный диктор", "Narrator", "ся", 1],
  gauge: ["Монитор ресурсов", "Resource Monitor", "ся", 1],
  clean: ["Очистка диска", "Disk Cleanup", "ась", 1],
  clock: ["Планировщик заданий", "Task Scheduler", "ся", 1],
  log: ["Просмотр событий", "Event Viewer", "ся", 1],
  info: ["Сведения о системе", "System Information", "ись", 1],
  perf: ["Системный монитор", "Performance Monitor", "ся", 1],
  services: ["Службы", "Services", "ись", 1],
  pc: ["Управление компьютером", "Computer Management", "ось", 1],
};
const SHOWN = ["paint", "snip", "media", "edge", "store", "notepad", "help", "photos", "calc", "terminal"];
const GROUPS = [
  [["Специальные возможности", "Accessibility"], ["magnifier", "narrator"]],
  [["Средства Windows", "Windows Tools"], ["gauge", "clean", "clock", "log", "info", "perf", "services", "pc"]],
];

// Made-up folders; their files show the icon of their program.
const dir = (icon, a, b, ...kids) => ({ icon, name: pick([a, b]), kids: kids.length && kids });
let folders = [
  dir("docs", "Документы", "Documents",
    dir("folder", "Рецепты", "Recipes", dir("file", "Борщ.docx", "Apple pie.docx"), dir("file", "Сырники.docx", "Pancakes.docx")),
    dir("file", "Резюме.docx", "CV.docx"), dir("file", "Список дел.txt", "To do.txt")),
  dir("down", "Загрузки", "Downloads", dir("file", "Билеты.pdf", "Tickets.pdf"), dir("photos", "Обои.jpg", "Wallpaper.jpg")),
  dir("pics", "Изображения", "Pictures",
    dir("folder", "Отпуск", "Holiday", dir("photos", "Горы.jpg", "Mountains.jpg"), dir("photos", "Море.jpg", "Sea.jpg")),
    dir("photos", "Золотая рыбка.png", "Goldfish.png"), dir("photos", "Кот.jpg", "Cat.jpg")),
  dir("video", "Видео", "Videos", dir("media", "Аквариум.mp4", "Aquarium.mp4"), dir("media", "День рождения.mp4", "Birthday.mp4")),
  dir("music", "Музыка", "Music",
    dir("folder", "В дорогу", "Road trip", dir("media", "Поехали.mp3", "Here we go.mp3")), dir("media", "Шум дождя.mp3", "Rain.mp3")),
];

/* Search: src/search/mod.rs */

const fold = (s) => s.toLowerCase().replaceAll("ё", "е");
const byName = (a, b) => (fold(a.text) < fold(b.text) ? -1 : 1);
const EN = "`qwertyuiop[]asdfghjkl;'zxcvbnm,.", RU = "ёйцукенгшщзхъфывапролджэячсмитьбю";
const swap = (q) => [...q].map((c) => RU[EN.indexOf(c)] ?? EN[RU.indexOf(c)] ?? c).join("");
/** Every word of the query begins another word of the name. */
const each = ([q, ...rest], names) => !q || names.some((w, i) => w.startsWith(q) && each(rest, names.toSpliced(i, 1)));
const tier = (name, q) => {
  const w = name.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  if (name === q) return 0;
  if (name.startsWith(q)) return 1;
  if (w.slice(1).some((x) => x.startsWith(q)) || (/\s/.test(q) && each(q.split(/\s+/), w))) return 2;
  if (q.length > 1 && w.map((x) => x[0]).join("").startsWith(q)) return 3;
  return name.includes(q) ? 4 : 9;
};
const index = [
  ...Object.keys(APPS).map((id) => ({ id, text: pick(APPS[id]), names: [pick(APPS[id])] })),
  // A page of the settings is found by either name.
  ...PAGES.map((page) => ({ text: pick(page), names: page })),
];
const search = (text) => {
  const q = text.toLowerCase(), typed = fold(q), other = fold(swap(q));
  // Found only through the other keyboard layout, it comes after the same tier as typed.
  const rank = (e) => Math.min(...e.names.map(fold).flatMap((n) => [tier(n, typed) * 2, tier(n, other) * 2 + 1]));
  return index.map((e) => [rank(e), e]).filter(([r]) => r < 18)
    .sort(([r, a], [s, b]) => r - s || !a.id - !b.id || place(a) - place(b) || byName(a, b)).slice(0, 10).map(([, e]) => e);
};
// Those started most often come first, the others after them.
const place = (e) => (SHOWN.indexOf(e.id) + 99) % 99;

/* The page */

const base = new URL(".", import.meta.url).href, page = document.documentElement;
const make = (html) => Object.assign(document.createElement("template"), { innerHTML: html }).content.firstElementChild;
const esc = (s) => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt()};`);
const icon = (name, size, grid = 24) => `<svg style="--s:${size}" viewBox="0 0 ${grid} ${grid}" aria-hidden="true"><use href="${name.includes("#") ? base + name : "#i-" + name}"/></svg>`;
const line = (name, size = 16) => icon(name, size, 20).replace("<svg", `<svg class="line${size < 16 ? " end" : ""}"`);
const rect = (el) => el.getBoundingClientRect();
const focus = (el) => el.focus({ preventScroll: true });

const box = document.querySelector(".menu"), fish = document.querySelector(".tray"), bar = document.querySelector(".taskbar"), start = bar.querySelector("a");
const live = make(`<div class="live"><div class="panel acrylic"><img src="${base}assets/screenshots/avatar.svg" alt=""><p>TrueStart</p>
<div class="field"><input maxlength="256" autocomplete="off" autocapitalize="off" spellcheck="false" placeholder="${T.SEARCH_PLACEHOLDER}" aria-label="${T.SEARCH_PLACEHOLDER}"
role="combobox" aria-haspopup="tree" aria-expanded="true" aria-controls="rows"></div><div id="rows" role="tree" aria-label="TrueStart"></div></div></div>`);
const layer = make("<div></div>"), toast = make('<div class="toast glass" role="status"></div>');
const panel = live.firstChild, field = live.querySelector("input"), rowsBox = panel.lastChild;
box.append(live);
document.body.append(layer, toast);
fetch(base + "menu.svg").then((r) => r.text()).then((svg) => {
  const icons = make(svg);
  icons.style.display = "none";
  document.body.append(icons);
});

const H = 669, FIRST = 128, ROW = 40;
/** The size of one px of the program, and the width of the panel in them. */
let u, W, spot;
let pins = ["photos", "calc", "terminal"], open = true, simple = false, gpu = true, away = "", emptied = false, drag = null;
/** The panel, then the open lists, each opened from the one before. `grown`: beside its row, else a small menu at a point. */
const levels = [{ el: panel, items: [], hot: -1, grown: true }];

/** To whole pixels of the screen: a list has to meet its row exactly. */
const snap = (v) => Math.round(v * devicePixelRatio) / devicePixelRatio;
const bottomEdge = () => {
  const { top } = rect(bar);
  return top > innerHeight / 2 ? top : innerHeight;
};
const visible = () => {
  const r = rect(live);
  return open && Math.min(r.bottom, bottomEdge()) - Math.max(r.top, 0) >= Math.min(r.height, bottomEdge()) * 0.9;
};
const query = () => field.value.trim();

/* What a choice does: a notification */

const say = (en, rus, back) => {
  toast.innerHTML = `<img src="${base}assets/logo-small.svg" alt=""><p>${esc(pick([rus, en]))}</p>${back ? `<button class="back">${T.TRAY_RETURN}</button>` : ""}<button aria-label="${pick(["Закрыть", "Close"])}">${line("cross", 12)}</button>`;
};
toast.addEventListener("click", (e) => {
  const button = e.target.closest("button");
  if (!button) return;
  toast.textContent = "";
  if (button.className) setAway("");
});
const would = (en, rus) => say(`On your PC, ${en} now.`, `На вашем ПК сейчас ${rus}.`);
const name = (id) => pick(APPS[id]);
const quoted = (s) => (/[а-яё]/i.test(s) ? `«${s}»` : s);
const opens = (what, end = "ся") => would(`${what} would open`, `открыл${end} бы ${quoted(what)}`);
const launch = (id) => opens(name(id), APPS[id][2]);
const openDir = (d) => would(`the folder ${d.name} would open`, `открылась бы папка «${d.name}»`);
/** What every line does that has nothing else to do. */
const works = (text) => would(`“${text}” would work`, `сработало бы «${text}»`);

/* The context menus: src/ui/menus.rs */

const pin = (all, x, most) => {
  if (all.includes(x)) return;
  if (all.length === most) return say("There is no room for more pins in this copy.", "Больше закреплений в эту копию не помещается.");
  all.push(x);
  render();
};
/** `inList`: a list does not know what is pinned; "Pin" stands there also at a pinned program and does nothing. */
const pinLines = (all, x, most, inList) => {
  const i = all.indexOf(x);
  if (i < 0 || inList) return [{ glyph: "icons.svg#pin", text: T.PIN, act: () => pin(all, x, most) }];
  const to = (at) => () => {
    all.splice(i, 1);
    if (at >= 0) all.splice(at, 0, x);
    render();
  };
  return [
    { glyph: "unpin", text: T.UNPIN, act: to(-1) },
    { glyph: "aup", text: T.MOVE_UP, off: !i, act: to(i - 1) },
    { glyph: "adown", text: T.MOVE_DOWN, off: i === all.length - 1, act: to(i + 1) },
  ];
};
const newWindow = { glyph: "win", text: T.NEW_WINDOW };
const appMenu = (id, inList) => [
  newWindow,
  ...(APPS[id][3] ? [
    { glyph: "loc", text: T.OPEN_LOCATION },
    { glyph: "admin", text: T.RUN_AS_ADMIN },
  ] : []),
  ...pinLines(pins, id, 11, inList),
];
const dirMenu = (d, inList) => [{ glyph: "loc", text: T.OPEN, act: () => openDir(d) }, ...pinLines(folders, d, 6, inList)];

const appItem = (id) => ({ icon: id, text: name(id), act: () => launch(id), menu: () => appMenu(id, true) });
const dirItem = (d) => d.kids
  ? { icon: "folder", text: d.name, sub: () => d.kids.map(dirItem), act: () => openDir(d), menu: () => dirMenu(d, true) }
  : { icon: d.icon, text: d.name, act: () => opens(d.name) };
const allApps = () => [
  ...GROUPS.map(([text, ids]) => ({ icon: "folder", text: pick(text), sub: () => ids.map(appItem).sort(byName) })),
  ...SHOWN.map(appItem).sort(byName),
];

/* The panel: src/ui/layout.rs */

function layout() {
  const q = query(), rows = [];
  if (q) {
    const found = search(q).map((e) => e.id
      ? { icon: e.id, text: e.text, act: () => launch(e.id), menu: () => appMenu(e.id) }
      : { icon: "settings", text: e.text, tag: T.SETTING_TAG, act: () => opens(T.SETTINGS + ": " + e.text, "ись") });
    found.push({ icon: "explorer", text: pick([`Искать «${q}» в Проводнике`, `Search for “${q}” in File Explorer`]) });
    return found.map((r, i) => ({ ...r, cls: "wide", x: 12, y: 104 + 36 * i, w: W - 24, h: 36 }));
  }
  const left = Math.round((W - 32) * 0.55), rx = 20 + left, rw = W - 12 - rx, all = H - 92;
  let y = pins.length ? FIRST : 104;
  const app = (id) => {
    if (y + ROW > all) return;
    rows.push({ cls: "left", id, icon: id, size: 24, text: name(id), x: 12, y, w: left, h: ROW, act: () => launch(id), menu: () => appMenu(id) });
    y += ROW;
  };
  pins.forEach(app);
  y += 24;
  SHOWN.filter((id) => !pins.includes(id)).forEach(app);
  rows.push({ cls: "left face", text: T.ALL_PROGRAMS, sub: allApps, x: 12, y: all, w: left, h: ROW });
  y = 108;
  const right = (icon, text, act, more) => {
    const r = { cls: "right", icon, text, act, x: rx + 4, y, w: rw - 8, h: 32, ...more };
    rows.push(r);
    y += r.h;
  };
  const tool = (id, text, second) => right(id, text, () => launch(id), { menu: () => [newWindow], ...(second && { cls: "right two", second: name(id), size: 24, h: 44 }) });
  const bin = () => opens(T.RECYCLE_BIN, "ась");
  for (const d of folders) right(d.icon, d.name, () => openDir(d), { sub: () => d.kids.map(dirItem), menu: () => dirMenu(d) });
  right("explorer", T.EXPLORER, () => opens(T.EXPLORER));
  right("bin", T.RECYCLE_BIN, bin, { menu: () => [{ glyph: "loc", text: T.OPEN, act: bin }, {
    glyph: "trash", text: T.EMPTY_BIN, off: emptied, act() {
      emptied = true;
      works(T.EMPTY_BIN);
    } }] });
  y += 9;
  tool("edge", T.BROWSER, true);
  tool("notepad", T.EDITOR, true);
  y += 9;
  right("settings", T.SETTINGS, () => opens(T.SETTINGS, "ись"));
  tool("terminal", T.TERMINAL);
  tool("snip", T.SCREENSHOT);
  right("run", T.RUN);
  const foot = { cls: "foot face", y: H - 44, w: 32, h: 32 };
  rows.push(
    { ...foot, glyph: "lock", text: T.LOCK, x: rx },
    { ...foot, glyph: "moon", text: T.SLEEP, x: rx + 40 },
    { ...foot, cls: "foot face power", glyph: "power", text: T.POWER, x: rx + 80, w: rw - 80, end: "open", pop: true, act: powerList },
  );
  return rows;
}

/** A part of the panel, in px of the program. */
const part = (cls, x, y, w, h, body = "", more = 'role="none"') => {
  const [l, t] = [snap(x * u), snap(y * u)];
  return `<div class="${cls}" ${more} style="left:${l}px;top:${t}px;width:${snap((x + w) * u) - l}px;height:${snap((y + h) * u) - t}px">${body}</div>`;
};
/** What a row or an item shows. */
const inner = (it) => (it.icon ? icon(it.icon, it.size ?? 20) : it.glyph ? line(it.glyph) : "")
  + `<span><b>${esc(it.text)}</b>${it.second ? `<small>${it.second}</small>` : ""}</span>`
  + (it.tag ? `<i>${it.tag}</i>` : it.sub || it.end ? line(it.end ?? "right", 10) : "");
const names = (it, n, role) => `data-n="${n}" role="${role}" aria-label="${esc(it.label ?? it.text + (it.second ? ", " + it.second : ""))}"${it.sub || it.pop ? ' aria-haspopup="menu"' : ""}`;

function render() {
  const rows = levels[0].items = layout(), side = rows.find((r) => r.cls === "right");
  let html = "";
  if (side) {
    html = part("block", side.x - 4, side.y - 4, side.w + 8, H - 156);
    const caption = (r, text) => { if (r?.id) html += part("caption", r.x + 12, r.y - 24, r.w - 24, 24, text); };
    if (pins.length) caption(rows[0], T.PINNED);
    caption(rows[pins.length], T.RECENT);
    rows.forEach((r, i) => {
      const above = rows[i - 1];
      if (above?.x === r.x && r.x === side.x && r.y > above.y + above.h) html += part("rule", r.x + 8, r.y - 5, r.w - 16, 0);
    });
    if (drag?.at === 0 && drag.recent && pins.length === 1) html += part("zone" + (drag.keep ? " ready" : ""), 13, FIRST + 1, rows[0].w - 2, ROW - 2, T.PIN_ZONE);
  }
  rows.forEach((r, i) => {
    const held = drag?.top != null && r.id === drag.id;
    html += part(`row ${r.cls}${held ? " held" : ""}`, r.x, held ? drag.top : r.y, r.w, r.h, inner(r), `id="row${i}" ` + names(r, i, "treeitem"));
  });
  rowsBox.innerHTML = html;
  light(0, drag ? rows.findIndex((r) => r.id === drag.id) : query() ? 0 : -1);
}

/** Lights the i-th row of a level, and no other. */
function light(n, i) {
  const l = levels[n], el = rowAt(n, i);
  l.hot = i;
  l.el.querySelector(".hot")?.classList.remove("hot");
  el?.classList.add("hot");
  if (!n) field.setAttribute("aria-activedescendant", el?.id ?? "");
  return el;
}
const rowAt = (n, i) => levels[n].el.querySelector(`[data-n="${i}"]`);
const levelOf = (el) => levels.findIndex((l) => l.el.contains(el));
const itemOf = (el) => levels[levelOf(el)].items[el.dataset.n];

function resize() {
  const r = rect(box), x = r.left + scrollX, y = r.top + scrollY, now = [x, y, r.width, r.height, devicePixelRatio].join();
  // A phone sends this event also when its address bar goes away.
  if (now === spot) return;
  spot = now;
  close(1);
  u = r.height / H;
  W = Math.min(535, r.width / u);
  live.classList.toggle("narrow", W < 534);
  live.style.cssText = `--u:${u}px;left:${snap(x) - x}px;top:${snap(y) - y}px;width:${snap(W * u)}px;height:${snap(H * u)}px`;
  render();
}
function setOpen(on) {
  open = on;
  close(1);
  live.classList.toggle("closed", !on);
  field.value = "";
  render();
}

/* Lists: src/ui/menus.rs, menulook.rs */

/** Leaves the first n levels; the focus goes back to what opened the others. */
function close(n) {
  stop();
  if (levels.length <= n) return;
  const focused = layer.contains(document.activeElement), { from } = levels[n];
  for (const l of levels.splice(n)) {
    l.el.remove();
    l.from.classList.remove("open", "to-left", "to-right");
    l.from.removeAttribute("aria-expanded");
  }
  joints();
  if (focused) focus(from === fish || n > 1 ? from : field);
}

/** Opens a level of `items` from the row or button `from`; `where` finds its place for its size. */
function show(items, from, where, { cls = "", grown = false, keys = false, unit = u } = {}) {
  const el = make(`<div class="list acrylic ${cls}${simple ? " simple" : ""}${grown && levels.length > 1 ? " nested" : ""}" role="menu" aria-label="${esc(from.ariaLabel)}"
style="--u:${unit}px;--row:${snap((cls ? 36 : 32) * unit)}px;max-height:${bottomEdge()}px">${items.map((it, n) => it.rule ? '<div class="rule" role="separator"></div>'
    : `<div class="item ${it.cls ?? ""}" tabindex="-1" ${names(it, n, "on" in it ? `menuitemcheckbox" aria-checked="${it.on}` : "menuitem")}${it.off ? ' aria-disabled="true"' : ""}>${inner({ size: 16, end: it.on && "tick", ...it })}</div>`).join("")}</div>`);
  layer.append(el);
  const w = Math.ceil(rect(el).width * devicePixelRatio) / devicePixelRatio, { x, y, left, width = w } = where(w, rect(el).height);
  // The menu of the taskbar stays with it while the page scrolls.
  const fixed = bar.contains(from) || levels.at(-1).fixed;
  if (fixed) el.style.position = "fixed";
  Object.assign(el.style, { left: snap(x + (fixed ? 0 : scrollX)) + "px", top: snap(y + (fixed ? 0 : scrollY)) + "px", width: width + "px" });
  const joined = grown && left !== undefined && !simple;
  levels.push({ el, items, from, grown, left, joined, fixed, unit, cls, hot: -1 });
  from.ariaExpanded = "true";
  if (grown) from.classList.add("open");
  if (joined) from.classList.add(left ? "to-left" : "to-right");
  joints();
  if (keys) step(1);
}

/** Where a list has grown out of a row the two have no rim and no round corner between them. */
function joints() {
  levels.forEach((l, n) => {
    if (!n) return;
    const me = rect(l.el), r = snap(8 * l.unit), square = [0, 0, 0, 0], next = levels[n + 1];
    const gap = (left, from, to) => {
      l.el.style.setProperty(left ? "--lt" : "--rt", from + "px");
      l.el.style.setProperty(left ? "--lh" : "--rh", to - from + "px");
    };
    gap(true, 0, 0);
    gap(false, 0, 0);
    if (l.joined) {
      const row = rect(l.from), up = rect(levels[n - 1].el);
      if (n > 1) gap(!l.left, Math.max(up.top - me.top, 1), Math.min(up.bottom - me.top, me.height - 1));
      else gap(!l.left, row.top - me.top + 1, row.bottom - me.top - 1);
      for (const c of l.left ? [1, 2] : [0, 3]) square[c] = 1;
    }
    if (next?.joined) {
      const row = rect(next.from), its = rect(next.el);
      gap(next.left, row.top - me.top + 1, row.bottom - me.top - 1);
      if (its.top < me.top + r) square[next.left ? 0 : 1] = 1;
      if (its.bottom > me.bottom - r) square[next.left ? 3 : 2] = 1;
    }
    l.el.style.borderRadius = square.map((s) => (s ? 0 : r) + "px").join(" ");
  });
}

/** The list of a row stands beside it: top to top, else bottom to bottom, else at the edge of the window; right, else left. */
function cascade(el, keys) {
  const n = levelOf(el), up = levels[n], it = itemOf(el), r = rect(el), edge = page.clientWidth, bottom = bottomEdge();
  close(n + 1);
  light(n, +el.dataset.n);
  let { left: from, right: to } = rect(n ? up.el : el);
  if (!n) {
    if (it.icon) {
      // The row of a folder goes on to the rim of the right block, which the list covers with its own.
      const block = rowsBox.querySelector(".block"), b = rect(block), rim = parseFloat(getComputedStyle(block).borderLeftWidth);
      [from, to] = [b.left + rim, b.right - rim];
    }
    live.style.setProperty("--from", r.left - from + "px");
    live.style.setProperty("--to", to - r.right + "px");
  }
  show(it.sub(), el, (w, h) => {
    const left = [!!up.left, !up.left].find((l) => (l ? from >= w : to + w <= edge));
    const y = r.top + h <= bottom ? r.top : r.bottom >= h && !simple ? r.bottom - h : Math.max(0, bottom - h);
    // No room beside it, on a phone: over the menu, under its row.
    if (left === undefined) return { x: Math.max(4, Math.min(from + 28, edge - w - 4)), y: Math.max(0, Math.min(r.bottom, bottom - h)) };
    return { x: left ? from - w : to, y, left };
  }, { cls: up.cls, unit: up.unit, grown: true, keys });
}

function contextMenu(el, x, y, keys) {
  const n = levelOf(el), items = n >= 0 && itemOf(el).menu?.();
  if (!items) return;
  close(n + 1);
  light(n, +el.dataset.n);
  show(items, el, (w, h) => ({ x: Math.max(0, Math.min(x, page.clientWidth - w)), y: y + h > bottomEdge() ? Math.max(0, y - h) : y }), { cls: "small", keys });
}

function powerList(keys) {
  const button = rowsBox.lastChild, r = rect(button), opened = Date.now();
  light(0, +button.dataset.n);
  layer.style.setProperty("--button", r.height + "px");
  show([
    { glyph: "power", text: T.SHUT_DOWN, cls: "red" },
    { glyph: "restart", text: T.RESTART, cls: "green" },
    { glyph: "out", text: T.SIGN_OUT, cls: "amber" },
    // The second click of a double-click lands here and must not close the list.
    { glyph: "power", text: T.POWER, label: T.CLOSE_LIST, cls: "base", end: "up", stays: () => Date.now() - opened < 500, act() {} },
  ], button, (w, h) => ({ x: r.right - Math.max(w, r.width), y: r.bottom - h, width: Math.max(w, r.width) }), { cls: "small powers", keys });
}

/* The icon near the clock: src/ui/tray.rs */

function setAway(mode) {
  away = mode;
  fish.classList.toggle("off", mode === "switched");
  fish.classList.toggle("gone", mode === "exited");
  fish.ariaLabel = mode ? T.TRAY_AWAY : "TrueStart";
  setOpen(!mode);
}
const settings = (e) => {
  e.preventDefault();
  if (levels[1]?.from === fish) return close(1);
  const other = bar.querySelector("[hreflang]"), unit = parseFloat(getComputedStyle(page).fontSize) / 16;
  const tongue = (text, on) => ({ text, on, act: () => on || (location.href = other.href) });
  const render = (text, on) => ({ text, on: gpu === on, act: () => { gpu = on; } });
  show([
    { glyph: "swap", text: away ? T.TRAY_RETURN : T.TRAY_SWITCH, act: () => setAway(away ? "" : "switched") },
    { rule: true },
    { glyph: "screen", text: T.RENDERING, sub: () => [render(T.RENDER_GPU, true), render(T.RENDER_CPU, false)] },
    { glyph: "icons.svg#globe", text: "Язык / Language", sub: () => [tongue("Русский", ru), tongue("English", !ru)] },
    { glyph: "icons.svg#list", text: T.TRAY_SIMPLE, on: simple, act: () => { simple = !simple; } },
    { rule: true },
    { glyph: "cross", text: T.TRAY_EXIT, act: () => setAway("exited") },
  ], fish, (w, h) => ({ x: rect(fish).right - w, y: bottomEdge() - h - 4 * unit }), { cls: "small", unit, keys: !e.detail && e.button !== 2 });
};
// Both buttons open the same menu.
fish.addEventListener("click", settings);
fish.addEventListener("contextmenu", settings);

start.addEventListener("click", (e) => {
  if (e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
  if (away) return say("On your PC, the Windows Start menu would open now.", "На вашем ПК сейчас открылся бы стандартный Пуск.", true);
  e.preventDefault();
  if (visible()) return setOpen(false);
  if (!open) setOpen(true);
  if (!touch) focus(field);
  // In one column the text stands above the menu and fills the first screen.
  if (rect(box).top - rect(box.parentNode).top > innerHeight / 3) box.scrollIntoView({ block: "end" });
  else box.parentNode.scrollIntoView();
});

/* The pointer: src/ui/panel/input.rs, the filter in menus.rs */

let mouse = { x: -1, y: -1 }, down = false, opening, closing, leaving = null, switching = false;
/** The last press was a finger; the click after it does nothing. */
let touch = false, swallow = false, press, holding, tabbed;
const target = (e) => e.target.closest?.(".row, .item");
function stop() {
  clearTimeout(opening);
  clearTimeout(closing);
  leaving = null;
}
/** The way leads into the list. Steeper than 4:1 is a hand going down the rows with a drift. */
const towards = (from, to, r) => {
  const dx = to.x - from.x, dy = to.y - from.y, gap = (from.x < r.left ? r.left : r.right) - from.x, y = from.y + (dy * gap) / dx;
  return dx * gap > 0 && Math.abs(dy) <= 4 * Math.abs(dx) && y >= r.top && y <= r.bottom;
};
/** The last small menu keeps the pointer to itself. */
const modal = () => levels.findLastIndex((l) => !l.grown);

function hover() {
  const over = document.elementFromPoint(mouse.x, mouse.y), n = levelOf(over), child = levels[n + 1];
  if (n < Math.max(modal(), 0)) {
    stop();
    // Beside everything only a row whose list is open stays lit, and the selected result.
    if (n < 0 && (levels.length > 1 || !query())) light(levels.length - 1, -1);
    return;
  }
  const el = over.closest(".row, .item");
  if (child && el !== child.from) {
    // The next row waits while the pointer heads for the open list; measured from the last start, not the last step.
    if (leaving && !towards(leaving, mouse, rect(child.el))) return;
    leaving = mouse;
    clearTimeout(closing);
    closing = setTimeout(() => {
      close(n + 1);
      switching = true;
      hover();
      switching = false;
    }, 60);
    return;
  }
  clearTimeout(closing);
  leaving = null;
  const i = el ? +el.dataset.n : -1;
  if (i === levels[n].hot || (!el && !n && query())) return;
  clearTimeout(opening);
  light(n, i);
  if (!el || !itemOf(el).sub) return;
  if (switching) cascade(el);
  else opening = setTimeout(() => !down && el.isConnected && cascade(el), 400);
}

addEventListener("pointerdown", (e) => {
  touch = e.pointerType === "touch";
  swallow = tabbed = false;
  down = e.button === 0;
  mouse = { x: e.clientX, y: e.clientY };
  live.classList.remove("keys");
  clearTimeout(opening);
  clearTimeout(holding);
  const n = levelOf(e.target), keep = modal(), el = target(e);
  if (n < Math.max(keep, 1) && levels.length > 1 && !levels[1].from.contains(e.target)) {
    // From an open cascade the mouse goes straight to another row; else the press only closes the lists.
    swallow = n >= 0 && (touch || keep > 0);
    close(n > 0 ? keep : 1);
  }
  if (!el || swallow) return;
  if (touch) {
    press = mouse;
    holding = setTimeout(() => {
      swallow = true;
      contextMenu(el, press.x, press.y);
    }, 500);
    return;
  }
  const { id, y } = itemOf(el), recent = !pins.includes(id);
  if (down && id && (recent || pins.length > 1)) drag = { id, recent, from: pins, rest: pins.filter((p) => p !== id), y: e.clientY, start: y, at: null, top: null, keep: true, pointer: e.pointerId };
}, true);
addEventListener("pointermove", (e) => {
  if (e.pointerType === "touch") {
    if (press && Math.hypot(e.clientX - press.x, e.clientY - press.y) > 10) clearTimeout(holding);
    return;
  }
  if (e.clientX === mouse.x && e.clientY === mouse.y) return;
  mouse = { x: e.clientX, y: e.clientY };
  down = (e.buttons & 1) === 1;
  live.classList.remove("keys");
  // The release went elsewhere.
  if (!down) endDrag(false);
  if (!(drag && dragTo(e.clientY)) && (levels.length > 1 || levels[0].hot >= 0 || live.contains(e.target))) hover();
});
// What lies under a resting pointer changes with the wheel.
addEventListener("scroll", () => mouse.x < 0 || touch || drag || hover());
page.addEventListener("pointerleave", () => {
  mouse = { x: -1, y: -1 };
  if (!drag) hover();
});
const release = (e) => {
  clearTimeout(holding);
  down = false;
  endDrag(e.type === "pointerup");
};
addEventListener("pointerup", release, true);
addEventListener("pointercancel", release, true);

/** Takes the program along; false while the press may still be a click. */
function dragTo(y) {
  const d = drag, up = (d.y - y) / u;
  if (d.top === null) {
    if (Math.abs(up) < 8) return false;
    live.setPointerCapture(d.pointer);
    close(1);
  }
  const top = d.start - up, others = d.rest.length;
  let to = Math.min(Math.max(Math.floor((top - FIRST) / ROW + 0.5), 0), others), low = FIRST + others * ROW;
  if (d.recent) {
    // With pins: nearer to the free place under them than to the first recent row. Without: the drop zone, shown in advance.
    const [border, least] = others ? [low + 12, 20] : [FIRST + ROW, 8];
    // Leaving takes a little more way than entering, or a trembling hand would make the rows flicker.
    const slack = d.at === null ? 0 : 8;
    if (up + slack < least || top > border + slack) to = null;
    d.keep = others > 0 || (up >= 20 && top <= FIRST + ROW / 2);
    low = H - 92 - ROW;
  }
  d.at = to;
  d.top = Math.max(Math.min(top, low), FIRST);
  pins = to === null ? d.rest : d.rest.toSpliced(to, 0, d.id);
  render();
  return true;
}
function endDrag(keep) {
  const d = drag;
  drag = null;
  if (d?.top == null) return;
  swallow = true;
  if (!keep || d.at === null || !d.keep) pins = d.from;
  render();
}

function choose(el, keys) {
  const it = itemOf(el), n = levelOf(el);
  if (it.off || it.stays?.()) return;
  if (it.sub) {
    if (levels[n + 1]?.from !== el) cascade(el, keys);
    else if (touch) close(n + 1);
    // There is no File Explorer here: a click says what would open, and shows what is in the folder.
    if (!touch && !keys) it.act?.();
    return;
  }
  close(1);
  it.act ? it.act(keys) : works(it.text);
}
for (const part of [panel, layer]) {
  part.addEventListener("mousedown", (e) => {
    if (e.target === field) return;
    // The focus goes where the keys work.
    e.preventDefault();
    if (part === panel && !touch) focus(field);
  });
  part.addEventListener("click", (e) => {
    if (swallow) return;
    if (target(e)) choose(target(e));
    else if (e.target.closest(".field")) {
      live.classList.add("caret");
      focus(field);
    }
  });
  part.addEventListener("contextmenu", (e) => {
    const keys = e.button !== 2, el = e.target === field ? keys && rowAt(0, levels[0].hot) : target(e);
    if (e.target === field && !el) return;
    e.preventDefault();
    // A finger has its own clock, above: not every phone sends this event.
    if (!el || touch || drag?.top != null) return;
    const r = rect(el);
    if (keys) contextMenu(el, r.left + 16 * u, r.bottom, true);
    else contextMenu(el, e.clientX, e.clientY);
  });
}

/* The keyboard */

/** The next line of the last list, around its ends. */
function step(by) {
  const n = levels.length - 1, all = [...levels[n].el.querySelectorAll(".item")], now = all.findIndex((x) => +x.dataset.n === levels[n].hot);
  focus(light(n, +all.at(now < 0 ? Math.min(by, 0) || (by < 0 ? -1 : 0) : (now + by) % all.length).dataset.n));
}
/** `navigate` of src/ui/layout.rs. */
function walk(key) {
  const [{ items: rows, hot }] = levels, now = rows[hot], by = key === "ArrowUp" || key === "ArrowLeft" ? -1 : 1, side = /[LR]/.test(key[5]);
  const same = (i) => rows[i]?.cls.slice(0, 4) === now.cls.slice(0, 4), to = (i) => light(0, i);
  if (query()) return side || to(Math.max(0, Math.min(rows.length - 1, hot + by)));
  if (!now) return !side && by > 0 && to(0);
  const all = rows.findIndex((r) => r.sub === allApps);
  if (/foot/.test(now.cls)) {
    if (side) return same(hot + by) && to(hot + by);
    return by < 0 && to(all);
  }
  if (side) {
    // The nearest row of the other column.
    const left = hot <= all, far = (r) => Math.abs(r.y + r.h / 2 - now.y - now.h / 2);
    if (left !== by > 0) return;
    const others = rows.filter((r, i) => (left ? i > all && !/foot/.test(r.cls) : i <= all));
    return to(rows.indexOf(others.reduce((a, b) => (far(b) < far(a) ? b : a))));
  }
  // Below the columns stands Power, above them the search field.
  to(same(hot + by) ? hot + by : by > 0 ? rows.length - 1 : -1);
}

addEventListener("keydown", (e) => {
  tabbed = e.key === "Tab";
  // Only Esc interrupts a drag.
  if (drag?.top != null && e.key !== "Escape") return e.preventDefault();
  const active = document.activeElement, idle = active === document.body, mine = active === field || layer.contains(active) || (active === fish && levels.length > 1);
  if (!idle && !mine) return;
  const letter = e.key.length === 1 && e.key !== " " && !e.metaKey && e.ctrlKey === e.altKey;
  const l = levels.at(-1), deep = levels.length > 1, el = rowAt(levels.length - 1, l.hot);
  const does = {
    Escape() {
      if (e.repeat) return;
      if (drag?.top != null) endDrag(false);
      else if (deep) close(levels.length - 1);
      else if (!visible()) return;
      else if (field.value) {
        field.value = "";
        render();
      } else {
        setOpen(false);
        focus(start);
      }
    },
    ArrowDown: () => (deep ? step(1) : walk(e.key)),
    ArrowUp: () => (deep ? step(-1) : walk(e.key)),
    ArrowRight: () => (el && l.items[l.hot].sub ? cascade(el, true) : deep || walk(e.key)),
    ArrowLeft: () => (deep ? l.grown && close(levels.length - 1) : walk(e.key)),
    Enter: () => el && choose(el, true),
  };
  if (deep && el) does[" "] = does.Enter;
  if (deep && e.key === "Tab") return close(1);
  // The letter itself goes into the field: it has the focus before the browser types it.
  if (letter && active !== field && visible()) {
    close(1);
    return focus(field);
  }
  const sideways = /Left|Right/.test(e.key) && !deep && field.value;
  // Over a resting page the arrows and Enter are the page's own.
  if (!does[e.key] || sideways || (idle && !deep && e.key !== "Escape")) return;
  touch = false;
  if (e.key !== "Escape" || deep || visible()) e.preventDefault();
  clearTimeout(opening);
  live.classList.add("keys");
  does[e.key]();
});
field.addEventListener("input", () => {
  close(1);
  render();
});
// Reached with Tab: the caret shows where the keys go.
field.addEventListener("focus", () => tabbed && live.classList.add("caret", "keys"));
field.addEventListener("blur", () => live.classList.remove("caret", "keys"));

(function tick() {
  const now = new Date();
  document.querySelector(".clock").innerText = now.toLocaleTimeString(lang, { hour: "numeric", minute: "2-digit" }) + "\n" + now.toLocaleDateString(lang);
  setTimeout(tick, 60000 - (now % 60000));
})();
addEventListener("resize", resize);
resize();
