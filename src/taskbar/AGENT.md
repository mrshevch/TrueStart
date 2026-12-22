# taskbar: guide for coding agents

| File | What it does |
|---|---|
| `mod.rs` | Where the Start buttons are, on every monitor ([ADR 0001](../../docs/adr/0001-start-button-detection.md)) |
| `placement.rs` | Pure: where the menu opens |

- No UI Automation property-changed handler: in `windows` 0.101 it corrupts the heap.
- No polling. A failed read keeps the last good answer.
- Coordinates are physical pixels and can be negative on a second monitor. Test placement for all four edges, a centred
  taskbar and a self-hiding one.
