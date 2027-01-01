## ADDED Requirements

### Requirement: Default draws today's image
A window whose liquid parameters were never set, or are set to the default, SHALL render the same image as before this change.

#### Scenario: Default parameters
- **WHEN** a window with lenses renders with default liquid parameters
- **THEN** every pixel equals the image rendered without them

### Requirement: Lenses merge
Lenses in the chosen slots SHALL join into one shape when their distance is below the merge distance, with one continuous rim.

#### Scenario: Two lenses close together
- **WHEN** two merging lenses are 8 px apart and the merge distance is 32 px
- **THEN** the point midway between them is covered by lens glass

#### Scenario: Far apart
- **WHEN** two merging lenses are farther apart than the merge distance
- **THEN** each looks as it does without merging

#### Scenario: Fading in over a solid lens
- **WHEN** a merging lens at low opacity overlaps one at full opacity
- **THEN** no pixel of the solid lens becomes less opaque

#### Scenario: Lens outside the group
- **WHEN** a lens is not in the chosen slots
- **THEN** it is drawn as its own layer in slot order

### Requirement: Corner shapes
A pane SHALL accept one radius per corner, and lenses SHALL accept a squircle power.

#### Scenario: One square corner
- **WHEN** the radii are 24, 24, 0 and 24
- **THEN** only the third corner is square and the outline has no step where quadrants meet

### Requirement: Frost gradient
Frost SHALL rise from none at a start point to the look's frost at an end point.

#### Scenario: Top to bottom
- **WHEN** the gradient runs from the top edge to the bottom edge
- **THEN** the backdrop is sharp at the top and fully frosted at the bottom

### Requirement: Presence
Presence SHALL scale bending, frost, tint, relief, highlights, lenses and shadow together, and SHALL be animated by a spring.

#### Scenario: Gone
- **WHEN** presence is 0
- **THEN** the window is fully transparent

#### Scenario: Almost gone
- **WHEN** presence is just above 0
- **THEN** the pane shows the backdrop unchanged within rounding

#### Scenario: Display change
- **WHEN** the window moves to another monitor
- **THEN** its liquid parameters still apply

### Requirement: Bad input is harmless
Non-finite or out-of-range values SHALL be replaced or bounded and SHALL NOT reach the shader.

#### Scenario: Not a number
- **WHEN** any liquid value is NaN or infinite
- **THEN** that value falls back to its default
