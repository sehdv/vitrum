## Decisions

1. **Same answer as the pointer.** Every interactive control gets `on_key(&mut self, key: KeyCode)` with the return type of its `on_pointer`, so an application treats both alike. A key the control does not use changes nothing and returns the "nothing happened" value.
2. **Tab belongs to the focus manager**, arrows and activation keys to the focused control. Controls ignore Tab.
3. **Keys follow the WAI-ARIA patterns** (w3.org/WAI/ARIA/apg): Space or Enter activates; arrows move inside a composite control; Home and End go to its ends; Escape closes.
4. **Disabled or off-screen elements** are left out by the application when it registers them.
5. **The focus ring is a lens**, moved by springs, shown only after keyboard use and hidden by pointer use.
6. `KeyCode` gains Home, End, PageUp, PageDown and Delete. `CommandKey` stays as it is.
7. **Two components get no keys:** the card only tilts under the pointer, and Windows operates the caption buttons itself (Alt+Space, Alt+F4).
