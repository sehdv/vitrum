# The components apps miss most

## Why
Of the parts every desktop app needs, vitrum has no menu, menu bar, combo box, table, scroll area, text area, code input, spinner or toggle group. Its only text field can append and delete at the end, with no caret, selection or clipboard (src/components/pill_input.rs).

## What Changes
- Nine new components with pointer and keyboard control.
- One text editing type that every text field shares; the pill input uses it too.

## Capabilities
### New Capabilities
- `components`: menus, text entry, data and progress controls.

## Impact
New files under src/components and src/text_edit.rs. The pill input gets caret movement; its present methods stay.
