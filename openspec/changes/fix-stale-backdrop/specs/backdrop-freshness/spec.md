## ADDED Requirements

### Requirement: No change behind the glass is lost
The system SHALL redraw a window when any captured frame since its last check reported a change behind it, also when a newer frame replaced that one.

#### Scenario: Two frames arrive together
- **WHEN** the older frame reports a change behind the window and the newer one a change elsewhere
- **THEN** the window is redrawn

#### Scenario: Frame without a list of changes
- **WHEN** any of the frames has no list of changed areas
- **THEN** the whole frame counts as changed

#### Scenario: Windows drops a frame
- **WHEN** so many frames arrive between two checks that Windows may have dropped one
- **THEN** the whole frame counts as changed

### Requirement: The brightness reading follows the last frame
The system SHALL read the brightness behind a window after its last drawn frame once drawing stops, and SHALL then come to rest.

#### Scenario: The screen turns white and stays still
- **WHEN** the backdrop changes and fewer than eight frames are drawn afterwards
- **THEN** the reading reflects the new backdrop
- **AND** no further frames are drawn once the reading is stable

### Requirement: The reading belongs to the window
The system SHALL take the reading from the screen area behind the window at every blur setting.

#### Scenario: Look without blur
- **WHEN** a window over a white area on an otherwise black monitor uses a look with zero blur passes
- **THEN** the reading is white
