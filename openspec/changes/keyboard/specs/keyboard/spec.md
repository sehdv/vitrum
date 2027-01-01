## ADDED Requirements

### Requirement: Focus order
Tab SHALL move focus to the next registered element and Shift+Tab to the previous one, wrapping at the ends.

#### Scenario: Last element
- **WHEN** the last element has focus and Tab is pressed
- **THEN** the first element gets focus

### Requirement: Focus trap
While a trap is active, focus SHALL stay among its elements and SHALL return to the earlier element when it ends.

#### Scenario: Dialog closes
- **WHEN** a dialog's trap ends
- **THEN** the element focused before it has focus again

### Requirement: Focus ring
The focused element SHALL be outlined by a ring after keyboard use and not after pointer use.

#### Scenario: Pointer then keyboard
- **WHEN** a pointer press is followed by Tab
- **THEN** the ring appears at the newly focused element

### Requirement: Controls answer keys
Every interactive control SHALL offer by key what its pointer handling offers, with the same return value.

#### Scenario: Slider
- **WHEN** Right is pressed on a slider at 0.50
- **THEN** its value is 0.51 and that value is returned

#### Scenario: Unused key
- **WHEN** a control gets a key it does not use
- **THEN** its state and its lens stay the same
