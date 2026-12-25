// The page of notes in the copy of the menu, loaded at the first press on its button. What is written here stays in this window.
const ru = document.documentElement.lang === "ru", pick = (texts) => texts[ru ? 0 : 1];

// Letter for letter as in src/ui/strings.rs: tests/site.rs compares them.
const T = {
  QUICK_NOTE: ["Быстрая заметка", "Quick note"],
  ANOTHER_NOTE: ["Ещё заметка", "Another note"],
  ANOTHER_TODO: ["Ещё дело", "Another to-do"],
  NEW_LIST: ["Новый список", "New list"],
  TODOS: ["Дела", "To-dos"],
  NOTES: ["Заметки", "Notes"],
  OPEN_NOTES: ["Открыть папку", "Open folder"],
  OPEN_IN_EDITOR: ["Открыть в редакторе", "Open in the editor"],
  ALL_DONE: ["Всё сделано", "All done"],
  EMPTY_LIST: ["Пока пусто", "Nothing yet"],
  JUST_NOW: ["Сейчас", "Just now"],
};
for (const name in T) T[name] = pick(T[name]);
const doneOf = (done, all) => (ru ? `Сделано ${done} из ${all}` : `${done} of ${all} done`);
const moreLines = (n) => (ru ? `Ещё ${n} ${n % 10 > 1 && n % 10 < 5 && (n % 100 < 11 || n % 100 > 14) ? "строки" : "строк"}` : `${n} more lines`);

const list = (name, ...todos) => ({ name, todos: todos.map((t) => ({ text: t.slice(2), done: t[0] === "+" })) });
let lists = ru
  ? [list("Покупки", "+ Хлеб", "- Подсолнечное масло", "- Батарейки"), list("Ремонт", "- Обои", "- Клей", "- Валик", "- Плинтус", "- Розетки")]
  : [list("Shopping", "+ Bread", "- Sunflower oil", "- Batteries"), list("Repairs", "- Wallpaper", "- Glue", "- Roller", "- Skirting", "- Sockets")];
let notes = ru
  ? [{ name: "Отпуск", text: "Домик у озера, выезд 12 июня.\nКлючи отдают после обеда.\n\nЧто взять:\n- тёплые вещи\n- фонарик" }, { name: "Размеры полки", text: "80 на 35" }]
  : [{ name: "Holiday", text: "A cabin by the lake, leaving on 12 June.\nKeys after lunch.\n\nTo take:\n- warm clothes\n- a torch" }, { name: "Shelf size", text: "80 by 35" }];

const second = ({ todos, text }) => {
  if (todos) {
    const done = todos.filter((t) => t.done).length;
    return !todos.length ? T.EMPTY_LIST : done === todos.length ? T.ALL_DONE : doneOf(done, todos.length);
  }
  const lines = text.split("\n").filter((l) => l.trim());
  return lines.length > 1 ? moreLines(lines.length) : lines[0] ?? T.JUST_NOW;
};

const GLYPHS = {
  pen: "M4 16l1-4 8.5-8.500a1.8 1.8 0 0 1 3 3L8 15zM12 5l3 3",
  list: "M2 5l1.5 1.500L6 4M2 10l1.5 1.500L6 9M2 15l1.5 1.500L6 14M9 5.500h9M9 10.500h9M9 15.500h9",
  page: "M5 3h6l4 4v9a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM11 3v4h4",
  plus: "M10 3v14M3 10h14",
  dir: "M2 15V5a1.5 1.5 0 0 1 1.5-1.500H7l2 2h6A1.5 1.5 0 0 1 16.5 7v1.500M2 15l2.5-6.500H18L15.5 16H3a1 1 0 0 1-1-1z",
  out: "M9 4H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2v-4M12 3h5v5M17 3l-7 7",
  tick: "M6 10.500l2.7 2.700L14.5 7.3",
};
const svg = (name) => `<svg viewBox="0 0 20 20" class="line" aria-hidden="true"><path d="${GLYPHS[name]}"/></svg>`;

// Measures of page_layout in src/ui/layout.rs; 1u is one px of the program.
const css = `
.noted > .panel > .field, .noted #rows > :not(.foot) { visibility: hidden; }
.noted [aria-label="${pick(["Заметки и дела", "Notes and to-dos"])}"]::before { background: rgb(255 255 255 / .13); border-color: var(--edge); }
.live:not(.noted) .notes { display: none; }
.notes { position: absolute; inset: 60u 12u 52u; display: grid; grid: 36u minmax(0, 1fr) / minmax(0, 39.7fr) minmax(0, 60.3fr); gap: 8u; }
.notes svg { --s: 16; flex: none; fill: none; stroke: currentColor; }
.notes :is(button, input) { font: inherit; color: inherit; background: none; border: 0; padding: 0; outline: 0; text-align: left; }
.notes button { display: flex; align-items: center; border: 1px solid transparent; border-radius: 8u; white-space: nowrap; }
.notes button:is(:hover, [aria-current]) { background: rgb(255 255 255 / .13); border-color: rgb(255 255 255 / .24); }
.notes button:focus-visible { outline: 2px solid #fff; outline-offset: -1px; }
.notes form { display: flex; align-items: center; gap: 12u; padding: 0 calc(12u - 1px); border: 1px solid rgb(255 255 255 / .16); border-radius: 8u; }
.notes form:focus-within { border-color: rgb(255 255 255 / .6); background: rgb(255 255 255 / .08); }
.notes > form { grid-column: 1 / 3; background: rgb(255 255 255 / .08); }
.notes input { flex: 1; min-width: 0; height: 100%; user-select: text; -webkit-user-select: text; }
.notes input::placeholder { color: rgb(255 255 255 / .83); opacity: 1; }
.notes .files { display: flex; flex-direction: column; min-height: 0; }
.notes .files > div { flex: 1; min-height: 0; margin-bottom: 8u; }
.notes .scroll { overflow: hidden auto; scrollbar-width: thin; scrollbar-color: rgb(255 255 255 / .55) transparent; }
.notes h3 { display: flex; justify-content: space-between; align-items: center; margin: 0; padding-left: 12u; font: 400 12u/24u "Segoe UI Variable Small", "Segoe UI", system-ui, sans-serif; color: rgb(255 255 255 / .83); }
.notes h3 button { width: 24u; height: 24u; margin-right: 4u; justify-content: center; }
.notes .files :is(form, button.file) { width: 100%; height: 40u; gap: 12u; padding: 0 calc(12u - 1px); }
.notes .file span { min-width: 0; }
.notes :is(.file b, small, .sheet b) { display: block; overflow: hidden; text-overflow: ellipsis; font-weight: 400; }
.notes small { font-size: 12u; line-height: 16u; color: rgb(255 255 255 / .83); }
.notes [aria-current] small { color: #fff; }
.notes .sheet { display: flex; flex-direction: column; background: rgb(255 255 255 / .08); border: 1px solid rgb(255 255 255 / .16); border-radius: 8u; }
.notes .title { display: flex; align-items: center; margin: 4u 4u 8u 12u; height: 32u; font-size: 16u; }
.notes .title b { flex: 1; }
.notes .title button { width: 32u; height: 32u; justify-content: center; }
.notes .sheet .scroll { flex: 1; padding: 0 4u; }
.notes .sheet p { margin: 0 8u; font: inherit; line-height: inherit; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; }
.notes .sheet :is(form, .todo) { width: 100%; height: 32u; gap: 16u; padding: 0 calc(8u - 1px); }
.notes .sheet form:not(:focus-within) { border-color: transparent; }
.notes .todo span { overflow: hidden; text-overflow: ellipsis; }
.notes .todo svg { border: 1.2u solid #fff; border-radius: 50%; }
.notes .todo path { visibility: hidden; }
.notes [aria-checked=true] svg { background: #fff; color: #333; }
.notes [aria-checked=true] path { visibility: visible; }
.notes [aria-checked=true]:not(:hover) { color: rgb(255 255 255 / .83); }
.notes [aria-checked=true] span { text-decoration: line-through; }
/* The look "living light": the colours are those of menu.css */
@media (forced-colors: none) {
  .lit .noted [aria-label="${pick(["Заметки и дела", "Notes and to-dos"])}"] { --fill: var(--glow); --ring: var(--rim); }
  .lit .notes :is(h3, .title) button { --icon: 50%; }
  .lit .notes :is(button, form, .sheet) { position: relative; background-origin: border-box; }
  .lit .notes > form { --rim: linear-gradient(149deg, #ffffff9e, #ffffff3d 19u, #ffffff6b 42u); border-color: transparent; background: linear-gradient(#ffffff1b, #ffffff0f 50%, #ffffff0d 60%, #ffffff1f) border-box; }
  .lit .notes > form:focus-within { --rim: linear-gradient(#fff9 0 0); }
  .lit .notes button:is(:hover, [aria-current]) { border-color: transparent; background-image: var(--glow); background-color: transparent; }
  .lit .notes .sheet { border-color: transparent; background: linear-gradient(#ffffff10, #ffffff0f 12%, #ffffff0d 90%, #ffffff12) border-box; }
  .lit .notes :is(button:is(:hover, [aria-current]), .sheet, .notes > form)::after { content: ""; position: absolute; inset: -1px; border-radius: inherit; padding: 1px; background: var(--rim, linear-gradient(165deg, #ffffff6b, #ffffff1a 45%, #ffffff45)); pointer-events: none; mask: linear-gradient(#000 0 0) content-box exclude, linear-gradient(#000 0 0); }
}
@media (pointer: coarse) { .notes input { font-size: max(16px, 14u); } }
@media (forced-colors: active) {
  .notes :is(form, .sheet, button[aria-current], button:hover) { border-color: ButtonBorder; }
  .notes [aria-current] { outline: 2px solid Highlight; }
  .notes [aria-checked=true] svg { background: CanvasText; color: Canvas; }
}
`.replace(/([\d.]+)u\b/g, "calc($1 * var(--u))");

const esc = (s) => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt()};`);
const form = (what, glyph, hint) => `<form data-new="${what}">${svg(glyph)}<input placeholder="${hint}" aria-label="${hint}" autocomplete="off" spellcheck="false" enterkeyhint="done"></form>`;

let page, chosen, naming = false;

function draw(focusOn) {
  const file = (f) => `<button type="button" class="file"${f === chosen ? ' aria-current="true"' : ""}>${svg(f.todos ? "list" : "page")}<span><b>${esc(f.name)}</b><small>${esc(second(f))}</small></span></button>`;
  const todo = (t, i) => (t.hidden ? "" : `<button type="button" class="todo" role="checkbox" aria-checked="${t.done}" data-i="${i}">${svg("tick")}<span>${esc(t.text)}</span></button>`);
  const [files, sheet] = [page.querySelector(".files"), page.querySelector(".sheet")];
  const kept = sheet.querySelector("input")?.value ?? "", top = files.firstChild?.scrollTop ?? 0;
  files.innerHTML = `<div class="scroll"><h3>${T.TODOS}<button type="button" class="add" aria-label="${T.NEW_LIST}">${svg("plus")}</button></h3>${naming ? form("list", "list", T.NEW_LIST) : ""}${lists.map(file).join("")}<h3>${T.NOTES}</h3>${notes.map(file).join("")}</div>
<button type="button" class="file">${svg("dir")}<span>${T.OPEN_NOTES}</span></button>`;
  files.firstChild.scrollTop = top;
  sheet.innerHTML = `<div class="title"><b>${esc(chosen.name)}</b><button type="button" aria-label="${T.OPEN_IN_EDITOR}">${svg("out")}</button></div>
<div class="scroll">${chosen.todos ? chosen.todos.map(todo).join("") + form("todo", "plus", T.ANOTHER_TODO) : `<p>${esc(chosen.text)}</p>`}</div>`;
  const again = sheet.querySelector("input");
  if (again) again.value = kept;
  if (focusOn) page.querySelector(focusOn)?.focus({ preventScroll: true });
}

function press(e) {
  const b = e.target.closest("button");
  if (!b) return;
  const at = [...page.querySelectorAll(".scroll > .file")].indexOf(b);
  if (b.matches(".add")) {
    naming = true;
    draw("[data-new=list] input");
  } else if (b.matches(".todo")) {
    const t = chosen.todos[b.dataset.i];
    t.done = !t.done;
    draw(`[data-i="${b.dataset.i}"]`);
  } else if (at >= 0) {
    chosen = [...lists, ...notes][at];
    naming = false;
    draw(".scroll > [aria-current]");
  }
}

function save(e) {
  e.preventDefault();
  const input = e.target.querySelector("input"), text = input.value.trim();
  if (!text) return;
  input.value = "";
  const what = e.target.dataset.new;
  if (what === "note") {
    notes.unshift(chosen = { name: text.slice(0, 80), text: "" });
    input.placeholder = T.ANOTHER_NOTE;
  } else if (what === "list") {
    lists.unshift(chosen = list(text.slice(0, 80)));
    naming = false;
  } else {
    chosen.todos.push({ text, done: false });
    // The list that was changed last stands first.
    lists = [chosen, ...lists.filter((l) => l !== chosen)];
  }
  draw(what === "note" ? "" : "[data-new=todo] input");
  if (what === "todo") page.querySelector(".sheet .scroll").scrollTop = 1e6;
}

/** Turns the page of `live`; `shut` closes the menu. */
export default (live, shut) => {
  if (!page) {
    document.head.append(Object.assign(document.createElement("style"), { textContent: css }));
    page = Object.assign(document.createElement("div"), { className: "notes", innerHTML: `${form("note", "pen", T.QUICK_NOTE)}<div class="files"></div><div class="sheet"></div>` });
    // The menu below has its own answers to these.
    for (const type of ["mousedown", "click", "contextmenu"]) page.addEventListener(type, (e) => e.stopPropagation());
    page.addEventListener("click", press);
    page.addEventListener("submit", save);
    page.addEventListener("keydown", (e) => e.key === "Escape" && !e.isComposing && shut());
    live.firstChild.append(page);
  }
  if (!live.classList.toggle("noted")) return;
  // What was done before is not shown again.
  for (const l of lists) for (const t of l.todos) t.hidden = t.done;
  chosen = lists[0];
  naming = false;
  draw("[data-new=note] input");
};
