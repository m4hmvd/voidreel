# Local patches to rune-media-av

Copied from https://github.com/anomalyco/rune at rev `a7d992412fea7099612f56abfa0741921b1bfd36`
(`crates/rune-media-av`, MIT License; see `LICENSE-rune`). voidreel uses it through
`[patch."https://github.com/anomalyco/rune"]` in the top-level `Cargo.toml`. Its sibling Rune
crates still come from git at the same rev, so there is one copy of each.

## Sound at speeds other than 1x on Windows

Upstream, the Windows video player fades sound out whenever the speed isn't exactly 1x
(`video/windows/audio.rs` only took the clock when `rate == 1`). This patch:

- adds `src/video/stretch.rs`, a pitch-preserving WSOLA time-stretcher (40 ms Hann grains,
  ±12 ms alignment search), with tests;
- adds `Feed::fill_at` in `src/video/playout.rs`, which plays sound at the clock's speed through
  the stretcher and reports no drift, so pictures keep the clock at other speeds; at 1x it is
  the original `Feed::fill`;
- lets `src/video/windows/audio.rs` keep its stream running at speeds in `0.2..=4.0` and call
  `fill_at`.

Manifest changes: workspace inheritance replaced with explicit values, sibling crates pointed at
git, and integration tests (which need the whole Rune repository's fixtures) removed.
Some unit tests also read fixtures from the Rune repository and fail here for that reason alone.

Run this crate's tests on their own with `cargo test --manifest-path vendor/rune-media-av/Cargo.toml --lib --release -- stretch`.

To drop the patch, delete this folder and the `[patch]` section.
