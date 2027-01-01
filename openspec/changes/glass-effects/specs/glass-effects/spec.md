# Glass effects

## ADDED Requirements

### Requirement: Off by default
The engine SHALL draw a window without effects exactly as before.

#### Scenario: No effects
- **WHEN** a window has `GlassEffects::default()`
- **THEN** every pixel is the same as without this change, and no extra frame is drawn

### Requirement: Thin film
A window with `film` above 0 SHALL show colours that depend on the film thickness and on the distance from the edge.

#### Scenario: Black and white backdrops
- **WHEN** the backdrop is black, or white
- **THEN** the film's colours are visible, and each channel stays in 0..1

### Requirement: Water light
A window with `caustics` above 0 SHALL show a net of bright lines without changing the mean brightness of a mid-grey backdrop by more than 10 %.

### Requirement: Movement
Effects SHALL move only when `speed` is above 0, and SHALL loop without a jump.

#### Scenario: Still effects
- **WHEN** `speed` is 0, no grain moves and nothing behind the window changes
- **THEN** no frame is drawn

#### Scenario: Bad values
- **WHEN** a value is not finite or out of range
- **THEN** it is replaced by its default or limited, and never reaches the shader
