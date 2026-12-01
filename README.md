# juoksevajohtaja.fi

[![Node.js CI](https://github.com/paazmaya/juoksevajohtaja.fi/actions/workflows/linting-and-unit-testing.yml/badge.svg)](https://github.com/paazmaya/juoksevajohtaja.fi/actions/workflows/linting-and-unit-testing.yml)

Web site of the "running leader" podcast, available at [`juoksevajohtaja.fi`](https://juoksevajohtaja.fi),
hosted at [render](https://render.com/), and DNS provided for free by [1984](https://1984hosting.com/).

The whole site is written in Rust and runs as WebAssembly:

- [Leptos](https://leptos.dev/) single-page application, built with [Trunk](https://trunk-rs.github.io/trunk/)
- every route is pre-rendered to static HTML at build time for search engines, social previews and deep links
- one podcast player that keeps playing while browsing, including while playing the game
- the running game is a separate Trunk build, downloaded only when the game page is opened

## Project layout

```
episodes.yaml              podcast and episode metadata (audio URL, date, guest, highlights)
content/episode-N.md       episode texts: "## Tiivistelmä" (summary) and "## Vieras" (guest introduction)
crates/content/            content model, YAML/markdown parsing, RSS feed, sitemap and SEO tags
site/                      Leptos application
  style/_tokens.scss       the design system: all colors, spacing, typography, sizes, motion
  src/components/<name>/   reusable UI components, each with its own <name>.scss
  src/pages/<name>/        routed pages, each with its own <name>.scss
  src/bin/prerender.rs     writes pre-rendered HTML, feed.xml, sitemap.xml and robots.txt
  public/                  icons, images and other static files
game/                      the running game (separate Trunk build, served at /peli-app/)
e2e/                       Playwright end-to-end tests
```

## Adding an episode

1. Add an entry to `episodes.yaml` (see the comments at the top of the file).
2. Write `content/episode-N.md` with the two sections `## Tiivistelmä` and `## Vieras`.
3. Put the cover image under `site/public/images/episodes/`. Use JPEG, PNG or WebP for the real covers so that
   social media previews work (SVG is a placeholder only).

The build fails with a clear message when a field, a section or an image is missing. The audio file is hosted
elsewhere; its server must support HTTP range requests (all podcast hosts and CDNs do) so listeners can seek.

Episode 2, **Yhteinen suunta (testijakso)**, is fictional test content with a placeholder
audio URL, not a published recording. It exercises newest-first listings, episode navigation,
and a short game level with varied obstacle scales. Replace its metadata and audio URL
before treating it as a real release.

## Development

Requirements: Rust with the `wasm32-unknown-unknown` target, [Trunk](https://trunk-rs.github.io/trunk/),
Node.js, and [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) for coverage.

```sh
npm ci
npm start             # site at http://localhost:8080 with live reload
npm run serve:game    # optional, in another terminal: game for the /peli page
npm run build         # site + game + pre-render into dist/
npm run serve         # serve dist/ like the production host
npm test              # unit tests with >= 95 % line coverage, then end-to-end tests
npm run lint
```

Code that only runs in the browser (`site/src/web.rs`, the wasm entry points, the game's DOM wiring) is kept thin
and is covered by the Playwright tests instead of the coverage report.

## How it works

- **Persistent player**: the router only swaps the page content; the header, footer and `<audio>` player stay
  mounted, so navigation never interrupts the podcast. The game page embeds the game in an iframe, which keeps
  the player running around it.
- **Deep links and SEO**: `npm run build` writes a real HTML file for every route
  (`dist/jaksot/<slug>/index.html` etc.) with the page title, description, canonical URL, Open Graph tags and
  `PodcastEpisode` structured data. The WebAssembly then takes over on the same page. Unknown paths get
  `dist/404.html`. The build also publishes the podcast RSS feed at `/feed.xml`.
- **Loading**: while the WebAssembly loads, the host runs along the bottom of the screen and the pre-rendered
  content is already readable.

## Hosting

Render static site: build command `npm ci && npm run build`, publish directory `dist`. Every existing route is a
real file, so no SPA rewrite is needed for them. Unknown paths should get `404.html`; if the host does not serve it
on its own, add a rewrite rule `/*` → `/404.html`. The game moved from `/game/` to `/peli`; add a redirect rule
`/game/*` → `/peli`.

## Running Game

2D tile platform game, where two characters run towards challenges, as we all do in life, specially if you are a leader.

### Episode plans and artwork

Game plans live in `game/assets/levels/`; copy `episode_template.json` for a new plan.
These plans are separate from the podcast metadata in `episodes.yaml`.
The browser defaults to `episode_1_undisclosed.json`. Open **Ohjeet / Tietoa → Valitse jakso**
to switch between episodes, including inside the site's embedded game. Switching resets
the run without interrupting the site's podcast player.
Direct game links are `/peli-app/?level=1-1-undisclosed` and
`/peli-app/?level=1-2-yhteinen-suunta`. Register new embedded plans in
`Level::for_episode` (`game/src/level.rs`) and add their links in `game/index.html`.

The host uses the `characters/adventurer` artwork and every guest currently uses
`characters/player`. Idle, walking, jumping and victory poses are selected during play,
with the images' aspect ratios preserved.
The three `background` layers scroll at different speeds with track progress. Alternating
reflected tiles join the supplied artwork seamlessly, including when moving backwards.
The host eases ahead of or behind the guest when episode events change their relative
positions. Their gap also varies gradually over a 28-second movement cycle. While the
guest stops, the impatient host smoothly moves into the center of the screen and paces
back and forth without advancing the track or consuming the guest's stamina.
Distance remains in the HUD, without a
numbered distance scale along the bottom of the track.

Each checkpoint's `distance` places a floating question box. Jump into it from below
to open its question; walking past, falling onto it, or the host touching it does not
open it. Movement, jumping, pickups, and obstacles remain active while answering.
Questions and answer buttons stay at their box's track position and scroll with the
world, so multiple questions can remain open and be revisited by running back.
Click an answer or press **1 / 2** for the nearest open question within 300 track pixels.
A correct answer closes only that question after feedback; a wrong answer costs stamina
and lets you retry after feedback, without moving the runners.
Both characters render in front of question text and speech bubbles.

### Controls

Use the arrow keys / A and D to run and Space / Up to jump. Tapping the canvas also
starts the run or jumps. There is no bottom touch-button bar.

On a phone, choose **Ota liikeohjaus käyttöön** and allow both orientation and motion
access. HTTPS (or localhost) and a supporting browser/device are required; the embedded
game also delegates accelerometer and gyroscope access. Hold the phone still in your
usual playing position while enabling controls to calibrate neutral. Tilt right to
run forward, left to go back, and return to neutral to stop. A dead zone avoids drift.
Lift the phone briskly upward to jump; gravity compensation and a cooldown prevent
ordinary tilt or a sustained lift from repeatedly jumping.

Rotating the screen or returning from another app recalibrates neutral and stops held
movement. Denied permissions, unsupported sensors, and missing sensor data are reported
in the permission panel; keyboard and canvas controls remain available. Sensor tests
use simulated readings; lift sensitivity should also be checked on physical phones.

Place obstacles explicitly in the plan's `obstacles` array:

```json
[
  { "position": 650, "name": "hurdle" },
  { "position": 1400, "name": "cactus", "scale": 1.5 },
  { "position": 2200, "name": "meeting", "width": 40, "height": 42 }
]
```

`position` is the horizontal distance from the start in track pixels; `name` selects
`assets/obstacles/obstacle_<name>.png` (`hurdle`, `cactus` or `meeting`). `scale` defaults
to `1` and multiplies both the drawing and collision box. Optional `width` and `height`
set the base size (defaults: 40 by 45 pixels). Positions must be within the track and
dimensions and scale must be finite and positive. Legacy `distance` and `kind` keys
are still accepted.

Technologies used while creating the game:

- Rust, https://www.rust-lang.org/, programming language
- Bevy, https://bevyengine.org/, game engine
- Rapier, https://rapier.rs/, physics engine
- Kenney, https://www.kenney.nl/, game assets such as images
  - https://www.kenney.nl/assets/platformer-characters
  - https://www.kenney.nl/assets/toon-characters-1
  - https://www.kenney.nl/assets/platformer-bricks
- LDtk level editor, https://ldtk.io/
- WebAssembly, to run fast on a web browser
