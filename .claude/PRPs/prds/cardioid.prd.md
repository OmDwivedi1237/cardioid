# Cardioid — Universal Microphone Processing

> One small app that makes any microphone sound good in every app on the PC.
> Input → clean chain → virtual mic. Nothing else.

---

## Problem Statement

People who talk into a USB or XLR mic on a PC (gamers, streamers, people on Discord or meeting calls) have no good, vendor-neutral way to process their voice. Today they either get no processing at all, install a vendor suite that only works with that vendor's hardware (and comes with accounts, game overlays, news feeds and RGB), or put together a fragile mix of Equalizer APO, VB-Cable and a VST host. The result: muddy, noisy or clipping audio, plus the cost of running heavy software or debugging a home-made setup.

## Evidence

- **Owner of a FIFINE AM8 (the primary user):** wants EQ and gain control in software. FIFINE's own FAQ says the original AM8 is plug-and-play with no software, that its input level is set *only* by the hardware gain knob, and that it is *not* supported by FIFINE Genie. Genie (with EQ/RGB) only covers newer models like the AM8PROT. → Owners of the original AM8 have **no** first-party processing at all. ([FIFINE AM8 FAQ](https://fifinemicrophone.com/blogs/faqs/am8-faqs), [FIFINE AM8 product page](https://fifinemicrophone.com/products/fifine-ampligame-am8))
- **SteelSeries Sonar** proves the demand (10-band parametric mic EQ, compressor, gate, AI noise cancellation, virtual devices), but it ships inside SteelSeries GG alongside unrelated features. That bloat is what the user is reacting against. ([Sonar for streamers](https://steelseries.com/en-ca/gg/sonar-for-streamers), [TechPowerUp review](https://techpowerup.com/review/steelseries-arctis-nova-pro/4.html))
- **The DIY route is fragile:** Equalizer APO on capture devices has ongoing reports of breaking after Windows updates, being disabled by the "Audio enhancements" toggle, being bypassed by exclusive-mode apps, and restarting the audio service on install. ([EAPO tickets](https://sourceforge.net/p/equalizerapo/tickets), [ticket #334](https://sourceforge.net/p/equalizerapo/tickets/334))
- **Precedent for the model:** SignalRGB showed users want *one* vendor-neutral app with a community-extensible device layer, instead of N vendor apps. **Assumption:** mic owners want the same. Needs validation by testing with users who own other mic brands (see Open Questions).

## Proposed Solution

Cardioid is a Windows-first desktop app with a tiny real-time engine. It captures the physical mic (USB or XLR through an interface), runs a fixed, opinionated chain (Trim → High-pass → Noise suppression → Gate → Parametric EQ → Compressor → Output → Limiter) and plays the result into a **virtual microphone** ("Cardioid Mic") that Discord, OBS, games and browsers select like any other mic.

Every mic works on day one because all processing is digital. A **device-profile layer** (the "SignalRGB" part) then adds per-model knowledge: good default chains, and the hardware controls a mic actually exposes (standard USB Audio Class volume/mute, later vendor protocols). The engine runs headless with a tray icon. The UI is a separate, single-screen window that you can close completely.

We chose this approach over an in-place APO (fragile, per research above) and over a VST-host model (too much surface, not minimal).

## Key Hypothesis

We believe a single, fluff-free processing chain with per-mic profiles will give clean, consistent voice audio to PC mic users regardless of brand.
We'll know we're right when the owner can go from install to "processed voice in Discord" in **under 3 minutes**, keep it running for a week **without a single dropout or broken-audio incident**, and a second mic brand gets working through a profile **without any engine code changes**.

## What We're NOT Building

- **Output/headphone mixing (game/chat/media channels, Sonar-style)**: different product. Mic only.
- **Recording, podcast editing, streaming/OBS scenes**: Cardioid feeds those tools; it doesn't replace them.
- **Accounts, cloud sync, telemetry, news, store, overlays**: this is the "fluff" the product exists to avoid.
- **RGB control**: even when a mic has RGB (the AM8 does), lighting isn't audio processing.
- **VST/CLAP plugin hosting (v1)**: large surface, crash risk inside the audio thread. Revisit after v1.
- **Voice changers, soundboards, effects (reverb, pitch)**: not voice *cleanup*.
- **macOS/Linux in v1**: the core is portable on purpose (see Architecture), but only Windows ships in v1.
- **Writing our own kernel driver in v1**: we bundle or integrate an existing signed virtual-audio driver (see Phase 4).

## Success Metrics

| Metric | Target | How Measured |
|--------|--------|--------------|
| Time to first processed audio | < 3 min from installer launch | Timed run-through on a clean Windows 11 VM + AM8 |
| Added latency (mic → virtual mic), NS off | ≤ 10 ms | Loopback measurement harness (Phase 10) |
| Added latency, NS on | ≤ 20 ms | Same |
| Dropouts (xruns) | 0 in a 4-hour soak | Engine xrun counter + soak test |
| Engine CPU | < 2% of one core on a 4-core desktop CPU, NS on | Windows perf counters during soak |
| Engine memory (UI closed) | < 40 MB working set | Perf counters |
| Second mic brand supported | Profile only, 0 engine diffs | Add profile for a non-FIFINE mic |
| Recovers from unplug/replug | Audio back < 2 s, settings kept | Manual + scripted hot-plug test |

*(Targets are initial engineering budgets, not measured baselines. Revisit after Phase 3 spikes.)*

## Open Questions

- [ ] **AM8 USB descriptors:** does the AM8 expose a USB Audio Class Feature Unit (volume/mute) that Windows can control? FIFINE says the level is knob-only, but the Windows "Levels" slider may still map to a digital control in the codec. → Dump descriptors (USBTreeView / `lsusb -v`) on the real device. *Owner can do this in 2 min.*
- [ ] **AM8 native format:** sample rate(s) and bit depth in USB mode (expected 48 kHz / 16-bit; unverified).
- [ ] **Virtual mic driver choice:** bundle VirtualDrivers' MIT-licensed *Virtual-Audio-Driver* (signed through SignPath) vs. requiring the user to install VB-Cable vs. our own SysVAD-derived driver later. Need to verify current signing status, Win10/11 support, latency, and redistribution terms. (Phase 4 spike)
- [ ] **VB-Cable redistribution:** almost certainly can't be bundled; at most "detected and supported if already installed." Verify the license.
- [ ] **Exclusive-mode apps:** if another app grabs the *physical* mic exclusively, our capture fails. How do we tell the user, and do we retry?
- [ ] **Project license:** MIT/Apache-2.0 dual (permissive, matches the Rust ecosystem) vs. GPL-3.0 (keeps forks open). Owner's call.
- [ ] **Noise suppression model:** RNNoise (nnnoiseless, tiny, 10 ms frames) as default. Is DeepFilterNet's quality worth its size and CPU as an optional "high quality" mode? (Phase 7)
- [ ] **Do users want per-app routing** (different chains for Discord vs. OBS)? Assumed *no* for v1: one chain, one virtual mic.
- [ ] **Profile contributions:** will we accept community device profiles via PRs to the repo, or allow loading them from a user folder? (Leaning: both. Bundled profiles reviewed via PR, plus a user override folder.)

---

## Users & Context

**Primary User**
- **Who**: A PC gamer/streamer with a mid-range USB/XLR mic (the reference is a FIFINE AM8 dynamic mic over USB-C), using Discord, OBS and games on Windows 11.
- **Current behavior**: Turns the hardware gain knob, maybe tweaks the Windows level slider, and lives with flat, boomy or noisy audio. Or tries Equalizer APO / Voicemeeter and gives up on the complexity.
- **Trigger**: A friend says "you sound muffled / I can hear your keyboard," or they watch their own stream VOD.
- **Success state**: They pick "Cardioid Mic" in Discord once and forget about it. It's on at boot, sounds good, and never breaks.

**Job to Be Done**
When I'm talking on my PC mic in any app, I want my voice cleaned up and leveled automatically, so I can sound good without thinking about audio software ever again.

**Secondary User (v1.x)**
- **Profile author**: a technically capable owner of a different mic who writes a device profile (TOML) so their model gets good defaults and hardware controls. This is the person who makes the app "universal."

**Non-Users**
- Audio engineers who want a DAW-style modular graph or plugin host (use a DAW or Voicemeeter).
- People who want an all-in-one game/chat/output mixer (use Sonar / Voicemeeter).
- Mac/Linux users in v1.

---

## Solution Detail

### Core Capabilities (MoSCoW)

| Priority | Capability | Rationale |
|----------|------------|-----------|
| Must | Capture any Windows input device and output to a virtual mic | The core loop. Without it, nothing else matters |
| Must | Input trim (digital gain, −12…+30 dB) | Dynamic mics like the AM8 are quiet; the AM8 has no software-controllable analog gain |
| Must | High-pass filter (off / 60–200 Hz) | Cheapest, biggest clarity win (rumble, desk bumps, proximity boom) |
| Must | Parametric EQ, up to 8 bands (bell, low/high shelf, HP/LP) with live curve | Explicitly requested; core of "set your own EQ" |
| Must | Noise gate / downward expander | Kills keyboard/room noise between phrases |
| Must | Compressor (threshold, ratio, attack, release, makeup, auto-makeup) | Leveling, so whispers and shouts both sound right |
| Must | Output gain + always-on safety limiter (ceiling −1 dBFS) | Never send clipping to Discord/OBS |
| Must | Per-module bypass + global bypass (A/B) | Hear whether a change actually helps |
| Must | Input/output meters + gain-reduction meters | Can't set gain or gate without seeing levels |
| Must | Per-device settings that persist and auto-apply on plug-in | "Set and forget" |
| Must | Device profile system + generic profile + FIFINE AM8 profile | This is what makes it universal |
| Must | Runs headless at login with a tray icon; UI window opens on demand | Minimal footprint, always on |
| Should | Noise suppression (RNNoise), with strength control | Expected by the market (Sonar ClearCast, NVIDIA Broadcast) |
| Should | Standard UAC hardware controls (device volume/mute) where exposed | Real hardware gain on mics that support it |
| Should | Presets: built-in starting points ("Dynamic mic," "Condenser, noisy room") + save/import/export | Fast start; sharing between users |
| Should | Monitoring (hear the *processed* signal on a chosen output) | Hard to tune EQ blind |
| Should | Global hotkey: mute / bypass toggle | Streamers need instant mute |
| Should | Signed installer (MSI or NSIS) that installs the driver + app | One-click setup |
| Could | Live spectrum analyzer behind the EQ curve | Helps find problem frequencies |
| Could | De-esser | Common voice need, but EQ/comp cover most cases |
| Could | Auto-gain "set my level" helper (speak for 5 s → suggest trim) | Good onboarding |
| Could | Vendor HID protocol plugins (tier-3 device control) | Real "SignalRGB" depth, but each needs reverse-engineering |
| Could | Update checker (opt-in, GitHub Releases) | Convenience; must not phone home by default |
| Won't (v1) | VST/CLAP hosting, multiple virtual mics, per-app routing, output mixing, macOS/Linux | Scope control (see NOT Building) |

### MVP Scope

The minimum to test the hypothesis is **phases 1–5 plus a bare-bones UI slice**: AM8 (or any mic) → trim/HPF/gate/EQ/comp/limiter → virtual mic selectable in Discord, settings persisted, controllable from a basic UI. Noise suppression, profiles beyond generic + AM8, presets, hotkeys and the installer follow.

### User Flow (critical path)

1. Run the installer → it installs the Cardioid engine + virtual mic driver (one UAC prompt).
2. The engine starts and a tray icon appears; the UI opens on first run.
3. The UI auto-selects the default mic, detects the **FIFINE AM8** → loads its profile → applies the "Dynamic mic" starting chain.
4. A banner says: *"In Discord/OBS, choose **Cardioid Mic** as your input."*
5. The user talks; meters move. Optional: "Set my level" helper suggests a trim.
6. The user tweaks EQ by dragging points on the curve and A/Bs with global bypass.
7. The user closes the window. The engine keeps running. Next boot it starts silently with the same settings.

### UX Principles (the "minimalist" spec)

- **One screen.** Top bar: device picker · input meter · global bypass · mute. Middle: the chain as a single row of modules (click to select, toggle to bypass). Bottom: the selected module's editor (the EQ editor is a large, draggable curve).
- **Every control earns its place.** Advanced parameters (attack/release, knee, gate hold) sit behind a per-module "more" disclosure.
- **No onboarding wizard, no account, no popups** other than the one "choose Cardioid Mic" banner.
- **Sensible defaults beat options.** The chain order is fixed in v1. We don't offer reordering.
- **Keyboard and screen-reader accessible** (WCAG 2.2 AA for the UI: focusable sliders, labeled meters).
- Dark theme first. Follow the Windows light/dark setting.

---

## Functional Requirements (traceable)

| ID | Requirement | Phase |
|----|-------------|-------|
| FR-01 | Enumerate input devices with stable IDs; detect add/remove/default-change events | 3 |
| FR-02 | Capture from the selected input in WASAPI shared mode, event-driven | 3 |
| FR-03 | Internal format: 48 kHz, mono, f32; resample/downmix from the device format as needed | 3 |
| FR-04 | Render the processed stream to the virtual mic endpoint | 3, 4 |
| FR-05 | DSP modules: trim, HPF, gate/expander, parametric EQ (≤8 bands), compressor, output gain, limiter | 2 |
| FR-06 | Noise suppression module (RNNoise) with wet/dry strength | 7 |
| FR-07 | Real-time-safe parameter changes (no clicks: smoothed gains, crossfaded filters) | 2 |
| FR-08 | Per-module + global bypass, click-free | 2 |
| FR-09 | Meters: input peak/RMS, output peak/RMS, gate state, compressor/limiter GR | 2, 5 |
| FR-10 | Settings persisted per device; auto-applied on (re)connect | 5 |
| FR-11 | Presets: built-in, user save/load/import/export (file format versioned) | 5 |
| FR-12 | Device profiles: match by USB VID/PID (fallback: endpoint name pattern); declare capabilities + default chain | 6 |
| FR-13 | Generic profile applies to any unmatched device | 6 |
| FR-14 | UAC hardware volume/mute control via Windows endpoint/topology APIs when the profile/device exposes it | 6 |
| FR-15 | Engine ↔ UI IPC: versioned command/event protocol | 5 |
| FR-16 | Engine runs headless at login with a tray menu (Open, Bypass, Mute, Quit) | 9 |
| FR-17 | Monitoring of the processed signal to a chosen output device, with its own level | 9 |
| FR-18 | Global hotkeys for mute and bypass | 9 |
| FR-19 | Installer: app + driver, clean uninstall (removes driver and autostart; keeps or removes settings on request) | 9 |
| FR-20 | Graceful failure: if the input is lost, output silence (not noise/garbage), surface the state in tray + UI, auto-recover | 3, 5 |

## Non-Functional Requirements

| ID | Requirement |
|----|-------------|
| NFR-01 | Latency budgets as in Success Metrics |
| NFR-02 | Audio thread: no heap allocation, no locks, no syscalls besides the audio API; enforced by review + an `assert_no_alloc`-style test in debug builds |
| NFR-03 | No network access by default. No telemetry. An update check, if added, is opt-in |
| NFR-04 | No admin rights at runtime (only at install, for the driver) |
| NFR-05 | DSP core is `no_std`-friendly / platform-agnostic, with no OS calls, so it ports to macOS/Linux later |
| NFR-06 | Settings/profile files are human-readable (TOML), versioned, with migrations |
| NFR-07 | Crash isolation: a UI crash never interrupts audio |
| NFR-08 | Test coverage ≥ 80% for DSP and engine-state crates; every DSP module gets a frequency/level response test |
| NFR-09 | UI meets WCAG 2.2 AA for contrast, focus and labels |

---

## Technical Approach

**Feasibility**: **MEDIUM-HIGH.** The DSP and app layers are well understood. The risk sits in the Windows virtual-mic driver and in real-time engine details.

### Architecture

```
 ┌───────────────┐   WASAPI    ┌──────────────────────── cardioid-engine (headless, per-user, tray) ───────────────────────┐
 │ Physical mic  │ ──capture──▶│ capture ring ─▶ [ DSP chain on RT thread (MMCSS "Pro Audio") ] ─▶ render ring ─▶ WASAPI ─┼──▶ "Cardioid Mic"
 │ (AM8 / any)   │             │                     ▲ lock-free params      │ meters (atomics)                         │    (virtual endpoint)
 └───────────────┘             │                     │                       ▼                                          │        │
                               │   state/control thread: settings, profiles, device watcher, hotkeys ◀── IPC (named pipe) ─┼── cardioid-ui (Tauri, optional)
                               └──────────────────────────────────────────────────────────────────────────────────────────┘        ▼
                                                                                                                         Discord / OBS / games
```

**Cargo workspace (proposed):**

| Crate | Responsibility | OS-specific? |
|-------|----------------|--------------|
| `cardioid-dsp` | Pure DSP modules + chain, parameter smoothing, meters. No I/O | No |
| `cardioid-core` | Settings model, presets, profile schema + matching, IPC protocol types | No |
| `cardioid-audio` | `AudioBackend` trait + WASAPI implementation (capture, render, device watch, resampling) | Yes (Windows impl; trait portable) |
| `cardioid-devices` | Hardware control: UAC endpoint volume/mute; later HID vendor plugins | Yes |
| `cardioid-engine` | Binary: wires audio + DSP + state, IPC server, tray | Yes |
| `cardioid-ui` | Tauri 2 app (Rust shell + TypeScript/Svelte frontend), IPC client | Yes |
| `cardioid-cli` | Offline WAV-in → WAV-out harness + debug commands (list devices, latency test) | No/Yes |

**Key decisions** (details in the Decisions Log)
- Rust for the engine and DSP: memory safety without GC pauses on a real-time thread, plus a good audio ecosystem (`wasapi`/`cpal`, `rtrb`, `rubato`, `nnnoiseless`).
- User-mode processing + virtual endpoint, instead of an APO.
- Separate headless engine process + optional UI process.
- Chain is **fixed-order** in v1. Profiles/presets set parameters, not topology.

**Device-control tiers (the universal model)**

| Tier | What | Applies to | Phase |
|------|------|-----------|-------|
| 1 — Digital | Full processing chain | **Every** input device (USB, XLR via interface, headset, webcam) | 2–5 |
| 2 — Class-standard | UAC Feature Unit volume/mute (and AGC toggle where exposed) via Windows APIs | Class-compliant USB mics that expose them | 6 |
| 3 — Vendor protocol | HID/vendor commands (hardware gain on some mics, monitor mix, on-mic DSP toggles) | Per model, written as profiles/plugins | post-v1 (Could) |

**FIFINE AM8 specifically:** Tier 1 fully. Tier 2 *only if* the descriptor check (Open Question 1) shows a controllable Feature Unit. The FIFINE FAQ suggests the knob is the only real analog gain. So the plan is: the user sets the knob so loud speech peaks around −12 dBFS on Cardioid's input meter, then uses **Trim** for the rest. The profile ships a "Dynamic mic" default: HPF 80 Hz, gentle low-mid cut ~300 Hz, presence lift ~4 kHz, gate, 3:1 compressor, limiter. These are starting values to tune by ear.

**Device profile (sketch; final schema defined in Phase 6)**

```toml
schema = 1
id = "fifine-am8"
name = "FIFINE AmpliGame AM8"
match = { usb_vid = 0x0000, usb_pid = 0x0000, name_contains = ["AM8"] }  # IDs TBD from real device
kind = "dynamic"            # dynamic | condenser | headset | other
[capabilities]
hardware_gain = "knob"      # knob | uac | vendor | none
hardware_mute = "button"
uac_volume = "unknown"      # verified in Phase 6
[defaults]
preset = "builtin:dynamic-mic"
notes = "Set the gain knob so loud speech peaks near -12 dBFS, then use Trim."
```

### Technical Risks

| Risk | Likelihood | Mitigation |
|------|------------|------------|
| No usable signed virtual-mic driver we can ship | M | Phase 4 spike *first*. Fallbacks: (a) VirtualDrivers Virtual-Audio-Driver (MIT, SignPath-signed), (b) support VB-Cable if the user installed it, (c) own SysVAD-based driver + attestation signing as a post-v1 project |
| Glitches/xruns from clock drift between the physical mic and the virtual endpoint | M | Ring buffer with adaptive resampling (drift compensation) in Phase 3; soak test in Phase 10 |
| Latency exceeds budget (WASAPI shared periods + driver buffer + RNNoise frame) | M | Event-driven, smallest shared period (IAudioClient3 where available), measure early with the CLI latency tool |
| Real-time violations (allocation/locks) cause rare dropouts | M | Strict RT-safety rules (NFR-02), lock-free SPSC queues, allocation guard in debug builds, code review checklist |
| Windows updates or audio-stack changes break capture/render | L-M | Plain documented WASAPI (no APO/undocumented hooks); device-watcher auto-recovery |
| Exclusive-mode app blocks the physical mic | L | Detect `AUDCLNT_E_DEVICE_IN_USE`, show a clear message, retry with backoff |
| AM8 exposes no software gain (user expectation mismatch) | H (expected) | Say it plainly in the UI/profile notes ("gain knob = analog gain, Trim = digital"); level helper |
| Tauri/WebView2 memory footprint | L | UI is a separate process and fully closes. The engine has no webview |
| Scope creep toward "Sonar clone" | M | NOT-Building list is binding; new features need a PRD change |

---

## Implementation Phases

<!--
  STATUS: pending | in-progress | complete
  PARALLEL: phases that can run concurrently (e.g., "with 3" or "-")
  DEPENDS: phases that must complete first (e.g., "1, 2" or "-")
  PRP: link to generated plan file once created
-->

| # | Phase | Description | Status | Parallel | Depends | PRP Plan |
|---|-------|-------------|--------|----------|---------|----------|
| 1 | Foundation | Cargo workspace, crate skeletons, CI, lint/format/test gates, offline WAV harness | complete | - | - | [phase-1-foundation](../plans/phase-1-foundation.plan.md) |
| 2 | DSP Core | All v1 DSP modules (except NS), fixed chain, smoothing, meters, response tests | in-progress | with 3, 4 | 1 | [phase-2-dsp-core](../plans/phase-2-dsp-core.plan.md) |
| 3 | Audio I/O Engine | WASAPI capture/render, device watch, resample/drift, RT thread, latency tool | pending | with 2, 4 | 1 | - |
| 4 | Virtual Mic Endpoint | Spike + decision on virtual driver, integration, install/detect path | pending | with 2, 3 | 1 | - |
| 5 | Engine Integration & State | Wire DSP into engine, settings/presets persistence, IPC protocol, failure handling | pending | - | 2, 3, 4 | - |
| 6 | Device Layer & Profiles | Profile schema + matching, generic + AM8 profiles, UAC hardware controls | pending | with 7, 8 | 5 | - |
| 7 | Noise Suppression | RNNoise module, framing/latency integration, strength control, CPU budget | pending | with 6, 8 | 2, 5 | - |
| 8 | Desktop UI | Tauri single-screen UI: chain row, EQ curve editor, meters, device picker | pending | with 6, 7 | 5 | - |
| 9 | System Integration & Installer | Tray, autostart, hotkeys, monitoring, installer with driver, uninstall | pending | - | 6, 7, 8 | - |
| 10 | Hardening & v1.0 Release | Soak/latency/perf verification, accessibility pass, docs, profile-author guide, release | pending | - | 9 | - |

### Phase Details

**Phase 1: Foundation**
- **Goal**: A repo where every later phase can land code with quality gates already enforced.
- **Scope**: Cargo workspace with the crates listed above (empty but compiling); `rustfmt`/`clippy -D warnings` config; GitHub Actions on `windows-latest` + `ubuntu-latest` (DSP/core tests run on both; Windows-only crates build on Windows); `cargo-deny` for licenses/advisories; `cardioid-cli process in.wav out.wav --preset x.toml` skeleton (passthrough for now); test fixtures folder with short voice/noise WAVs (self-recorded or CC0); CONTRIBUTING + coding conventions (incl. the RT-safety rules).
- **Out of scope**: Any real DSP or audio I/O.
- **Success signal**: CI green on both OSes; `cardioid-cli process` round-trips a WAV bit-exactly.

**Phase 2: DSP Core** (`cardioid-dsp`)
- **Goal**: Correct, click-free, real-time-safe processing that can be verified offline.
- **Scope**: `Processor` trait (`process(&mut [f32])`, `reset()`; constructors take the sample rate, and any block size works); biquad (RBJ cookbook, TDF-II) + crossfades between settings; modules: Trim, HPF (12/24 dB/oct), Gate/expander (threshold, range, attack, hold, release, hysteresis), Parametric EQ (≤8 bands: bell, shelves, HP/LP, Q), Compressor (feed-forward, soft knee, RMS/peak detector, auto-makeup), Output gain, Limiter (look-ahead ≤1 ms, ceiling −1 dBFS, true-peak *optional*); `Chain` with fixed order + per-module/global bypass (crossfaded); lock-free parameter handoff (SPSC queue or atomics) + smoothing; meters (peak/RMS/GR) published via atomics; EQ curve evaluator (magnitude response at N points) for the UI; `criterion` benchmarks.
- **Tests**: frequency-response tests per filter type (±0.5 dB of the analytic value), compressor static curve, gate open/close timing, limiter never exceeds ceiling on a stress signal, zipper-noise test on parameter sweeps, denormal handling, NaN/Inf guard; allocation-free test of `process()`.
- **Out of scope**: Noise suppression (Phase 7), any OS I/O.
- **Success signal**: `cardioid-cli process` applies a full preset to a WAV and the output passes all response tests; the chain processes a 10 ms block in ≪ 1% of real-time on CI hardware.

**Phase 3: Audio I/O Engine** (`cardioid-audio`)
- **Goal**: Move audio from any Windows input to any Windows output at low latency without glitches.
- **Scope**: `AudioBackend` trait (enumerate, open input, open output, device events); WASAPI implementation: event-driven shared mode, IAudioClient3 low-latency periods where supported, MMCSS "Pro Audio" thread priority; device enumeration with stable IDs + USB VID/PID extraction (for profiles); `IMMNotificationClient` hot-plug/default-change events; format conversion (int16/24/32 → f32, stereo → mono with a selectable channel, resampling to 48 kHz via `rubato`); capture→render ring buffer with **drift compensation** (adaptive resample ratio); xrun counters; `cardioid-cli passthrough --in X --out Y` and `cardioid-cli latency` (loopback impulse measurement).
- **Out of scope**: DSP (identity processing only), virtual driver work, settings.
- **Success signal**: AM8 → speakers passthrough for 1 hour with 0 xruns; measured round-trip latency documented; unplug/replug recovers automatically.

**Phase 4: Virtual Mic Endpoint**
- **Goal**: A "Cardioid Mic" input that other apps can select, installed in a way we can ship.
- **Scope**: *Spike first (time-boxed)*: evaluate VirtualDrivers Virtual-Audio-Driver (signing status, Win10/11, format support, buffer/latency, rename to "Cardioid Mic," license), VB-Cable (detect-only), and the effort for an own SysVAD-derived driver. Write an ADR with the decision. Then: integrate the chosen driver (install/uninstall scripts, endpoint discovery by hardware ID, friendly-name handling), engine renders to it, verify the endpoint shows up in Discord/OBS/Chrome; document the fallback path if the driver is missing.
- **Out of scope**: Building/signing our own kernel driver (post-v1, unless the spike shows it's unavoidable. Then the PRD gets updated).
- **Success signal**: Signal from Phase 3 passthrough appears as "Cardioid Mic" in Discord and OBS on a clean Windows 11 install; ADR merged.

**Phase 5: Engine Integration & State** (`cardioid-engine`, `cardioid-core`)
- **Goal**: A headless engine that runs the full chain on the live mic, remembers everything, and can be driven by any client.
- **Scope**: Engine binary wiring Phase 2+3+4; settings model (`settings.toml` in `%APPDATA%\Cardioid`, schema-versioned with migrations); per-device settings keyed by stable device ID; presets (built-in + user; import/export); IPC server over a named pipe with a versioned JSON-RPC-style protocol (commands: get/set params, select device, bypass, mute, list devices, list/apply presets; events: meters @ 30 Hz, device changes, errors); failure policy (input lost → silence + state event + auto-reconnect; driver missing → clear error state); single-instance guard; structured logging to a rolling file.
- **Out of scope**: Tray/autostart (Phase 9), UI (Phase 8), profiles (Phase 6).
- **Success signal**: Using only `cardioid-cli` as the IPC client: change EQ live while talking in Discord with no clicks; restart the engine and every setting is back; unplug the mic and the engine reports it and recovers.

**Phase 6: Device Layer & Profiles** (`cardioid-devices`, `cardioid-core`)
- **Goal**: The "universal" layer. Mics are recognized, get the right defaults, and expose real hardware controls where available.
- **Scope**: Profile TOML schema v1 (match rules, kind, capabilities, default preset, notes) + JSON Schema for validation; profile loader (bundled + `%APPDATA%\Cardioid\profiles` override) with precedence rules; matching engine (VID/PID → name pattern → generic); **generic profile**; **FIFINE AM8 profile** (IDs captured from the real device); UAC tier-2: read/set endpoint hardware volume/mute via `IAudioEndpointVolume` (+ range/step reporting, hardware-support flag via `QueryHardwareSupport`), exposed in IPC as "Hardware gain" only when real; first-connect flow: profile match → apply default preset; profile-authoring doc + a `cardioid-cli profile validate` command.
- **Out of scope**: Vendor HID protocols (tier 3, post-v1).
- **Success signal**: AM8 auto-detected with its defaults; one more class-compliant mic (any brand at hand) works through a profile with zero engine code changes; hardware volume shown only on devices that really support it.

**Phase 7: Noise Suppression**
- **Goal**: Optional cleanup of steady and keyboard noise within the latency/CPU budget.
- **Scope**: `NoiseSuppressor` module wrapping `nnnoiseless` (RNNoise, 480-sample frames at 48 kHz); block-size adaptation (internal FIFO) and latency reporting so the chain's total latency stays known; strength = wet/dry mix + optional VAD-driven gate assist; placement between HPF and gate; CPU benchmark; A/B fixtures (keyboard, fan, room). DeepFilterNet evaluated as a documented spike only (decision in ADR).
- **Out of scope**: Shipping DeepFilterNet in v1 (unless the spike justifies it and the PRD is updated).
- **Success signal**: Keyboard/fan fixtures show clear noise reduction by ear and by measured noise floor (target ≥ 15 dB lower in non-speech segments) with total added latency ≤ 20 ms and CPU inside budget.

**Phase 8: Desktop UI** (`cardioid-ui`)
- **Goal**: The minimalist single screen described in UX Principles.
- **Scope**: Tauri 2 app + Svelte/TypeScript frontend; IPC client (reconnects if the engine restarts); top bar (device picker, input meter, bypass, mute, "choose Cardioid Mic" banner); chain row with per-module toggles; module editors (trim/HPF/gate/comp/limiter/NS sliders with numeric entry; "more" disclosure for advanced parameters); **EQ curve editor** (drag nodes for freq/gain, scroll/handle for Q, add/remove bands, response curve from the engine's evaluator); meters (input/output, GR) at 30 fps; presets menu; profile info + hardware-gain control when available; light/dark following Windows; keyboard + screen-reader support.
- **Out of scope**: Tray/hotkeys/installer (Phase 9), spectrum analyzer (Could, after v1 if time).
- **Success signal**: The full critical user flow (steps 3–7) works using only the UI; accessibility audit has no AA failures; the UI process can be killed without affecting audio.

**Phase 9: System Integration & Installer**
- **Goal**: Behaves like a polished background utility from install to uninstall.
- **Scope**: Tray icon + menu (Open, Bypass, Mute, Quit, state icon for muted/bypassed/error); autostart at login (per-user, no admin); global hotkeys (configurable; mute, bypass); monitoring output (processed signal → chosen device, own level, off by default); installer (WiX MSI or NSIS) bundling engine + UI + driver, one elevation for the driver; clean uninstall; code-signing pipeline for our binaries (certificate TBD); optional opt-in update check against GitHub Releases.
- **Out of scope**: Auto-updating without consent; Store distribution.
- **Success signal**: Fresh Windows 11 VM → installer → working "Cardioid Mic" in < 3 min; reboot → engine starts silently with settings; uninstall leaves no driver, autostart entry or running process.

**Phase 10: Hardening & v1.0 Release**
- **Goal**: Prove the success metrics, then ship.
- **Scope**: 4-hour soak test (xruns, memory growth, CPU); latency measurement report vs. NFR budgets; hot-plug/sleep-resume/default-device-change test matrix; fuzzing of the IPC protocol + profile/settings parsers; security review (named-pipe ACLs restricted to the current user, no network by default); accessibility pass; README with screenshots, user guide, **profile-author guide**, troubleshooting (exclusive mode, enhancements, driver); CHANGELOG; tagged release with signed installer on GitHub Releases.
- **Out of scope**: New features.
- **Success signal**: Every metric in Success Metrics measured and met (or the PRD explicitly amended); v1.0.0 published.

### Parallelism Notes

- **2, 3, 4 run in parallel after Phase 1.** They touch separate crates (`cardioid-dsp` is pure, `cardioid-audio` is I/O, the driver is external) and meet only at Phase 5. **Phase 4's spike should start on day one** because it's the biggest unknown and can force architecture changes.
- **6, 7, 8 run in parallel after Phase 5.** Once the IPC protocol and settings model are frozen in Phase 5, the device layer (backend), NS (DSP) and UI (frontend) are independent. Phase 8 can begin earlier against a mocked IPC server if the protocol types are published from `cardioid-core` first.
- **9 and 10 are sequential.** Integration and release need everything else in place.

---

## Decisions Log

| Decision | Choice | Alternatives | Rationale |
|----------|--------|--------------|-----------|
| Name | **Cardioid** | Polar, Patchbay, Sidetone | The most common mic pickup pattern: mic-native, short, not generic-AI. (Sidetone already means "hearing yourself"; Patchbay suggests routing, which we don't do.) |
| Target OS (v1) | Windows 10/11 | Cross-platform at launch | User's platform; Sonar/SignalRGB audience is Windows; the portable core keeps the door open |
| Processing location | User-mode engine → virtual mic | System-wide capture APO (Equalizer APO style) | APO path is documented as fragile (Windows updates, enhancements toggle, exclusive mode, service restarts); user mode is debuggable and update-safe |
| Virtual endpoint | Integrate an existing signed driver (decided in Phase 4) | Write + sign our own driver now | Driver signing/attestation is a project of its own; defer unless forced |
| Language | Rust | C++ (JUCE), C# (NAudio) | RT safety without GC; memory safety; good crates; single toolchain for engine + Tauri shell |
| Process model | Headless engine + separate optional UI | Single process | Crash isolation (NFR-07), tiny idle footprint, CLI/automation can drive the engine |
| UI toolkit | Tauri 2 + Svelte/TS | egui, Qt, WinUI 3 | Polished, accessible UI quickly; WebView2 ships with Win11; runs only when opened |
| Chain topology | Fixed order, per-module bypass | User-reorderable graph | Minimalism, fewer foot-guns, simpler RT code; revisit if users ask |
| Noise suppression | RNNoise via `nnnoiseless` | DeepFilterNet, NVIDIA Broadcast SDK, Sonar-like proprietary | Pure Rust, tiny, low latency, vendor-neutral (no GPU requirement) |
| Config format | TOML, schema-versioned | JSON, registry | Human-readable/editable, diff-able, good for community profiles |
| AM8 gain | Hardware knob (analog) + Trim (digital) | Software-controlled analog gain | FIFINE documents the knob as the only level control on the original AM8; to be re-checked via the USB descriptor dump |

---

## Research Summary

**Market Context**
- **SteelSeries Sonar**: 10-band parametric mic EQ, compressor, gate, "Smart Voice" auto-level, ClearCast AI NS (CPU-based, three strengths), virtual game/chat devices. Bundled into SteelSeries GG. Strong features, heavy package. ([source](https://steelseries.com/en-ca/gg/sonar-for-streamers), [review](https://techpowerup.com/review/steelseries-arctis-nova-pro/4.html))
- **FIFINE Genie**: EQ presets + RGB, but only for newer models (AM8PROT etc.). The original AM8 isn't supported, and its level is knob-only. ([FAQ](https://fifinemicrophone.com/blogs/faqs/am8-faqs), [ecosystem](https://fifinemicrophone.com/en-jp/pages/fifine-software-ecosystem-own-your-sound))
- **Equalizer APO**: free and powerful, but capture-side setup is fragile on Windows 11 (see Evidence). ([tickets](https://sourceforge.net/p/equalizerapo/tickets))
- **Rust prior art**: *noisegate*, a Rust Windows mic denoiser (WASAPI event-driven + MMCSS, capture ring → DSP thread → render ring → VB-Cable). It confirms our pipeline shape is viable. ([listing](https://awesome.ecosyste.ms/projects/github.com%2Fyashsomalkar%2Fnoisegate))
- **Gap**: no vendor-neutral, single-purpose, *minimal* mic processor with a device-profile layer. That's the opening.

**Technical Context**
- Virtual mic options: VirtualDrivers *Virtual-Audio-Driver* (MIT, SignPath-signed, virtual speaker + mic for Win10/11). Microsoft SysVAD sample (reference only). Commercial SDKs (Thesycon TVirtAudio). ([SysVAD](https://learn.microsoft.com/en-us/samples/microsoft/windows-driver-samples/sysvad-virtual-audio-device-driver-sample), [TVirtAudio](https://thesycon.de/eng/virtual_audiodriver.shtml))
- Windows raw-capture rules forbid adaptive processing in raw mode, and capture APOs don't know their clients' stream state. Another reason to do processing in our own engine. ([MS docs](https://learn.microsoft.com/windows-hardware/drivers/audio/audio-signal-processing-modes))
- `nnnoiseless` = pure-Rust RNNoise port, usable as a library. ([docs.rs](https://docs.rs/crate/nnnoiseless/latest))

---

*Generated: 2026-12-25*
*Status: DRAFT — needs validation (see Open Questions; the AM8 descriptor check and the Phase 4 driver spike are the two that can change the plan)*
