# Clawban Launch Promo Film (`anomalyco/bloodshot`)

![Clawban Obsidian Forge 5-scene storyboard contact sheet](stills/storyboard-contact-sheet.jpg)

Deterministic, code-first 60-second 3D path-traced launch promo film for **Clawban**, built in [anomalyco/bloodshot](https://github.com/anomalyco/bloodshot) (MetalRT path tracing + OpenPBR materials + synchronized BS.1770-4 soundtrack, all authored in Blood).

This folder is standalone and intentionally **not** listed in `blood/workspace.blood` so Clawban's main Blood build and CI remain fast and untouched.

## Visual Identity — Obsidian Forge

All geometry, textures, lighting, and 2D HUD overlays share Clawban's exact **Obsidian Forge** palette from `blood/kit/theme/{forge,tones}.blood` and `blood/kit/parts/{emblem,keycap}.blood`:

- **Volcanic Glass Obsidian Ground**: `#09090B` dark clearcoated slate (`mat_obsidian_floor`)
- **Machined Hardware & Anodized Titanium**: `#27272C -> #17171B` sculpted keycap profile and brushed titanium chamfers
- **Vermilion Live LED (`#FF3B2F`)**: strictly reserved for live action — pressed `⌥` keycap LED & rim, 3D reactive voice waveform rods, and the energized Obsidian Forge core node
- **Semantic Accents**: Cyan (`#40C7E0`) for active Workshop driving pane & Time Strip playhead laser, Green (`#4DCC85`) for caught-up / passing verification, Purple (`#B37AFA`) for `HELD` Time Strip rules, Amber (`#FAB838`) for diverging base-branch regressions

## 60-Second Storyboard (`120 BPM · 3,600 frames @ 60 fps`)

| Scene | Time | Frames | Visual & Audio Choreography |
|---|---|---|---|
| **1. Quiet Command Center** | `00:00 – 00:12` | `f0 – f720` | Angled 3/4 crane-in on a dark obsidian display monolith showing Clawban's caught-up Home (`Zero fires.` · `Nothing needs you` · `0 waiting · 4 at work · LOCAL`). Deep warm Reese sub + sparse glass FM harmonics. |
| **2. 3D Option (`⌥`) Keycap + Voice Wave** | `00:12 – 00:25` | `f720 – f1500` | Macro studio close-up on a sculpted 3D mechanical `⌥` keycap flanked by out-of-focus `⌘` and `esc` keys. At `15.0s` (Beat 30), the keycap depresses with motion blur, its corner LED & rim ignite Vermilion `#FF3B2F`, and 27 floating 3D luminous voice-wave rods rise and cast real vermilion bounce light across the obsidian deck. Mechanical switch thock + harmonic click. |
| **3. Workshop `Try it` Lift & `Compare`** | `00:25 – 00:39` | `f1500 – f2340` | `Try it` physically lifts the live Checkout app off the card into floating glass (`27.5s`), then a glowing Cyan divider slices open the `Compare` split-pane (`32.5s`) showing `fix-retry` (`1 order · zero doubles`) side-by-side against `main` (`2 orders · duplicate charge`). Stereo-panned lock ticks + glass chord. |
| **4. Time Strip Tactile Playhead Scrub** | `00:39 – 00:50` | `f2340 – f3000` | Low tracking shot over a milled hardware Time Strip console with proportional extruded acrylic flow bars and graduated ticks. The sculpted playhead shuttle lifts, scrubs across measured request timestamps, and locks onto `118.40 ms · RETRY [HELD]` with a vertical Cyan laser sightline. Panned metallic detent clicks. |
| **5. Clawban Logo & Tagline Finale** | `00:50 – 00:60` | `f3000 – f3600` | Monumental 3D elevation of Clawban's Obsidian Forge emblem (20-segment rotating outer titanium ring, counter-rotating inner ring, beveled equilateral peak, and Vermilion crystalline core igniting at `52.0s`) over mirror-dark volcanic glass, closing on `CLAWBAN` / `Run a fleet of coding agents. Keep one hand on the wheel.` |

## Layout

- `blood/docs/promo/film/main.blood` — Entry point (`namespace bloodshot.clawban_launch`), `FilmParams`, `Scene` timeline, hard cuts, and finale hold declaration
- `blood/docs/promo/film/palette.blood` — Obsidian Forge OpenPBR materials and 4x4-supersampled procedural `Color2D` UI/keycap texture bakers
- `blood/docs/promo/film/meshes.blood` — Sculpted procedural 3D hardware meshes (`Geometry3D`)
- `blood/docs/promo/film/scenes.blood` — All 5 choreographed 3D path-traced scenes + 2D Obsidian Forge kinetic captions
- `blood/docs/promo/film/audio.blood` — Synchronized 60s `audio.Score` + `audio.sfx.Track` + `MixGraph` soundtrack (`-16.5 LUFS`, `-1.6 dBTP`, zero room-tone hiss)
- `blood/docs/promo/render.sh` — Reproducible build, verify, still, preview, and master render driver
- `blood/docs/promo/stills/` — Curated rendered keyframe stills inspected from MetalRT path tracing

## Reproducing Locally

Requirements: Apple Silicon Mac (macOS 15+, Xcode Command Line Tools) for MetalRT path tracing + OIDN denoising.

```bash
cd blood/docs/promo

# 1. Verify all 3,600 frames on CPU (layout, contrast, budgets -> CLEAN)
./render.sh verify

# 2. Render curated 5-scene keyframe stills (override SPP / size as desired)
./render.sh stills out/stills --size 1920x1080 --scale 2 --set spp=48

# 3. Render a fast 960x540@24fps preview clip (or slice with --from / --to)
./render.sh preview out/preview.mp4 --from 13s --to 20s

# 4. Render the full 60-second 1080p60 master MP4 with audio
./render.sh render out/clawban-launch-1080p60.mp4
```

Point `BLOODSHOT_DIR=/path/to/bloodshot` to reuse an existing `anomalyco/bloodshot` checkout; otherwise `render.sh` clones the pinned Bloodshot revision into `blood/docs/promo/.cache/bloodshot` and runs `./scripts/bloodshot setup` automatically.

### Live Tunable Controls (`--set`)

| Parameter | Default | Range | Description |
|---|---|---|---|
| `spp` | `48` | `4..256` | Path-tracing samples per pixel |
| `exposure` | `1.12` | `0.4..2.5` | Master linear plate exposure multiplier |
| `vermilion` | `1.0` | `0.2..2.5` | Vermilion `#FF3B2F` LED & 3D voice wave radiance scale |
| `f_stop` | `4.0` | `1.4..16.0` | Physical camera f-number for depth of field |
