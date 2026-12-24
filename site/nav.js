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
still.onclick = () => page.classList.toggle("paused");
still.onmousedown = (e) => e.preventDefault(); // no focus: letters go to the search
page.classList.add("alive");
