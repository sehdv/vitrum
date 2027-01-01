# Backdrop sense

## Why
vitrum already knows which parts of the screen changed and what lies behind each window, and throws that away. An app could use it: a label that keeps its contrast, a panel that notices when a video stops, glass that does not flicker over a film.

## What changes
- **Watches**: an app names a rectangle in its window and hears when what lies behind it changes, and when it has been still for a while.
- **Backdrop grid**: 16 x 9 cells with brightness, colour and busyness; from it, readable text colour per label and the calmest spot for a panel.
- **Calm glass**: the backdrop follows slowly, or stands still, so moving content behind the glass does not distract.

## Privacy
Only the app's own window area is measured. Nothing is written to disk or sent; the grid has 144 averages, no picture.

## Not in this change
- Data hidden in the glass surface (needs a visibility test first), blocking of private windows.
