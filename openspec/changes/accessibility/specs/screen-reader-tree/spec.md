## ADDED Requirements

### Requirement: Controls describe themselves
Every control that takes keys SHALL give an accessibility node with its role, its label and its present state.

#### Scenario: Slider
- **WHEN** a slider from 0 to 1 stands at 0.4
- **THEN** its node has the slider role, value 0.4, minimum 0 and maximum 1

#### Scenario: State changes
- **WHEN** a checkbox is ticked
- **THEN** the next node says it is ticked

### Requirement: A window offers its controls to Windows
The system SHALL offer the collected nodes of a window through UI Automation, with positions, order and focus.

#### Scenario: A screen reader asks
- **WHEN** a UI Automation client reads the window
- **THEN** it finds each control with name, role, value and rectangle

#### Scenario: Window already visible
- **WHEN** the adapter is made for a window that is already shown
- **THEN** an error is returned and nothing panics

### Requirement: Actions reach the app
The system SHALL hand actions requested by assistive technology to the app with the id of the control.

#### Scenario: Press from a screen reader
- **WHEN** the client invokes a button
- **THEN** the app's handler gets that button's id and the click action
