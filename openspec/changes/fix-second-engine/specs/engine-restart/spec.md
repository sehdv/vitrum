## ADDED Requirements

### Requirement: An engine can follow another
The system SHALL let an app drop a `GlassEngine` and create another in the same process, any number of times, also on other threads and with no engine alive in between.

#### Scenario: One after the other
- **WHEN** an engine that has captured the screen is dropped and a new one is attached to a window
- **THEN** the new one captures and the process keeps running
