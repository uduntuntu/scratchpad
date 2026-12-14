# misty-displays

A single-run Rust CLI for X11/RandR display configuration and per-display
wallpapers. Requires access to the running X session, `xrandr`, and `feh`
(for wallpapers). Verified display changes are logged using `logger`. No daemon, i3 configuration changes, or host-specific
connector assignments.

## Build and use

```sh
cargo build --release
target/release/misty-displays --inspect
target/release/misty-displays --print --grid
target/release/misty-displays --dry-run
target/release/misty-displays --setup
target/release/misty-displays
```

The first build resolves dependencies and updates Cargo.lock.

| Option | Behavior |
| --- | --- |
| No arguments | Reconcile, apply native modes, verify, save, restore cached wallpapers |
| `--inspect` | Read live RandR state, including EDID and stale active CRTCs |
| `--print` | Draw current pixel geometry; with an edit or dry run, draw planned geometry |
| `--grid` | Show the logical grid and offline entries |
| `--dry-run` | Calculate and display the plan without changing X11 or configuration |
| `--setup` | Apply and save without changing wallpapers |
| `--wallpaper` | Refresh wallpapers for current active displays; add `--display ID` to refresh one |
| `--verbose` | Show commands and configuration path |
| `--config PATH` | Use a different configuration file |

`--inspect`, `--print`, and `--grid` are read-only when used without
an action or edit. A dry run is also read-only.

Select a display by its current connector name, EDID serial, or full EDID
identity from `--inspect`. Grid coordinates are logical cells, not pixels.
For example (replace connector names with those shown by `--inspect`):

```sh
misty-displays --display DP-2 --rotate left --align bottom left --dry-run
misty-displays --display DP-2 --rotate left --align bottom left --setup
misty-displays --display DP-0 --align top left --setup
misty-displays --display DP-2 --align center left --dry-run
misty-displays --display DP-2 --move up --dry-run
misty-displays --display DP-0 --move top DP-4 --align center down --dry-run
misty-displays --display DP-4 --primary --setup
```

Move directions: left, right, top (up), bottom (down). With no reference,
move one cell from the selected display's current position. With a reference
display, move directly to the adjacent cell in the specified direction
relative to that display. The reference uses the same connector, serial or
full EDID identity selectors as `--display`. Either form swaps with the
target cell's occupant, including an offline display; an empty target is a
regular move.
Alignments use top/center/bottom with left/right neighbors,
and left/center/right with up/down neighbors. Defaults: top and left.
Rotation values: normal, left, right, inverted.

## Configuration and geometry

On first use the program imports touching active rectangles into a logical
grid, using supported existing edge/center alignments where possible. Other
existing offsets are normalized to the default alignment. Separate components
and newly connected displays are appended. Ambiguous overlapping or conflicting
import geometry is rejected. Successful setup saves a TOML file at
`$XDG_CONFIG_HOME/scratchpad/misty-display` (default
`~/.config/scratchpad/misty-display`). EDID vendor, product, and serial form a
stable identity; missing or duplicate identities are rejected rather than
guessing. Stored connector names are only convenient selectors.

Offline displays retain their logical cells, rotation and alignment settings.
Only connected displays participate in pixel geometry; empty/offline cells
do not create pixel gaps. Stale active disconnected outputs are disabled.
The preferred primary is retained when offline, with a connected fallback.

The layout solver joins consecutive connected cells in rows and columns.
For otherwise disconnected diagonal components, the nearest logical cell
provides an attachment, with vertical precedence on equal distances.
Inconsistent alignment constraints or overlapping calculated rectangles are
rejected before applying a change.

Each connected output uses its RandR preferred native mode and identity
transform. No resampling or scaling is requested. Configuration is saved
only after the applied modes, transforms, positions, rotation and primary
have been checked against RandR. A failed wallpaper update does not roll back
a successful display setup. Configuration holds no runtime command-output
cache.

## Wallpapers

Normal display setup restores existing wallpaper assignments without
network access, random selection, or changes to the image cache. If an active
display has no cached assignment or its file is missing, the current
wallpapers are left unchanged and the user is prompted to use
`--wallpaper`. The `--setup` flag skips wallpaper restoration entirely.

Only an explicit `--wallpaper` action selects new images.
The preferred source is [NASA EPIC Daily Blue Marble](https://epic.gsfc.nasa.gov/about/api).
Using the system `curl`, the application reads the latest available date's
metadata and downloads the newest distinct natural-color PNGs, one per
active display. If metadata or any required download fails, the whole refresh
uses the local fallback collection. No NASA API key is required.
Image credit: NASA EPIC Team.

The default fallback directory is `/usr/share/backgrounds/gnome/`; change
`wallpaper_dir` in TOML to use another directory. Eligible local files must
measure at least 512 pixels along both axes. If there are too few images,
duplicates are allowed with a warning.

Current wallpaper files are stored in the `misty-displays/` directory beside
the configuration file (normally `~/.config/scratchpad/misty-displays/`).
Each display stores its current cached filename and source in the TOML file.
Offline displays retain their assigned images. Superseded cache files owned
by the application are removed after the new configuration is saved.
The `feh` image argument order is obtained from Xinerama's actual rectangles.

```sh
misty-displays --wallpaper --verbose --dry-run
misty-displays --wallpaper --verbose
misty-displays --display DP-0 --wallpaper --verbose --dry-run
misty-displays --display DP-0 --wallpaper
```

A single-display refresh selects only one new image and reapplies the
other displays' existing cached files. Initialize the cache with an all-display
refresh before the first single-display refresh. A targeted refresh prefers
an image not already assigned to an active display. Wallpaper-only commands
update the cached-image assignments without changing the RandR geometry.
A wallpaper dry run fetches only metadata, without writing images or settings.

## System logging

After a successful RandR apply and verification, the program writes a
`user.info` syslog message with the tag `misty-displays` for each output whose
active geometry, orientation, primary status, or native-mode status changed
during that invocation. Each message contains the old and new state,
including activation and deactivation. EDID serial numbers are not logged.
Read-only commands, dry runs, and unchanged geometry do not emit these
messages. Logging failures are reported to stderr without preventing
configuration persistence.

On systemd systems, follow the messages with:

```sh
journalctl -t misty-displays -f
```
