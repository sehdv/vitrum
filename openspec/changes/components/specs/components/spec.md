## ADDED Requirements

### Requirement: Menus work by pointer and keyboard
The system SHALL offer menus with submenus, check marks, separators and disabled items, and a menu bar.

#### Scenario: Keyboard only
- **WHEN** a user opens a menu, goes to a submenu and activates an item with keys alone
- **THEN** the app gets that item's id and all levels close

### Requirement: Text can be edited like in any Windows field
Text fields SHALL support a caret, selection, word movement, undo, and cut, copy and paste through the app.

#### Scenario: Replace a word
- **WHEN** a user selects the previous word with Ctrl+Shift+Left and types a letter
- **THEN** the letter replaces the word, and one undo brings it back

#### Scenario: Characters made of several code points
- **WHEN** a user presses Backspace after an accented letter or a joined emoji
- **THEN** the whole character disappears

### Requirement: Long content scrolls
The scroll area, table and text area SHALL show long content through bars, wheel, drag and keys, and SHALL tell the app which part is visible.

#### Scenario: A hundred thousand rows
- **WHEN** a table has 100000 rows
- **THEN** a step and a pointer event cost the same as with 10 rows

### Requirement: Never more lenses than a window has
A component SHALL give at most 16 lenses.

#### Scenario: Many options
- **WHEN** a component holds more items than a window has lenses
- **THEN** the number of lenses stays at 16 or below
