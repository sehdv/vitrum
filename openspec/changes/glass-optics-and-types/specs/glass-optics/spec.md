# Spec Delta

## Purpose
How the glass shader bends, frosts and samples the live backdrop at the rim and in the interior of a surface or lens.

## ADDED Requirements

### Requirement: Sharp refracting rim over a frosted interior
The shader SHALL reduce frost toward the rim in proportion to refraction, and SHALL keep the interior frost unchanged.

#### Scenario: Frosted look with strong refraction
- **WHEN** a frosted look with refraction 1.0 covers fine high-contrast stripes
- **THEN** local contrast in the rim band is higher than in the interior

#### Scenario: No refraction
- **WHEN** refraction is 0
- **THEN** the rim is as frosted as the interior

### Requirement: Outward Snell displacement
The rim SHALL sample along the outward normal by the exact Snell deviation for index 1.5, and no displacement SHALL exceed 24 px.

#### Scenario: Colour just outside the shape
- **WHEN** a clear surface with refraction 1.0 ends next to a differently coloured area
- **THEN** that colour is visible inside the rim and absent from the interior

### Requirement: Sampling beyond the window
Sharp samples SHALL be bounded by the captured texture and not by the window.

#### Scenario: Window in the middle of a monitor
- **WHEN** the rim samples past the window edge
- **THEN** it reads the captured pixels that lie there
