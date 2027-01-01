# State on 2026-12-30, 17:50 UTC

Every builder was stopped in mid-work. Uncommitted source files may hold a deliberately wrong version from a builder's own attack. Do not commit one without reading the diff and running its tests.

| Worktree | Uncommitted | Next |
|---|---|---|
| feat-liquid-shapes | src/hlsl_sources.rs, src/glass_shader.rs, src/tests/selfcheck_merge.rs | units/04b: outline test by step refinement (section Limits), then glass_shader:: |
| feat-motion | src/spring.rs, tests/selfcheck_spring_rest.rs | units/08-spring-rest |
| feat-keyboard | accordion, pagination, rating, switch, tab_strip, tabs and their selfcheck_key_ tests | units 04, 11, 13 to 16; test specs were approved |

Open after that: the unticked tasks in each tasks.md, and units/42-close-tab once tab_strip is committed.

Settled for units in progress:
- switch: on three or more options on_key steps and wraps like on_key_multi; an unchanged selection returns None.
- pagination: page keys move one page; Home and Left on page 0 align the pill through go_to and return None, the same at the other end.
- tab_strip: a key landing on the selected tab returns None; Delete on a lone tab returns None.

Fixes made after a builder's own attack, for the later break-it run:
- motion: src/scroll.rs set_extent leaves running glides alone; bounce cap halved
- keyboard: src/components/range_slider.rs:103-111 snap within 1e-6 of an end; src/focus.rs:236-239 tab with nothing registered; src/components/stepper.rs:70-87 page arithmetic on huge ranges; key during a held press
- src/components/avatar_ring.rs step: the step that ends the pulse returns true
- src/components/context_bar.rs on_key: aims at the slot middle, not the action rect (many actions on a narrow bar)
