# 0008. "Aquarium": one window over the menu, a thread of its own, live and still layers

Status: **accepted** (2026-12-31, user's choice); since 2027-01-01 an opening waits 1 s at most instead of 0.1 s, which let "Living light" through when the
PC was busy (user's choice)

## Context

The look "Aquarium" has a capsule that glides over panel and lists and bends what is under it, and lists that grow like drops of water. The panel and
the popup menus of Windows are separate windows, so nothing can glide from one to the other. Windows can blur what lies behind a window, live, but cannot bend it.

## Options

- **Who draws.** The panel and the menus themselves; lists of our own instead of the menus of Windows; or one window above all of them that lets the
  pointer through.
- **What is seen through the glass.** One still copy of the screen; copying it all the time; or the live picture Windows makes.
- **Where it runs.** On the UI thread, or on one of its own.
- **Where the look cannot be drawn.** A third drawing in the same colours, or "Living light".

## Decision

- One layered, transparent window over the work area shows everything, drawn with Direct3D 11. Panel and menus lie under it, empty, and keep doing pointer,
  keys, submenus and screen readers. Lists of our own would have to build all of that anew.
- Two layers: below the live picture of Windows, blurred and coloured, above it our drawing with holes for it. Only the capsule and a drop in motion bend a
  still copy, taken once per opening and wiped at closing. Copying all the time would force the menu out of screenshots and screen sharing.
- The drawing has a thread of its own that sleeps when nothing moves, so a slow driver cannot stop the menu: an opening waits 0.1 s at most.
- Where it cannot be drawn, that opening is "Living light".
- It is the look for everybody who has not chosen one. Its motion has a switch in the menu, apart from the one of Windows.
- The shaders lie in the repository as source and compiled. No new dependency, only more parts of the `windows` crate.

## Consequences

- About 10 MB more private memory while the menu is open, and about 100 MB on the graphics card at 4K and 200%, also while it is hidden. The program grows by
  about 380 KB, to 1.6 MB.
- The first opening after the memory went back to Windows is about a frame or two later than an ordinary one.
- Whoever changes `water.hlsl` has to compile it (`src/ui/aqua/AGENTS.md`). Every change of the menu has to be looked at in four looks.
- People who turned animations off in Windows see motion until they turn off "Animation".
