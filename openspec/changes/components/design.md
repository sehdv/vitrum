# Design

- **Same shape as the others:** a struct with new, on_pointer, on_key, step and lens getters. The app draws text; vitrum gives positions and state. Keys follow the WAI-ARIA patterns. Tab belongs to FocusManager.
- **Text editing once:** TextEdit holds text, caret, selection and undo. Fields add bounds and lenses.
- **No font knowledge:** a text area needs to know where characters are. The app implements `TextLayout` (caret position of an offset, offset at a point), because only it has the font.
- **Clipboard and IME stay with the app:** it owns the window that receives them. It hands finished text to insert.
- **Scrolling:** Scroller (src/scroll.rs of the motion change) moves; the scroll area and the table only add bars, keys and visible ranges.
- **Lens limit:** a window has 16 lenses. A component never gives more than 16; tables and lists have lenses only for selection and bars, never per row.
