# Where to edit the classic eyes

Six built-in eyes share one pixel shader. **Edit the files in `shaders/parts/`, not `shaders/eye.hlsl`.** The latter is the standalone, checked-in file the Rust build and existing shader tools read. It has no `#include` and stays usable without Python or the fragments. The separate eye packs are not part of this assembly: edit their own `eye-pack-examples/<pack>/eye.hlsl` files.

| If you are changing... | Edit in `shaders/parts/` |
| --- | --- |
| Frame/material buffers, gaze projection, globe and cornea coordinates | `frame-and-globe.hlsl` |
| ASCII, Braille and other material patterns, masks and blending | `material-patterns.hlsl` |
| Vertex entry point, detached-particle buffer, shared noise and printing | `vertex-particles-and-ink.hlsl` |
| Original engraving and optics | `original-surface.hlsl` |
| Lenses, pupil shapes and common glyph helper | `shared-lens-and-glyphs.hlsl` |
| Crimson, Terminal, Void, Corrupted or Abyss | `crimson.hlsl`, `terminal.hlsl`, `void.hlsl`, `corrupted.hlsl` or `abyss.hlsl` |
| Original reaction, radiation specks and blink finishing | `original-fx.hlsl` |
| Terminal CRT overlay and the final dispatch/composite (`PSMain`) | `screen-and-dispatch.hlsl` |

## After editing

From the repository root, with Python 3 (standard library only):

```sh
python scripts/assemble-shaders.py
python scripts/assemble-shaders.py --check
```

Commit the edited fragments **and** the rebuilt `shaders/eye.hlsl`. `--check` only compares bytes; it never regenerates the file. The normal Rust build still compiles the checked-in shader. To add or reorder source files, update `shaders/parts/order.txt`: one `.hlsl` filename per line, in declaration order. The assembler literally concatenates them without adding separators, `#line` directives or includes; keep terminating newlines at source boundaries. To map an HLSL compiler error in `eye.hlsl` to its fragment, find the surrounding function name using the table above.
