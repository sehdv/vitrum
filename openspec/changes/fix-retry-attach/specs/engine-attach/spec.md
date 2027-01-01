## ADDED Requirements

### Requirement: A failed attach is tried again
While a window lives and is not detached, the engine SHALL keep trying to give it a renderer after a failed attach, whatever the error was, and never more often than the recovery delays allow.

#### Scenario: The cause goes away
- **WHEN** an attach fails because another renderer holds the window, and that renderer is then dropped
- **THEN** the window gets its glass without a new attach, with the options and lenses last asked for

#### Scenario: The cause stays
- **WHEN** every attempt fails with an error that is not a known recoverable one
- **THEN** the status is Fallback between the attempts, and other windows keep drawing

#### Scenario: The window is gone
- **WHEN** the window was destroyed or is detached
- **THEN** no further attempt is made
