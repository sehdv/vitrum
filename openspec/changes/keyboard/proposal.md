## Why

Only the command bar and the text fields react to keys. Every other control needs a mouse, which shuts out keyboard users and is a precondition for screen reader support.

## What Changes

- A focus manager: order, Tab and Shift+Tab, movement by arrow direction, focus traps for dialogs, a gliding focus ring.
- `on_key` for every interactive control.
- **BREAKING**: `KeyCode` gains variants.

## Capabilities

### New Capabilities
- `keyboard`: operating every control and moving focus without a pointer.

### Modified Capabilities

## Impact

New module `src/focus.rs`; `src/keybind.rs`; the interactive controls in `src/components`. No engine or shader change.
