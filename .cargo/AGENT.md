# .cargo: guide for coding agents

`config.toml` applies to every `cargo` command here. Its one setting links the C runtime into the program.

- Do not remove `+crt-static`: a clean Windows has no `vcruntime140.dll`, and TrueStart would not start there
  ([ADR 0005](../docs/adr/0005-public-release.md)). Your own PC has the file, so you would not notice.
- Setting `RUSTFLAGS` in the environment replaces this file's flags. Do not do it for a build that somebody will get.
