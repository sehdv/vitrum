## Why

Glass that follows a finger needs momentum, resistance at the ends and a response to where it is touched. Today every movement is a spring towards a fixed target: the carousel jumps on a click and cannot be swiped, and a pressed button only shrinks.

## What Changes

- Pointer velocity, momentum that slows down like touch scrolling, and rubber-band resistance.
- A scroller for one axis that combines dragging, wheel, momentum and bounce.
- Keyframe tracks and stagger delays.
- A press deformation that swells and leans towards the touch point; buttons use it.
- The carousel can be swiped and flicked.

## Capabilities

### New Capabilities
- `motion`: movement of glass elements after input.

### Modified Capabilities

## Impact

New modules `momentum`, `scroll`, `keyframes`, `press`; `GlassButton` and `GlassCarousel` change behaviour. No shader, engine or dependency change.
