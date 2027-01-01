# Spec Delta

## Purpose
Textured glass types: the relief patterns a look can carry, how they are bounded, configured and animated, and the presets built on them.

## ADDED Requirements

### Requirement: Surface relief patterns
A look SHALL carry one pattern of Smooth, Fluted, Reeded, CrossReeded, Prismatic, Diamond, Hammered, Pebbled, Seeded, Rain or Antique with a scale in pixels, a depth of 0 to 1 and an angle in degrees. Non-finite or out-of-range values SHALL be replaced by finite bounded ones.

#### Scenario: Distinct patterns
- **WHEN** two different non-smooth patterns render over the same detailed backdrop
- **THEN** the images differ from each other and from Smooth

#### Scenario: Zero depth
- **WHEN** any pattern has depth 0
- **THEN** the image equals the Smooth image

### Requirement: Accessibility keeps surfaces flat
With high contrast on or transparency off, the effective look SHALL use the Smooth pattern.

#### Scenario: High contrast
- **WHEN** a Fluted look is resolved with high contrast on
- **THEN** its pattern is Smooth

### Requirement: Pattern transitions do not jump
Changing between two patterns SHALL fade the old relief to depth 0 before the new one appears.

#### Scenario: Fluted to Hammered
- **WHEN** the transition is halfway
- **THEN** the relief depth is 0 and depth changes continuously on both sides

### Requirement: Text configuration
Pattern, scale, depth and angle SHALL survive writing a look to text and parsing it back, and unknown pattern names SHALL leave the look unchanged.

#### Scenario: Round trip
- **WHEN** a Reeded look is formatted and parsed
- **THEN** the same relief comes back
