# Integrations

## ADDED Requirements

### Requirement: Window handles
With the feature on, the crate SHALL take the window handle from any type that implements `HasWindowHandle`.

#### Scenario: Not a Win32 window
- **WHEN** the type has no Win32 handle, or gives an error
- **THEN** the result is None, with no panic

### Requirement: C interface
The DLL SHALL let a C or C# app start the engine, attach a window with a look, change it, and stop.

#### Scenario: Wrong use
- **WHEN** a pointer is null, a size is unknown or a name does not exist
- **THEN** the call returns an error code, and the engine keeps working

### Requirement: Generated files are current
CI SHALL fail when the header or the C# file does not match the source.
