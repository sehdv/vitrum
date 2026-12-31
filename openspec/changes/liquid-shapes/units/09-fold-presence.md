Goal: Let the soft folds of the relief fade with the presence, without a jump
Owns: src/hlsl_sources.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-liquid-shapes
Read first: src/hlsl_sources.rs (ps_glass, the block with `fold`), src/tests/selfcheck_soft_folds.rs, src/tests/selfcheck_presence.rs.
Do not touch: any committed test. No git command that changes something: a merge of feat/glass-optics is in progress in this worktree on purpose, and the lead commits it.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap().

## Facts
- The merge brings two features together. Presence (0..1, `liquid.w`) scales the relief shift; the fold blurs where neighbouring relief shifts are far apart.
- As merged, `relief` already holds the factor presence, and the fold comes from it. All soft_folds tests pass, and presence_has_no_jumps (pattern 1, step 0.001 to 0.021: 30, limit 24) and attack_steps_over_looks_and_gradient fail: at a crease with a large gradient the fold goes from 0 to 1 within one small step of the presence.
- Measuring the fold on the full relief and multiplying by the presence breaks relief_shift_is_scaled_once: a pane at presence m must equal a pane at presence 1 whose depth (`surface.z`) is multiplied by m. So the fold may depend on depth and presence only through their product.
- selfcheck_soft_folds.rs removes the exact line FOLD_LINE from the shader to get the old one, so that line stays as it is, and a line after it must leave a fold of 0 at 0.

## Behaviour
- Add a gentle upper bound to the fold that grows with `surface.z * presence`, for instance `fold = min(fold, saturate(K * surface.z * presence))` after FOLD_LINE, with K so large that every preset with a relief at full presence draws exactly what it draws now.
- If no K meets both, find another function of the same product. Do not change a limit or a test.

## Tests
All tests in glass_shader:: pass unchanged. Add one small test in src/tests/selfcheck_fold_presence.rs (declared in src/glass_shader.rs next to its siblings): every preset with a relief draws bit for bit the same at presence 1 with and without the new line; and over 200 even steps of presence, for each pattern at full depth, no step is larger than a limit you state.

Check: `cargo test -p vitrum --lib glass_shader::`
Expected size: 2 lines plus tests
