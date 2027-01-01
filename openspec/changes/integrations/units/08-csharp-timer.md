Goal: the C# example steps every 3 s and at no other time
Owns: examples/csharp/Program.cs
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-integrations
Do not touch: anything else.

## The fault (seen in a real window)
About 0.8 s after the start one extra step comes, so the first look hardly shows and a later step lasts only 0.7 s. Program.cs seems to take any WM_TIMER with id 1, also one of another window of the thread (the glass library or Windows).

## Behaviour
- Only the example's own timer on its own window makes a step: check the window, and use an id nobody else takes. Look at examples/c/glass.c: if it can have the same fault, say so.
Check: the dotnet build command at the top of the file (output under target)
Expected size: a few lines.
Stop rule: report a wrong or unclear spec instead of guessing.
