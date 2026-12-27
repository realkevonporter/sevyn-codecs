# Sevyn Codecs

AV1 + Opus media stack replacing H.264/HEVC/AAC/Bink patent-pool paths — royalty-free, ~30% smaller. Part of SevynOS / Sevyn Engine.

> "Anything that needs a license, we make an open-source to replace it."
> — "and make it better."
> — Kevon Porter, 2026-12-26

> "With this approach, we can have SevynOS as a beacon of hope in the gaming
> space, open, play our games on any machine, no lock-in."
> — Kevon Porter, 2026-12-26

**Replaces:** H.264 / HEVC / AAC patent pools, Bink (per-platform fees), OpenH264 outside Cisco's grant
**Status:** Planned — AV1 + Opus first-class across SevynOS media and game cutscenes

## Better, measurably

~30% smaller files than HEVC/VP9-class at equal quality (AV1), Opus beats AAC at low bitrate, $0/unit, one codec for cutscenes + streaming + screen recording, HDR + alpha.

**Trails today:** Software AV1 decode cost on weak hardware (dav1d 1080p60 is fine dual-core AVX2; 4K is heavy), Bink's tiny fast decoder. Residual AV1 patent-claim risk stated honestly: royalty-free by design, not litigation-proof.

## Approach

- **AV1 + Opus first-class everywhere:** dav1d (BSD) software decode + VA-API hardware path, VP9 fallback for old GPUs.
- Add AV1 decode to the SevynOS GStreamer/WPE set so Browser stops falling back to H.264; drop faad (GPL + patents); OpenH264 only as Cisco's own binary or not at all — Cisco's patent grant covers only Cisco-built binaries, self-built is outside the umbrella.
- **Game cutscenes:** AV1/Opus with a game-tuned encoder preset (fast seek, short GOP) replacing Bink.

## Proof criteria

- Browser AV1 playback path on GF65-class hardware (YouTube AV1 without H.264 fallback).
- Cutscene comparison: published VMAF/bitrate curves vs H.264/HEVC/Bink-class encodes.
- Decode-cost table per device tier, feeding the adaptive runtime.

## Program rules

1. The open replacement is the deliverable. Licensed integration is not
   planned; any exception requires Kevon's explicit word.
2. "Better" is measurable, not a slogan — it appears above with numbers,
   and the trailing axis is stated just as plainly.
3. Adopting a genuinely open library (MIT/Apache/BSD/zlib/CC0) satisfies
   the principle. Source-available-but-restricted does not.
4. No binary blobs, no patent-pool codecs as load-bearing paths, no
   hosted-service dependencies that can be revoked, no kernel anti-cheat.
5. Built properly: no shims, no approximation labeled as the real
   technique. Quality tiers for performance are proper engineering;
   faking a system is not.
6. Adaptive by default: quality knobs + tier budgets + frame-cost
   reporting for the engine's adaptive runtime, so games run playable
   and honest on any machine.

Full spec: [docs/SPEC.md](docs/SPEC.md). Contributing:
[CONTRIBUTING.md](CONTRIBUTING.md) (DCO sign-off, no CLA).

Part of [SevynOS](https://github.com/realkevonporter/sevynos) /
[Sevyn Engine](https://github.com/realkevonporter/sevyn-game-engine).
Sister replacement repos live under
[github.com/realkevonporter](https://github.com/realkevonporter) with the
`sevyn-` prefix.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). Adopted open libraries keep
their own licenses, recorded where they are adopted.
