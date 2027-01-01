# Definition of done

Checked by command, never loosened to finish. The plan has nine pull requests, each stacked on the one before it:

1. glass optics and glass types
2. liquid shapes (lens merging, per-corner radii, squircle lenses, progressive blur, materialize)
3. motion (momentum, rubber band, press deformation, keyframes, stagger)
4. keyboard and focus for every control
5. accessibility (screen reader tree, stronger reduced-transparency and contrast modes)
6. backdrop sources (image, app texture)
7. integrations (raw-window-handle, C API)
8. missing components (menu, menubar, combobox, table, scroll area, text area, code input, spinner, toggle group)
9. effects (iridescence, animated caustics, moving grain)

For each pull request:
- `openspec validate <change>` passes and tasks.md has no open box
- `gh pr checks <number>` is green at the head commit
- the Falsifier verdict is PASS, or every finding of a first or second FAIL is fixed and its tests pass at the head
- `gh pr view <number> --json isDraft` is false
- frame time at the head is measured against the parent for every change to the shader

A third FAIL stops that pull request; it stays a draft with a report. Nothing is merged.
