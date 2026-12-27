# Sevyn Codecs — Specification

**Replaces:** H.264 / HEVC / AAC patent pools, Bink (per-platform fees), OpenH264 outside Cisco's grant
**Status:** Planned — AV1 + Opus first-class across SevynOS media and game cutscenes
**Size:** M
**Sequence:** With SevynOS Browser/media work; engine adopts when streamed media lands.

## Principle

> "Anything that needs a license, we make an open-source to replace it."
> — "and make it better." — Kevon Porter, 2026-12-26

The open replacement is the deliverable, never the licensed integration.
"Better" means measurably better on named axes in the proof criteria,
with the trailing axis stated honestly and a plan to close it.

## Better axis

~30% smaller files than HEVC/VP9-class at equal quality (AV1), Opus beats AAC at low bitrate, $0/unit, one codec for cutscenes + streaming + screen recording, HDR + alpha.

## Trailing axis

Software AV1 decode cost on weak hardware (dav1d 1080p60 is fine dual-core AVX2; 4K is heavy), Bink's tiny fast decoder. Residual AV1 patent-claim risk stated honestly: royalty-free by design, not litigation-proof.

## Approach

- **AV1 + Opus first-class everywhere:** dav1d (BSD) software decode + VA-API hardware path, VP9 fallback for old GPUs.
- Add AV1 decode to the SevynOS GStreamer/WPE set so Browser stops falling back to H.264; drop faad (GPL + patents); OpenH264 only as Cisco's own binary or not at all — Cisco's patent grant covers only Cisco-built binaries, self-built is outside the umbrella.
- **Game cutscenes:** AV1/Opus with a game-tuned encoder preset (fast seek, short GOP) replacing Bink.

## Proof criteria

- Browser AV1 playback path on GF65-class hardware (YouTube AV1 without H.264 fallback).
- Cutscene comparison: published VMAF/bitrate curves vs H.264/HEVC/Bink-class encodes.
- Decode-cost table per device tier, feeding the adaptive runtime.

## Refused shortcuts

- No licensed SDK, binary blob, or hosted service as a load-bearing path.
- No approximation labeled as the real technique; honest partials are
  labeled with their limits.
- No silent quality degradation: adaptive tiers are declared, measured,
  and published.
- No copied licensed code, assets, models, weights, or text. Original
  work and genuinely open libraries only, with provenance recorded.

## Relation to Sevyn Engine / SevynOS

This replacement serves the Sevyn Engine AAA roadmap (God of War /
GTA-class capability) and the adaptive-runtime commitment: same game
package, any machine, no lock-in, resolution and quality decided
automatically from measured device capability. A system is not done
until it exposes quality knobs to the adaptive layer and holds its tier
budgets on more than the reference machine.
