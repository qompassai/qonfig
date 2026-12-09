---
name: "qonfig-scene"
description: "View a qonfig config as a 3D scene: render its directive layers and link edges in 24-bit colour in the terminal (qonfig tui / scene3d tool), orbit the camera, or capture a frame as PNG. Use when a config's shape — how many links, from where, to where — is easier to see than to read."
---

# Qonfig Scene View

A config is a graph: sources in the base directory,
destinations in the home tree, shell steps of their own.
The scene view draws that graph in 3D — one layer per
directive family (create, clean, sources, destinations,
shell), link edges joining source to destination — with
an orbit camera and filled, shaded nodes in 24-bit
colour (half-block rendering; it is not a wireframe).

- Interactive: `qonfig tui -c FILE` — arrow keys orbit,
  ↑/↓ tilt, +/- zoom, q quits.
- One frame to stdout (no TTY needed):
  `qonfig tui -c FILE --dump-frame [--azimuth N] [--elevation N] [--distance N]`
- One frame as PNG: add `--png PATH [--png-scale N]`.
- From an agent: the `scene3d` MCP/A2A tool returns the
  same frame as text, with node and edge counts.

Same config + same camera = same frame, byte for byte;
when a frame surprises you, the config changed, not the
renderer.
