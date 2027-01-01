Goal: a C# program shows vitrum glass in its own window
Owns: examples/csharp/Program.cs
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-integrations
Read first: openspec/changes/integrations/design.md, crates/vitrum-capi/include/vitrum.h, crates/vitrum-capi/csharp/Vitrum.g.cs, crates/vitrum-capi/Cargo.toml (name and kind of the library), one Rust example in examples/ for the window style the glass needs.
Do not touch: anything else in the repo. Files a compiler makes go to the target folder, never next to the source.

## Behaviour
- Plain Win32, no other library. One popup window with the glass, on a 1024 x 768 screen too. It checks vitrum_abi_version, starts the engine, attaches with a preset, then every 3 s goes on: next preset, own look (tint and blur), a lens, liquid corners, film effect; the pointer lights the glass. Esc or closing the window ends it. --seconds N ends it after N s; anything else on the command line: a line on how to use it, exit code 2.
- Every result code is checked; an error prints its name and where, and gives exit code 1. The engine is freed before the window is destroyed. The window takes part in high DPI.
- Written to be copied by a beginner: short, a comment only where something is not obvious. The build command stands at the top of the file.
- A project file examples/csharp/Glass.csproj beside it: no package from outside, takes in Vitrum.g.cs by link, nullable and warnings as errors.

## Check
- dotnet build with the output under target\\csharp-example (SDK 9.0 is installed), no warnings.
- Do not open the window yourself; the lead has it run and looked at. Say what you could not check.
Expected size: about 170 lines.
Stop rule: report a wrong or unclear spec, or a fault in the header, instead of working around it.
