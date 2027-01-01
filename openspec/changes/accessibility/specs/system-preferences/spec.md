## ADDED Requirements

### Requirement: The engine follows the display settings
The system SHALL apply the user's high contrast, transparency and animation settings to every attached window within two seconds of a change, unless the app switched this off.

#### Scenario: Transparency is switched off and on again
- **WHEN** the user switches transparency off
- **THEN** every pane becomes solid
- **WHEN** the user switches it on again
- **THEN** every pane has exactly the look it had before

#### Scenario: The app opts out
- **WHEN** the app called set_follow_system_prefs(false)
- **THEN** the panes keep the look the app gave them

#### Scenario: Animations are switched off
- **WHEN** a look transition or lens movement starts while animations are off
- **THEN** the end state shows in the next frame

### Requirement: Solid means solid
The system SHALL let nothing of the backdrop through a pane when transparency is off or high contrast is on.

#### Scenario: Checkerboard behind a pane
- **WHEN** a black and white checkerboard is behind a pane with transparency off
- **THEN** all pixels in the middle of the pane have the same colour

### Requirement: High contrast uses the system colours
The system SHALL fill panes with the system's window colour in high contrast.

#### Scenario: Black theme
- **WHEN** high contrast is on with a black window colour
- **THEN** panes are black, whatever tint the look has
