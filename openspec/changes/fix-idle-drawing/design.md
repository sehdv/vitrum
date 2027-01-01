# Design

1. **Only the echo is compared.** An echo candidate is the first or a later frame after our own present whose changed areas in reach of the window all lie inside the rectangle we presented. Any other change draws at once, as before, without a comparison.
2. **The list cannot decide.** A real change under the glass lies inside the same rectangle, so the pixels decide: the captured region behind the window with its blur margin against a copy of the region that was drawn last.
3. **The graphics card compares.** A pass draws the region and discards every equal pixel, inside an occlusion query of the kind "any sample passed". Nothing is read back but one yes or no. Waiting for it is bounded; no answer in time counts as changed.
4. **The copy is taken only when a present follows**, so a window at rest costs one comparison and then nothing.
5. **Left out:** two glass windows over each other that mirror each other's change, which are real changes.
