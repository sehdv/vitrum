Goal: Read a picture file and the wallpaper
Owns: src/wallpaper.rs, tests/selfcheck_wallpaper.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sources
Read first: openspec/changes/backdrop-sources/design.md and specs/backdrop-sources/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.
Callers: Cargo.toml (windows features Win32_Graphics_Imaging and what WIC needs), src/lib.rs
Needs: unit 01 (BackdropImage).

## Interfaces
Produces: `impl BackdropImage { pub fn from_file(path: &Path) -> Result<Self, CaptureError>; pub fn desktop_wallpaper() -> Result<Self, CaptureError> }`

## Behaviour
- from_file decodes the first frame through WIC (IWICImagingFactory, format converter to 32bppBGRA) and hands it to from_bgra. A picture with a side above 4096 is scaled down by WIC to 4096 first, aspect ratio kept: the backdrop is blurred, and memory stays bounded.
- COM: initialise the calling thread as src/wgc.rs:411 does and accept a thread that already chose another mode. Never uninitialise what was not initialised here.
- desktop_wallpaper: SystemParametersInfoW(SPI_GETDESKWALLPAPER). With an empty path (plain colour) use GetSysColor(COLOR_DESKTOP) as a solid picture.
- Errors are returned, never a panic: missing file, a text file, a truncated BMP. A cut-off PNG, JPEG or GIF may load with a part missing, at its full size, since Windows decodes it so. A path with non-ASCII letters must work.
- A picture whose header claims more than 268,435,456 pixels (16384 x 16384) returns Err before anything is decoded, so a tiny file cannot stall the caller.
- Tests write their pictures themselves (BMP bytes by hand) into the test's temp folder. The test of desktop_wallpaper may only check that it gives a picture or an error, since CI machines differ.

Check: `cargo test -p vitrum --test selfcheck_wallpaper`
Expected size: about 110 lines plus tests.
