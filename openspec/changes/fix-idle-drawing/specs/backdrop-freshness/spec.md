## ADDED Requirements

### Requirement: Nothing is drawn at rest
The system SHALL NOT present a window again because of a frame that shows the same pixels behind it.

#### Scenario: Still screen
- **WHEN** nothing on the screen changes after a drawn frame
- **THEN** the window presents nothing more within one second

#### Scenario: Change under the glass
- **WHEN** one pixel behind the window or in its blur margin changes, also in the frame that carries the echo
- **THEN** the window is drawn with it

#### Scenario: No answer in time
- **WHEN** the comparison gives no answer in time or fails
- **THEN** the window is drawn
