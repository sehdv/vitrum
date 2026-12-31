## ADDED Requirements

### Requirement: Lenses survive a renderer
From one attach to the next, the engine SHALL show every lens that was set and not taken away, whichever renderer the window has. A new attach starts without lenses.

#### Scenario: Set before the renderer exists
- **WHEN** a lens is set while the window has no renderer
- **THEN** the first frame of the next renderer shows it at its place, without a fade or a move

#### Scenario: Rebuilt renderer
- **WHEN** the renderer is made anew after an error, a sleep or a change of monitor
- **THEN** all lenses are there again, and those taken away are not
