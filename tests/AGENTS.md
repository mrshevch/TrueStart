# tests: guide for coding agents

Tests of what is not Rust. The program's own tests stand beside its code in `src/`.

- `site.rs`: both language pages have the same structure, every link of the taskbar has its section, each section there a coloured drawing, nothing is loaded
  from other sites, the copy of the menu uses the texts of the program, brings no notifications, no page mentions the notes, and the copy keeps white text readable on its light, the first screen keeps its
  size limit, the ocean moves only where its button is, and every bubble of the drawing can pop. Run it with `cargo test --test site`; CI runs it too.
