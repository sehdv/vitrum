## ADDED Requirements

### Requirement: Momentum
After release, movement SHALL continue at the pointer's last velocity and slow down independently of the frame rate.

#### Scenario: Frame rates
- **WHEN** the same flick runs at 30 and at 240 frames per second
- **THEN** both come to rest within 1 px of each other

#### Scenario: Held still
- **WHEN** the pointer rests for 100 ms before release
- **THEN** there is no momentum

### Requirement: Limits
Dragging past a limit SHALL meet growing resistance and SHALL spring back to the limit after release.

#### Scenario: Far past the end
- **WHEN** content is dragged any distance past its end
- **THEN** it never moves more than one viewport past the limit and returns exactly to it

### Requirement: Keyframes and stagger
A track SHALL pass exactly through its values at its times, and stagger SHALL give each element of a group its own delay.

#### Scenario: On a keyframe
- **WHEN** a track is read at the time of a keyframe
- **THEN** it returns that keyframe's value

### Requirement: Press deformation
A pressed button SHALL lean towards the touched point and return to its shape on release.

#### Scenario: Touch at the right edge
- **WHEN** a button is pressed near its right edge
- **THEN** its lens moves to the right by a few px and its hit area stays the same

### Requirement: Carousel swipe
The carousel SHALL follow a horizontal drag and settle on a page chosen from position and velocity.

#### Scenario: Short fast flick
- **WHEN** the pointer flicks left by less than half a page
- **THEN** the next page becomes active

#### Scenario: Clicks as before
- **WHEN** an indicator dot or a side zone is clicked without dragging
- **THEN** the carousel behaves as before
