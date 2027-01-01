## ADDED Requirements

### Requirement: Picture backdrop
The renderer SHALL draw glass over a picture without starting a screen capture.
#### Scenario: At rest
- **WHEN** neither the window, the look nor the picture changes
- **THEN** no frame is drawn
#### Scenario: Aspect ratio
- **WHEN** the window's shape differs from the picture's
- **THEN** the picture covers the window, centred, without being stretched

### Requirement: The app's own texture
The renderer SHALL draw glass over a Direct3D 11 texture on the app's device and SHALL NOT write to it.
#### Scenario: Changed texture
- **WHEN** the app calls backdrop_changed()
- **THEN** the next render_frame draws the new content

### Requirement: Fallback picture
The engine SHALL use the fallback picture, if one is set, for a window that cannot be captured.
#### Scenario: No capture on this system
- **WHEN** capture fails for good and a fallback picture is set
- **THEN** the window shows glass over the picture and its status is Running
#### Scenario: None set
- **WHEN** capture fails for good and no fallback picture is set
- **THEN** the status is Fallback, as before
