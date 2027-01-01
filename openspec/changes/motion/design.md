## Decisions

1. **Time comes from step(dt).** `PointerEvent` has no timestamp, so velocity is measured from the positions seen between steps.
2. **Closed forms, not per-frame multiplication.** Momentum after t ms: velocity v0 r^t, distance v0 (r^t - 1) / ln r (velocity in px per ms). The result does not depend on the frame rate.
3. **Rates 0.998 (normal) and 0.99 (fast) per ms.** Source: preetsuthar.me/writing/the-maths-of-ios-scrolling.
4. **Rubber band** b(x) = d (1 - 1 / (0.55 x / d + 1)) for overshoot x and viewport d: slope 0.55 at the edge, never beyond d.
5. **Bounce uses Spring1D** with the velocity carried over.
6. **No generic animation graph.** Keyframes are a plain list of time, value and easing.
