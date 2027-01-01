# Retry an attach that failed

## Why
When the first attach of a window fails with an error outside the seven codes of is_recoverable_error, the engine reports Fallback and forgets the window. It stays without glass until the app attaches it again, also when the cause was gone a moment later, such as another renderer that still held the window.

## What
The engine keeps every live window whose attach failed and tries again with the delays it already uses for a lost device. Fallback still tells the app that there is no glass now; it no longer means never.

## Limit
A window that can never have glass costs one attempt about every 3 seconds.
