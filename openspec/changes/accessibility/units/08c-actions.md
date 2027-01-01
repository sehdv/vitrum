Goal: Describe buttons and cards to screen readers
Owns: src/access_actions.rs, tests/selfcheck_access_actions.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

Read units/08-containers.md for the rules and src/access_choices.rs for the style.

Controls: button (Button), fab (menu Button with MenuItem parts), search pill (disclosure Button), accordion (Group of Buttons with expanded), media card (Group with a play button and a slider), mini player (Group with a play button and a progress bar), avatar ring (by what it reacts to).

The approved test spec for all three parts: roles as in the ARIA patterns; a Button never carries selected (aria_current for the current entry, toggled for play); an expandable node offers Expand or Collapse next to Click; every action offered must work through a Windows pattern (model: windows_can_press_whatever_offers_a_click in tests/selfcheck_access_choices.rs); closed overlays are hidden; Focus only where on_key exists; access_item past the end and at usize::MAX gives None; never a panic or a non-finite number; every node goes through AccessTree::set and an accesskit_consumer tree. The modal flag only on an open GlassModal.
The getters come from units 08-getter-*. Files below src/ use .expect(..), never .unwrap().

Check: `cargo test -p vitrum --test selfcheck_access_actions`
Expected size: about 130 lines plus tests
