# 0007. Notes are plain files in Documents\Notes

Status: **withdrawn** (2026-12-30, user's choice). The notes were removed before any release had them; files they left in `Documents\Notes` stay
untouched. Accepted on 2026-12-25.

## Context

The menu got a page for quick notes and lists of to-dos. What people write there will stay for years, so the form of the files is hard to
change later.

## Options

- **Where.** `Documents\Notes`, or the folder of the settings. In Documents people find, copy and back up their notes themselves.
- **What a list is.** `Shopping.todo`; `Shopping.todo.txt`, which opens by a double click but has a long name; or a folder of its own for lists,
  where a file is easily put wrong.
- **How a to-do is marked.** `- ` and `+ ` at the start of a line, or the `- [ ]` of Markdown, which is longer to type by hand.

## Decision

- A note is a `.txt`, named after its first line. A list is a `.todo` with one to-do in each line: `- Milk` is open, `+ Milk` is done.
- Lines of a list with neither mark stay in the file and are not shown. Only files directly in the folder count.
- New files are UTF-8 without a byte order mark, with Windows line ends. An existing file keeps its encoding, its line ends and everything
  else but the line that changes.
- A new file never takes the place of another: the next one is `Shopping (2)`. A changed one is written beside the old and exchanged with it.
- Nothing is registered for `.todo`. The menu opens such a file with the program Windows has for `.txt`.

## Consequences

- The notes outlive TrueStart and can be read without it. They are not encrypted, and OneDrive takes them along where it syncs Documents.
- A double click on a `.todo` in File Explorer probably makes Windows ask for a program.
- With a list open in an editor whoever saves last wins.
- Another folder or another mark would have to read the present files too.
