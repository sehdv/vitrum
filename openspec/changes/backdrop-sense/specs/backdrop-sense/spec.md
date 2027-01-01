# Backdrop sense

## ADDED Requirements

### Requirement: Watches
The engine SHALL tell the app when what lies behind a watched rectangle changes, and when it has been still for the chosen time.

#### Scenario: A video stops
- **WHEN** the changes behind the rectangle end
- **THEN** one Still event follows after `still_after`, and none again until something changes

#### Scenario: Small changes
- **WHEN** the changed part of the rectangle is smaller than `min_change_px`
- **THEN** no event follows

### Requirement: Backdrop grid
The engine SHALL give 16 x 9 averages of the area behind a window when asked for them, at most 4 times a second.

#### Scenario: Text colour
- **WHEN** an app asks for the ink of a rectangle
- **THEN** it gets black or white, whichever has the higher contrast in the worst cell

### Requirement: Calm glass
A calm window SHALL follow its backdrop with the chosen delay, and SHALL stop drawing when it has caught up.

#### Scenario: Hold
- **WHEN** hold is on
- **THEN** the backdrop stands still until hold is off or the window moves

### Requirement: Off by default
Without watches, grid and calm the engine SHALL draw the same pixels and the same number of frames as before.
