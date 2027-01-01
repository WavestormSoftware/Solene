---
name: solene-ui-check
description: Use after any visible UI, theme or layout change in Solene, before calling it done. Renders the window without a display and reviews the images.
---

# Solene UI check

## Render

Use Rune's headless flags on the mock engine. Check the names with the pinned Rune source if one fails.

```text
--snap out.png --settle --size 1280x800 --scale 2
--tree tree.json --settle
--script steps.json
```

`--mock` still opens the real data folder. Set `XDG_DATA_HOME`, `XDG_CACHE_HOME` and `XDG_CONFIG_HOME` to an empty folder and pass `--config`, or the snapshot uses and changes the session of the user.

Save images to `target/ui-check/`. Cover at least the states your change touches. For a phase gate, cover all of them:

- Themes: neutral light, neutral dark, a theme file with `square`, `uppercase_mono` and `grid_lines`, and one with a dark window around a light page
- Sidebar: open, collapsed, on the right
- Tabs: one, many with long titles, pinned
- Address bar: idle, focused, suggestions open
- Frameless: hidden, revealed
- Sizes: 1280x800 and the smallest allowed window

## Look

Open each image and compare it with `plan.md` section 5. For every image, write one line on what you see before you judge it. Check:

- Text cut off, overlapping or too faint
- Uneven gaps, icons off center
- Sizes against the spec table
- The sunset gradient only in its three allowed places
- Square theme: square corners, uppercase mono labels, no leftover rounded parts

Then check the tree: every control has a role and a name, and the focus order follows the screen.

## Live window

When the user has Solene open with `--inspect-socket`, the `rune` MCP can click, type and take pictures in it. Use it for hover, drag, focus and animation.

## Report

List the images, what was wrong, what you fixed, and what still needs a person to judge.
