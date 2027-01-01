Goal: Describe navigation and toolbars to screen readers
Owns: src/access_navigation.rs, tests/selfcheck_access_navigation.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

Read units/08-containers.md for the rules and src/access_choices.rs for the style.

Controls: sidebar and navbar (Navigation; parts Buttons, current entry aria_current), breadcrumb (Navigation of Links), command bar (ListBox of options), floating toolbar, dock (Toolbar of Buttons), carousel (Group of Tabs), tree row (TreeItem with level, selected, expanded), status bar (Toolbar of Buttons for its clickable pills), title bar (TitleBar with 3 Buttons).

The approved test spec for all three parts: roles as in the ARIA patterns; a Button never carries selected (aria_current for the current entry, toggled for play); an expandable node offers Expand or Collapse next to Click; every action offered must work through a Windows pattern (model: windows_can_press_whatever_offers_a_click in tests/selfcheck_access_choices.rs); closed overlays are hidden; Focus only where on_key exists; access_item past the end and at usize::MAX gives None; never a panic or a non-finite number; every node goes through AccessTree::set and an accesskit_consumer tree. The modal flag only on an open GlassModal.
The getters come from units 08-getter-*. Files below src/ use .expect(..), never .unwrap().

Check: `cargo test -p vitrum --test selfcheck_access_navigation`
Expected size: about 140 lines plus tests
