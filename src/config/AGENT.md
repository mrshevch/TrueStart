# config: guide for coding agents

`%APPDATA%\TrueStart\config.toml`, one per user.

| File | What it does |
|---|---|
| `mod.rs` | The format, load and atomic save |
| `pins.rs` | Pin, unpin and move, for programs and folders |
| `frequent.rs` | Ranking by use, the starter set of the first run |

- These files hold what the user chose. A save goes to a temporary file and is then renamed; a damaged file is kept under
  another name, never overwritten.
- An older config must still load: a new field needs a default, and an unknown value falls back instead of failing.
- `[experimental]` is read from the parsed table in `parse`, not by a derived reader, which would add about 10 KB to the program.
- Pure code apart from the file access: the time comes in as an argument, never from the clock.
