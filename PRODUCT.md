# Product

## Platform

native (Rust + Slint)

(The interface is a native Rust program drawn with Slint, full screen on a TV, driven by remote, gamepad,
mouse or touch; the React/Tauri build is retired in Wave 4. It is not a website: no web view, no CSS, no
pointer by default.)

## Users

- **Primary:** anyone who wants an easy, good-looking TV home screen, used daily from the sofa, about
  three metres from the TV, with a remote (sometimes a gamepad or an air mouse). They want to start a
  programme or a streaming service and get back home in one press. Large text and strong contrast are
  part of good design for a screen read across a room, not a special mode.
- **Whoever sets it up:** installs Tenfoot, adds apps and signs in once, on the TV itself or remotely
  through `launcherctl` and the config files.

## Product Purpose

Tenfoot turns any Windows PC under the TV, down to a small, old one, into a simple television home screen
(the low-spec test target is a Dell Wyse 5020: what runs well there runs well almost anywhere):
big tiles for each service or program, the time and the weather, and a Home button that always works.
Success is plan test T16: someone who has never seen it finds and starts a programme and returns home
without help for an hour. Tenfoot is open source and meant for anyone to install, not one household.

## Positioning

A home screen that cannot be lost: only the launcher's background daemon starts, watches and closes apps,
so Home always brings the viewer back, even when an app crashes or a window misbehaves. Streaming sites run
in real browsers with one profile each, so logins stay put.

## Operating Context

- A living-room TV at 1080p, viewed from across the room, often in the evening.
- A weak device: AMD GX-415GA, Radeon HD 8330E, 6 GB, small flash drive; Tiny10 now, maybe Windows 10 IoT
  Enterprise LTSC later. Smooth movement must hold on that GPU (plan §6.4; Lite mode).
- Apps: Stremio, The Roku Channel, YouTube (VacuumTube), Jellyfin and others the household adds; programs
  and games.
- Set up once with a first-run wizard; maintained remotely.

## Capabilities and Constraints

- Home screen with shells (whole layouts: Living Room default, Living Room one row and Lavender)
  and skins (colours, fonts, sizes, wallpaper). Shells change the look, never the behaviour.
- Input rule: remote, gamepad, mouse and touch work on every screen; one item is always focused; Home always
  goes home.
- Every colour, size and duration comes from theme tokens; motion is transform and opacity only, 150 ms
  focus moves, at most 6 % growth, no blur, Lite mode on every screen.
- An optional 4-digit settings code; the family chooses what it protects (Settings, adding apps, Wi-Fi
  changes, Look, on startup).
- No brand artwork is bundled: app logos are fetched or extracted on the device.

## Brand Commitments

- **Name:** "Tenfoot" (on the installer, the setup wizard and settings). The home screen itself shows no
  product name.
- **Voice:** short, plain, friendly sentences; no jargon, no technical terms on the TV.
- **Focus:** a medium ring in the skin's accent colour (owner's choice C, 7 December 2026), drawn by the core;
  the thick yellow outline remains as the "Strong focus outline" accessibility option. The accent means
  only "where you are" (`docs/handoff/visual-redesign-prompt.md` §3.3).
- **Originality:** all shells are original designs; no logos, wallpapers, sounds or fonts copied from
  Microsoft or anyone else. Fonts are open-licensed and bundled.
- **Reference:** `docs/handoff/design-reference-living-room.dc.html` is the owner-approved layout and
  behaviour for the Living Room shell; the two inspiration images in `docs/handoff/` are direction only.

## Evidence on Hand

- The owner's build plan (`.plan/`, not committed), the brief (`docs/handoff/themes-and-shells-brief.md`)
  and the handoff (`docs/handoff/phase1-handoff.md`).
- No real usage data yet: nothing has run on the Wyse. Do not claim tested performance or user results.

## Product Principles

1. Home always wins: whatever happens, one press brings the viewer back.
2. Readable from the sofa: large text, high contrast, one obvious focus.
3. Nothing to learn: the same keys do the same things on every screen and in every shell.
4. Light on the hardware: nothing moves or runs that does not need to.
5. Maintained from afar: everything the TV can set, `launcherctl` can set too.

## Accessibility & Inclusion

- Text at least 7:1 on its background, labels at least 4.5:1, a focus ring visible on every tile colour,
  large text readable from three metres; findings on focus, text size and contrast block a screen.
- Movement can be switched off; Lite mode on every screen.
- Remote-only use must reach everything; mouse users get an on-screen Home button.
