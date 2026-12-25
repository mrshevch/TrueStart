// The search of the copy of the menu, after src/search/mod.rs; loaded at the first letter.
import { APPS, SHOWN, byName, fold, name, pick } from "./menu.js";

// Of src/search/settings_pages.rs, compared by the same test.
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
  ...Object.keys(APPS).map((id) => ({ id, text: name(id), names: [name(id)] })),
  // A page of the settings is found by either name.
  ...PAGES.map((page) => ({ text: pick(page), names: page })),
];
export default (text) => {
  const q = text.toLowerCase(), typed = fold(q), other = fold(swap(q));
  // Found only through the other keyboard layout, it comes after the same tier as typed.
  const rank = (e) => Math.min(...e.names.map(fold).flatMap((n) => [tier(n, typed) * 2, tier(n, other) * 2 + 1]));
  return index.map((e) => [rank(e), e]).filter(([r]) => r < 18)
    .sort(([r, a], [s, b]) => r - s || !a.id - !b.id || place(a) - place(b) || byName(a, b)).slice(0, 10).map(([, e]) => e);
};
// Those started most often come first, the others after them.
const place = (e) => (SHOWN.indexOf(e.id) + 99) % 99;
