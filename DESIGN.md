---
name: Pixelago
description: A dark node editor for image models, the category standard at full craft, one design language natively and in the browser.
colors:
  canvas: "#1b1b1e"
  dot: "#2e2e33"
  panel: "#212124"
  raised: "#2a2a2e"
  raised-hi: "#333338"
  raised-active: "#3a3a41"
  field: "#18181b"
  hair: "#323237"
  hair-strong: "#3f3f46"
  text: "#e7e7ea"
  text-body: "#c9c9cf"
  muted: "#a1a1aa"
  faint: "#8a8a93"
  accent: "#4f8cff"
  accent-text: "#9cc0ff"
  ok: "#3fb27f"
  warn: "#e5a83b"
  err: "#ef5350"
  err-text: "#ff8a87"
  err-edge: "#7a3333"
  carrier-text-encoder: "#f0c94b"
  carrier-diffusion-model: "#b48cff"
  carrier-vae: "#ff6b6b"
  carrier-conditioning: "#ff9f43"
  carrier-latent: "#f472b6"
  carrier-image: "#4fb8e8"
  carrier-mask: "#6fd8a0"
  carrier-other: "#b4b4bb"
  kind-loader: "#285388"
  kind-conditioning: "#006344"
  kind-sampling: "#5b4481"
  kind-image: "#005e78"
  kind-modifier: "#763a64"
  kind-output: "#813935"
  kind-other: "#3a3a40"
typography:
  wordmark:
    fontFamily: "Geist Bold"
    fontSize: "14px"
    fontWeight: 700
    letterSpacing: "0.12em"
    textTransform: "uppercase"
  headline:
    fontFamily: "Inter SemiBold, Inter, sans-serif"
    fontSize: "15px"
    fontWeight: 600
  title:
    fontFamily: "Inter SemiBold, Inter, sans-serif"
    fontSize: "12.5px"
    fontWeight: 600
  body:
    fontFamily: "Inter, sans-serif"
    fontSize: "13px"
    fontWeight: 400
  body-dense:
    fontFamily: "Inter, sans-serif"
    fontSize: "12.5px"
    fontWeight: 400
  label:
    fontFamily: "Inter, sans-serif"
    fontSize: "11px"
    fontWeight: 400
  label-section:
    fontFamily: "Inter SemiBold, Inter, sans-serif"
    fontSize: "10.5px"
    fontWeight: 600
    letterSpacing: "0.6px"
  mono:
    fontFamily: "Hack, ui-monospace, monospace"
    fontSize: "12px"
    fontWeight: 400
  mono-figures:
    fontFamily: "Hack, ui-monospace, monospace"
    fontSize: "11px"
    fontWeight: 400
rounded:
  hairline: "2px"
  control: "5px"
  group: "6px"
  menu: "0px"
  node: "7px"
  window: "8px"
spacing:
  hair: "2px"
  xs: "4px"
  sm: "6px"
  md: "8px"
  lg: "10px"
  xl: "12px"
  panel: "14px"
  grid: "24px"
  control-height: "26px"
  row-height: "22px"
  value-row-height: "24px"
  node-padding: "6px"
  node-width: "250px"
  left-sidebar-width: "320px"
  right-sidebar-width: "380px"
  sidebar-min-width: "320px"
  status-height: "24px"
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "#ffffff"
    typography: "{typography.title}"
    rounded: "{rounded.control}"
    padding: "4px 10px"
    height: "{spacing.control-height}"
  button-default:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.text}"
    typography: "{typography.body-dense}"
    rounded: "{rounded.control}"
    padding: "4px 10px"
    height: "{spacing.control-height}"
  button-default-hover:
    backgroundColor: "{colors.raised-hi}"
  button-default-active:
    backgroundColor: "{colors.raised-active}"
  button-ghost:
    backgroundColor: "transparent"
    textColor: "{colors.text-body}"
    typography: "{typography.body-dense}"
    rounded: "{rounded.control}"
    padding: "4px 10px"
  button-ghost-hover:
    backgroundColor: "{colors.raised-hi}"
  button-danger:
    backgroundColor: "transparent"
    textColor: "{colors.err-text}"
    rounded: "{rounded.control}"
    padding: "4px 10px"
  input-field:
    backgroundColor: "{colors.field}"
    textColor: "{colors.text}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "{spacing.control-height}"
  number-field:
    backgroundColor: "{colors.field}"
    textColor: "{colors.text}"
    typography: "{typography.mono}"
    rounded: "{rounded.control}"
    height: "{spacing.control-height}"
  tab-active:
    backgroundColor: "{colors.raised-hi}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    padding: "4px 10px"
  tab-inactive:
    backgroundColor: "transparent"
    textColor: "{colors.muted}"
    padding: "4px 10px"
  palette-row-hover:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.text}"
    typography: "{typography.body-dense}"
    rounded: "{rounded.control}"
    height: "26px"
  node-body:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.text-body}"
    rounded: "{rounded.node}"
    width: "{spacing.node-width}"
  node-header-sampling:
    backgroundColor: "{colors.kind-sampling}"
    textColor: "#ffffff"
    typography: "{typography.title}"
    height: "26px"
  status-bar:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.muted}"
    typography: "{typography.label}"
    padding: "3px 10px"
    height: "{spacing.status-height}"
---

# Design System: Pixelago

The tokens live in Rust: `src/theme.rs` is the source of truth (functions such as `theme::panel()` and `theme::accent()` for the colours that change with the theme or the accent, constants such as `theme::OK` and `theme::WARN` for those that do not; `carrier_color`, `kind_color`, `primary`, `ghost`, `danger`, `section`, `dot`, `magnifier`, `selectable` and `choose` (toggles and choices: no border in any state, the fill alone showing hover and selection, so they never move on hover), `search` (the search field: the magnifier painted inside at 16 px, the text 32 px in, 7 px above and below); `apply` sets egui's style from them). Sizes are egui points, which are logical pixels in both builds. The same values draw natively (eframe on wgpu) and in the browser (WebAssembly); there is no per-OS look.

## Overview

**Creative North Star: "The Quiet Workbench"**

Pixelago is the familiar dark node editor, made with the care of Blender's node editor, the panel polish of Linear and Figma, and the density of Nuke and Houdini. It has no theme of its own. The interface is a set of untinted greys so that the images it makes are judged on neutral ground, and colour is spent only where it carries meaning: one blue for selection, focus and Run; a colour per carrier on wires and sockets; a colour per node kind on headers; red for problems.

It is dense and calm for sessions of many hours in a dim room. Text is Inter at 11 to 15 px, figures (times, counts, values, sizes) are monospace, and every control sits on a 26 px row. Depth comes mostly from tonal steps between canvas, panel, raised and sunken field, with real shadows only on things that float: nodes, popups and windows. The graph gets the space; the 320 px left sidebar, 380 px right sidebar, top bar and 24 px status bar serve it.

A node shows its own state where it happens: a cached chip, a running step counter with a thin accent bar under the header, its time when done, dimmed while queued, a red border and the reason under it when something is wrong. Level of detail keeps a 200-node graph at 60 frames a second: text from 45 % zoom, widgets on the node from 60 %, socket rings, rounded corners and hairlines only from 35 %.

**Key Characteristics:**
- Untinted neutral greys; nothing in the chrome competes with the image.
- One blue accent, used for selection, focus, progress and Run only.
- Colour by meaning: carriers on wires and sockets, the Jewel palette on node headers.
- Inter for words, monospace for figures, right-aligned.
- One 26 px control height; 5 px corners on controls, 7 px on nodes.
- State drawn on the node, never only in a log.

## Colors

A neutral grey ground, one blue, a set of semantic carrier colours, and an even-lightness jewel set for node kinds.

### Primary
- **Signal Blue** (`theme::accent()`, #4f8cff): selection outline on nodes (2 px, outside), focus and active-widget strokes, Run and the main button of a window or card, progress fills (node bar and status bar), the box-select outline (with a 10 % fill) and text selection (35 % fill). Never decorative.
- **Signal Blue Text** (`theme::accent_text()`, #9cc0ff): the accent as text: links and the text cursor.

### Secondary: carriers (wires and sockets)
`theme::carrier_color(name)` colours a wire and its sockets by the name of the output that makes it. The palette dots that list what a node makes use the same colours.
- **Encoder Yellow** (#f0c94b): `text_encoder`.
- **Model Violet** (#b48cff): `diffusion_model`.
- **VAE Red** (#ff6b6b): `vae`.
- **Conditioning Orange** (#ff9f43): `conditioning`, `positive`, `negative`.
- **Latent Pink** (#f472b6): `latent`.
- **Image Blue** (#4fb8e8): `image`.
- **Mask Mint** (#6fd8a0): `mask` (Load image's, for inpainting).
- **Unknown Grey** (#b4b4bb): any other carrier.

### Tertiary: the Jewel palette (node headers)
`theme::kind_color(kind)` colours a node header by its kind. All six sit at one OKLCH lightness (0.44) and chroma (0.10), so no kind shouts louder than another and white titles read on all of them.
- **Loader Sapphire** (#285388), **Conditioning Emerald** (#006344), **Sampling Amethyst** (#5b4481), **Image Teal** (#005e78), **Modifier Garnet** (#763a64), **Output Ruby** (#813935), **Unclassed Slate** (#3a3a40). The editor's own value nodes are **Value Olive** (#4a4f2a).

### States
- **Ready Green** (`theme::OK`, #3fb27f): the engine status light when connected (Warn while starting, connecting or reconnecting, Error when not connected).
- **Waiting Amber** (`theme::WARN`, #e5a83b): the status light while connecting; egui warnings.
- **Problem Red** (`theme::ERR`, #ef5350): the problem border on a node (1.5 px, inside), the problem badge, the status light when disconnected.
- **Problem Text** (`theme::err_text()`, #ff8a87): every problem written as text: the reason under a node, a bad input's label, "not connected", the problem count, error status.
- **Danger Edge** (`theme::ERR_EDGE`, #7a3333): the outline of the Stop button while a job runs.

### Neutral
- **Canvas** (`theme::canvas()`, #1b1b1e): the graph's ground.
- **Grid Dot** (`theme::dot_color()`, #2e2e33): the background grid's colour (24 px unless Grid size says otherwise), moved toward or past it from the canvas's by Grid strength, major lines twice as far; at 60 % strength once the step is under 14 px on screen.
- **Panel** (`theme::panel()`, #212124): top bar, left and right sidebars, status bar, menus, windows, zoom controls.
- **Raised** (`theme::raised()`, #2a2a2e): node bodies, default buttons, palette-row hover, socket rings.
- **Raised Hover** (`theme::raised_hi()`, #333338): any hovered control, the shown tab.
- **Raised Pressed** (#3a3a41, set in `style`): a pressed control.
- **Field** (`theme::field()`, #18181b): sunken surfaces: text and number fields, multiline boxes, the List and Grid switch.
- **Hairline** (`theme::hair()`, #323237): resting control borders, the right sidebar's tab rule, image frames.
- **Hairline Strong** (`theme::hair_strong()`, #3f3f46): node borders, window borders, hovered control borders, the status bar's progress track.
- **Text** (`theme::text()`, #e7e7ea): titles, values, active labels.
- **Body Text** (`theme::text_body()`, #c9c9cf): input labels, ghost-button text, help text.
- **Muted** (`theme::muted()`, #a1a1aa): output names, inactive tabs, status-bar figures, engine address, image metadata.
- **Faint** (`theme::faint()`, #8a8a93): section labels, optional unwired inputs, hints and empty-state text; the quietest text that still holds 4.5:1 on the panels.

### Named Rules
**The Neutral Ground Rule.** Every surface the interface owns is an untinted grey (equal R, G and B, or within a step of it). Images are judged against it; a tinted chrome would bias every judgement.

**The One Blue Rule.** Signal Blue means "selected, focused, in progress, or Run". It is never a header colour, a decoration or a second meaning.

**The Meaning Colour Rule.** Every other hue answers a question: what a wire carries, what kind a node is, or what went wrong. A colour that answers none does not appear.

**The Even Jewel Rule.** Node-kind colours share one lightness and chroma (OKLCH 0.44 / 0.10). A new kind gets a new hue at that lightness and chroma, never a brighter one.

## Typography

**Body Font:** Inter Regular (embedded, `assets/fonts/Inter-Regular.otf`), with egui's own fonts after it for missing glyphs.
**Emphasis Font:** Inter SemiBold (embedded, the `semibold` family, `theme::semibold(size)`).
**Mono Font:** egui's bundled monospace (Hack), `theme::mono(size)`.

**Character:** One neutral, compact sans for all words and a fixed-width face for every figure, so times, counts and values line up and do not jitter while they change.

### Hierarchy
- **Headline** (SemiBold 600, 15 px): the selected node's title in Properties; egui's Heading style.
- **Title** (SemiBold 600, 12.5 to 14 px): node titles (12.5, white on the header), template names and tasks (13), primary-button text (12.5).
- **Body** (Regular 400, 13 px): egui's Body style; the default text in panels and fields.
- **Body Dense** (Regular 400, 12 to 12.5 px): button text (12.5), left sidebar rows (12.5), right sidebar rows and help (12.5), node input and output labels (12, scaled with zoom).
- **Label** (Regular 400, 11 to 11.5 px): egui's Small style; node-header states ("queued", "failed"), menu sub-labels, node metadata (11.5).
- **Section Label** (SemiBold 600, 10.5 px, +0.6 px tracking, uppercase, Faint): `theme::section`, the heading of a group of rows: palette categories, the Properties sections (Inputs, Values). Preceded by 10 px, followed by 2 px.
- **Mono** (12 px): number-field figures, right-aligned. **Mono Figures** (11 px): running step counters and done times on node headers, per-node times in the status bar's Node times list, image size, shortcut keys.

### Named Rules
**The Figures Are Mono Rule.** A number the user reads as a measurement (a time, a step count, a value, a size, a shortcut) is set in the monospace, right-aligned where it sits in a column.

**The Five Sizes Rule.** Interface text stays between 10.5 and 15 px. Nothing is larger than the node title in Properties; a bigger size is a sign the hierarchy should come from weight or colour instead.

## Layout

A fixed editor frame around a free canvas. The top bar (about 40 px: 10 px side and 6 px vertical margins around a 26 px control row) holds, left to right, the wordmark (PIXELAGO in Geist Bold capitals, 14 px, tracked 0.12 em; `theme::wordmark`; Geist is embedded only for it, under the SIL Open Font License, assets/fonts/Geist-OFL.txt) and the menus (File, Edit, View, Run, Engine, Help); at the right, the engine status light and its button (the address when connected, else "Starting engine…", "Connecting…", "Reconnecting…", all Muted, or "Engine not connected" in Text; its panel has the address, what the engine reports, and what can be done: Disconnect; Stop Engine; Connect Now and Stop Trying; or Start Engine, primary, where there is one to start, and Connect), and natively the window's own buttons (the window has no desktop title bar unless Preferences, Interface, Window asks for it): a Hairline separator, then minimise, maximise (restore when maximised) and close, side by side, each 36 px wide and the bar's full height, close meeting the window's right edge; 10 px glyphs in 1 px Body Text strokes, a Raised Hi fill on hover, close a red fill (#e81123) with a white glyph. The bar's empty space drags the window and a double-click maximises or restores it; the window's edges (5 px) and corners (10 px) resize it, and a Hairline Strong outline marks its edge while it is not maximised. The window opens as it was last closed: maximised or full screen, or at its last size (`window.json` beside the settings; its position is the desktop's to choose, as Wayland requires). Both sidebars start closed, only their rails showing, until a tab is clicked; each is then kept as it was left. Under it, the 34 px strip of workflow tabs (the document names and their unsaved dots). Below that, on the left, the 52 px rail of the left sidebar and beside it its panel (320 px by default and at least, the same least as the right sidebar's; resizable, its width kept on every tab and between runs; 14 px margins, as the right sidebar has; folds away), the canvas in the middle (with the run bar floating at its top middle), the right sidebar on the right (380 px by default, 320 px at least, resizable, 14 px margins; folds away) with its 52 px rail of tabs beyond it at the window's right edge, and the 24 px status bar along the bottom (10 by 3 px margins: progress bar, message, per-node times on the left; graph size and problem count on the right, and natively "Update available" in Accent Text, frameless, when a newer Pixelago is out: it opens a window (Pixelago and the version as its title, the release date, the notes scrolling past 220 px, what Install does with the package's size, a primary Install, ghost Download and Later; a full-width progress bar "Downloading N of M MB" while it downloads; then "Pixelago N is installed" with a primary Restart now and a ghost Later, the status bar's button reading "Restart to update"; where the app cannot replace itself, a primary Download instead of Install). Install and Restart now are disabled while a job runs. Preferences, About, Updates shows the version, the daily check's switch, Check now, what the last check found, why the last install failed, and in one row Show the update and "Go back to N" (or "Return to N" after going back)).

Spacing works on a 2 px hairline step and a 4 px base: item spacing 8 by 6 px, button padding 10 by 4 px, menu margin 6 px, window margin 12 px, icon spacing 6 px. Every interactive row is 26 px tall (`interact_size`), palette rows included; node rows are 22 px, node headers 26 px, nodes 250 px wide. On a node a value row gives its label 40 % of the width and the widget the rest.

The canvas has a background grid that scales with zoom (Preferences, Canvas, Grid; View, Grid shows or hides it): Grid style Dots (square dots), Lines (the default; 1 px lines across the canvas) or Crosses (small + marks, arms 2 to 5 px); 24 px apart unless Grid size says otherwise (8, 12, 16, 20, 24, 32 or 48 px), and snapping keeps to the same step. Major lines (None; every 4, the default, 5 or 8 steps) draws every so many steps stronger (dots and crosses half as big again, at the points where two major lines meet). Grid strength (0.25 to 2.5×, 1.0 by default) sets how strongly it shows. Steps under 9 px on screen are left out (at 60 % under 14 px); with major lines on, these still show once the steps between them are left out, a little softer, so a zoomed-out view keeps something to line up against. Snapping while moving puts each dragged node, a dragged group (and what it carries) and a dragged note on the nearest grid point as the pointer goes, not once let go; snapping while resizing keeps the edges a node's, group's or note's dragged corner moves on the grid. Both are off by default. The zoom controls (Fit, zoom out, the percentage, zoom in, the minimap and full screen) float 12 px in from the canvas's bottom right. The percentage is a field in the ghost look: a click types a zoom (8 to 300 %, Enter keeps it), a sideways drag zooms, and a right-click offers 25, 50, 75, 100, 150, 200 and 300 % and Fit the workflow.

### Level of detail
Zoom changes what is drawn, not the design: from 60 % values are edited on the node with the real widgets; from 45 % to 60 % they are drawn as text (a prompt up to three lines, all ending in an ellipsis); below 45 % text and node shadows are dropped; below 35 % corners square off, hairlines and the header rule go, and sockets become plain dots. This is what holds 60 fps on a 200-node graph in both builds.

Text on the canvas that runs to more than one line (prompts and other multiline fields, Show text's box, notes, a value drawn as text, a node's error or notice) keeps the lines it has at 100 % at every zoom, each line at its place scaled (`steady`): zooming changes its size smoothly, never which word starts a line, and the live widgets break where the text drawn zoomed out does. Its wrap width zooms whole, a scroll bar's room always kept, so a bar appearing doesn't rewrap it either. Text cut short with an ellipsis (an input's label, a drop-down's value, a group's title) is cut at the letter it is cut at 100 %, at every zoom.

**The Graph Gets The Space Rule.** Panels hold to their widths and the canvas takes the rest; nothing lies over it but small floating bars and boxes (the run bar, the zoom controls and the minimap; the monitor bar and the stats box where they are on; the selection toolbar while something is selected), the console while it is open, the card of a failed run and transient popups.

## Elevation & Depth

Tonal layering first, shadows only for what floats. The stack from low to high is Field (sunken), Canvas, Panel, Raised, Raised Hover, Raised Pressed; a control's state is a step up that stack, never a glow. Three shadows exist, all soft, black and offset straight down.

### Shadow Vocabulary
- **Window** (offset 0 10 px, blur 28 px, black at 43 %): egui windows.
- **Popup** (offset 0 6 px, blur 18 px, black at 39 %): menus, drop-downs, tooltips.
- **Node** (offset 0 6 px, blur 18 px capped at 24 px, black at 35 %, both scaled with zoom): every node, only from 45 % zoom.

### Named Rules
**The Float Only Rule.** A shadow means "this sits above the surface under it". Panels, fields, buttons and tabs have none; they separate by tone and hairline.

## Shapes

Small, consistent radii and 1 px hairlines. Controls (buttons, fields, drop-downs, multiline boxes, palette rows) are 5 px (`theme::RADIUS`); the zoom-control box 6 px; menus square; windows 8 px. Nodes are 7 px (`theme::NODE_RADIUS`) scaled with zoom and clamped to 1 to 8 px, square below 35 %; the header takes the top corners only and is separated from the body by a 1 px black rule at 27 %. The cached chip is a full pill. Progress tracks and the box-select rectangle use 2 px. Sockets are circles (4.5 px radius at 100 %): a wired input is filled with its carrier colour and ringed in Raised; an unwired input is Raised with a 1.6 px carrier-coloured ring. Wires are horizontal-tangent cubic curves, 2.2 px at 100 % zoom (1 to 3.2 px).

Borders are always 1 px, except two meanings that need weight: the problem border (1.5 px, Problem Red, inside) and the selection outline (2 px, Signal Blue, 1.5 px outside the node, its radius 2 px larger).

Icons are drawn with the painter, not set as type: the search field's magnifier (`theme::magnifier`), status lights and port dots (`theme::dot`).

## Components

### Buttons
Quiet by default; only Run is loud.
- **Shape:** gently rounded (5 px), 26 px tall, 10 by 4 px padding.
- **Primary** (`theme::primary`): Signal Blue fill, white SemiBold 12.5 px, no stroke. Run, and the one main action of a window or card (Open, Save, Download, Restart Engine).
- **Default:** Raised fill, 1 px Hairline, Text colour; hover steps to Raised Hover with Hairline Strong; pressed is Raised Pressed with a 1 px Signal Blue stroke. No expansion on hover.
- **Ghost** (`theme::ghost`): no fill or stroke at rest, Body Text; the hover fill appears under the pointer. Secondary actions such as Cancel and Not now, a list's Refresh, the zoom controls, Stop when idle.
- **Danger** (`theme::danger`): transparent, Problem Text, 1 px Danger Edge outline. Stop while a job runs.


### Tabs (right sidebar)
Properties, Image, Queue, Outputs, JSON, as painted icons (src/icons.rs: sliders, a framed picture, a list with a play mark, a door frame open on its right, an arrow coming out through it, a pair of braces) on a 52 px rail down the window's right edge, the mirror of the left sidebar's rail: 24 px icons in 40 px squares 6 px apart from 10 px down, a Hairline on the rail's inner side; each tab's name is its tooltip. The shown tab is Raised Hi with the icon in Text and a 2 px Signal Blue mark at the rail's outer edge; the others are bare in Muted, Raised on hover. Clicking the shown tab folds the right sidebar away (the rail stays); any tab opens it again. The tab and whether the right sidebar is open are kept in the settings. While jobs run or wait, Queue carries their count as a Signal Blue badge (white 9.5 px figures, 14 px tall, ringed in Panel) at its top right. The right sidebar's content starts at its top, 14 px in.

An image on a node has its size in pixels under it ("1200 × 880", 11 px mono in Muted, centred, in a 16-unit line of its own): Load image's from the file, before any run; Save image's from its last run; Compare images' two as "A 300 × 220" and "B 1200 × 880", each under its side. A sampler's preview has none. The size is also under the picture in Properties, in the Image tab and the viewer, and in a file's tooltip in Inputs and Outputs once its thumbnail is loaded.

Compare images shows its two pictures in one place once a run has made both: A left of a white line, B right of it, each named by a small letter at its bottom corner. The line follows the pointer over them and stays where it leaves. Pictures of one shape (within 3 %) line up exactly, whatever their sizes; one of another shape is shown whole inside the first's place, not stretched.

The image viewer opens a picture over the whole window: from a node's picture (View, or a double-click), the Image tab (View, or a click on the picture) and the right-click menu of a picture in Inputs or Outputs. Black at 92 % behind it; a 44 px Panel bar at the top with the file's name, its size and the zoom at the left, and Fit, 100%, Save copy (Download in the browser) and close at the right. The picture is fitted at first (never enlarged), its zoom counted in the screen's own pixels; scrolling or pinching zooms at the pointer (2 to 3200 %), any drag moves it (never out of view), a double-click goes between fitted and 100 %, and from 200 % its pixels show as squares. Shown smaller than half its size it is averaged down first, so fine detail does not shimmer. For a recent run's picture, arrows at the sides (and ← →) go to the newer and older ones. Compare images' two open together, zoomed and moved as one, the zoom counting the larger's pixels (the smaller is enlarged to match, smoothly until 200 %): a white line between them with a 10 × 36 px handle (Accent under the pointer), which a drag moves; it stays in view however far they are zoomed; no Download. 0 fits, 1 is 100 %; Esc or a click beside the picture closes it. No key reaches what is under it, and what the status bar says meanwhile shows at the bottom.
On a node, View and Download (26 px, painted icons on a Panel plate with a Hairline Strong edge) show at the top right of its picture while the pointer is on it, from 60 % zoom and where they fit. Load image's has View alone, disabled while not connected; a sampler's preview has neither. A run's pictures are kept as the files they are, so both work without the engine, and what is saved carries its workflow.

The Image tab's buttons under the picture: View; Save copy (Download in the browser), natively Save as…, Use as input, and, for a picture that carries its graph, Open its workflow and Use its seed (each node here with a seed takes the seed of the node of the same id and type in the picture's graph, and keeps it fixed; so does the choices' seed when a text here picks; the status line says how many, or that none matched).

### Inputs / Fields
- **Text field:** Field fill, 1 px Hairline, 5 px radius; focus strokes Signal Blue; text cursor 1.5 px Signal Blue Text. The palette's search field reserves 32 px on the left for the drawn magnifier.
- **Number field:** one rule for every number: the full width of its column, a Field plate with a 1 px Hairline, the value at the left in 12 px monospace (where a drop-down's value starts), and − and + at the right (a press steps once, and repeats while held). A click types a value; a drag changes it, snapping to the input's step on release, a tenth as far with Shift and ten times as far with Ctrl. On a node and in Properties, a number or choice that is not at its default has an accent dot after its label, and a double-click on the label puts the default back.
- **Fill field (a slider):** an input the catalog marks as a slider (a small range: Colour/depth control's start and end) is the same number field, filled from its left edge to its value in Signal Blue at 28 %. A drag anywhere along it sets the value where the pointer is, in the input's steps, with the horizontal resize cursor; a click types a value.
- **Unused value:** a value its type ignores while a wire is in (the catalog's `unused_when`: Empty latent's width and height with an image wired, whose size it takes) shows "from the image" in Faint in place of its field in Properties, as the node's value text, and greys its widget on the canvas (kept, not sent as anything else).
- **Drop-down:** on a node and in Properties, a Field plate laid out as a number field, its text cut short with an ellipsis and a small Faint arrow at the right (elsewhere egui's combo box in the default button style); ↑, ↓ and Enter work in its list, a list of more than 8 choices has a filter field, and a file drop-down opens with a filter field focused, lists subfolder paths under the folder, and says so in Faint when nothing matches. A model file shows the family the engine read from it after its name, "  ·  MOSS-Image" in Faint; a file that is not a model Pixelago runs is Faint itself, with why as its tooltip (it can still be chosen: the check then says why on the loader).
- **Scroll bar:** a 6 px bar in a column of its own beside what scrolls (4 px from it), never over it: the handle Raised at rest, Raised Hi on hover with a Field track, the pressed fill while dragged; hidden while nothing is near it (egui's solid scroll style).
- **Multiline box:** a framed Field plate (1 px Hairline, 5 px radius, 6 by 4 px inner margin) whose text scrolls inside it; it never grows past its rows. Two buttons follow its label: "Open in a larger editor" (a window of its own for long texts) and "Copy the text".

### Node (signature component)
- **Body:** Raised, 250 px wide, 7 px corners, 1 px Hairline Strong border inside, Node shadow.
- **Header:** 26 px, the Jewel colour of its kind, a collapse chevron at its left, then the white SemiBold 12.5 px title 22 px in; its state at the right, 10 px in, in white at 67 %: "cached" in a pill on black at 27 %; the step counter ("12 / 25", Mono Figures, full white) while running; the time ("1.84 s", Mono Figures) when done; "queued" in Label; "failed" in Label in a light red.
- **Running:** a 3 px bar under the header, Signal Blue over a dark blue track (#2f3c57).
- **Queued:** the whole node dimmed under Canvas at 35 %.
- **Problem:** a 1.5 px Problem Red border inside; below the node, 8 px down, a 14 px red badge and the reasons in Problem Text, wrapped to the node's width; the bad input's label turns Problem Text.
- **No picture yet:** a node that takes a picture and has none (Load image) has a 60 px box where the picture will be, canvas-coloured at half strength, with a Choose Image… button and "or drop one here" in Faint under it. Its drop-down lists the images the engine has. Once it has one, another from this computer is dropped on it or chosen with Choose Image… in Properties.
- **Spacing:** 6 px under the header, then the socket rows (24 px each, as tall as a value's row, so a field shown as a socket takes the same room), then straight after them the value rows (24 px each: a 20 px widget, drawn at that height so nothing is cut, 2 px above and below it, so 4 px between widgets; a one-line value's text, a drop-down's included, is 12 px, as the numbers are, with 2 px above and below it in a drop-down; a multiline prompt keeps the body size), and 8 px at the bottom. A label sits at its row's middle, level with its widget's text.
- **Rows:** input labels left in Body Text (Faint when optional and unwired), output names right in Muted, values in the widgets above (a loader whose only value is its file, such as Load VAE, Load diffusion model or Load text encoder, has no "file" label: its dropdown spans the row, 8 px in from each side); a picture node shows its image fitted with a 1 px Hairline frame.
- **Selected:** the 2 px Signal Blue outline.

### Wires and sockets
Carrier-coloured cubic curves, leaving and arriving level; their handles reach at least 40 px (at 100 %), less for ends close together (a third of the distance), so a short wire is nearly straight rather than an S. While a wire is dragged, sockets that cannot take it fade to 50 %, as do all output sockets.

A dragged wire's loose end snaps onto the nearest socket that can take it once the pointer is within 22 screen pixels of that socket, the same at every zoom: the wire then ends on the socket, which is filled in its carrier colour inside a halo (the carrier at 22 % with a 1.5 px carrier ring, about 2.4× the socket's radius). With no socket that near, a pointer over a node's body snaps to the socket a drop there takes: its first input that fits, a free one first (or its first output that fits, for a wire drawn backwards); a collapsed node's sockets snap this way only, at its header's middle. It stays snapped until the pointer is 46 px away, or within 22 px of another socket that can take it, or over another node's body, so it neither flickers at the edge nor needs aiming at the socket itself. Releasing while snapped connects there; a wire from an output dropped elsewhere on empty canvas opens the search with the node types that take it.

While snapped, a label follows the pointer, 16 px right and 14 px below it: 12 px Text on Raised with a Hair Strong border and a 5 px radius, naming the node and socket the drop connects ("→ Sample · negative" toward an input, "← Load VAE · vae" from an output, "← Load VAE · vae · 3 wires" for a fan).

- **Backwards:** dragging out of an empty input draws a wire back from it; it snaps onto outputs that fit (the other sockets dim, the inputs too) and connects on release. Let go anywhere else, nothing changes.
- **Fan:** Shift-dragging a wired output picks up all its wires at once, each drawn from the pointer through its dots to its input; they snap onto another output that fits every input they go into (not on those inputs' nodes) and move there together on release, keeping their dots. Let go anywhere else, they stay where they were. Shift on an unwired output drags an ordinary wire.
- **Edge pan:** with a wire in hand, the pointer within 40 px of the canvas's edge (or past it) pans the view toward that edge, up to 900 px a second, faster the nearer the edge.

### Palette
A search field, then categories under Section Labels; each row is 26 px with its outputs' carrier dots (3 px radius, 8 px apart) at the left and the title at 36 px in 12.5 px Text; hover fills the row in Raised with a 5 px radius.

### Status bar
24 px Panel strip: a 140 by 4 px progress bar (Signal Blue over Hairline Strong, 2 px radius) while running, the message in Text (Problem Text on error), cut short with "…" to the room left; at the right, laid out first so nothing on the left can push it off, "Node times" in Muted (after a run; on hover, the last run's nodes a line each, names in Muted 11.5 px and figures in Mono Figures), the problem count and graph size, and at the far right the Console button (selected while the console is open; a 3.5 px Error dot at its top right when an error came while it was closed). View → Show console (Ctrl+`) opens and closes the console too.

### Console
Over the canvas's lower part (45 % of its height at first; its top edge drags it from 15 to 92 %), a Panel sheet with a Hairline Strong top edge and a soft upward shadow, no corners. A 30 px header: "Console" in 12.5 px semibold, and at the right "Errors only", Clear, Copy, natively Open Log, and Close. Under a hairline, the lines in the 12 px mono, unwrapped (it scrolls both ways, and keeps to the newest): the engine's in Body Text without its program name, the app's in Accent Text, errors in Problem Text. The app's notes are its errors (each once) and a run's end; the engine says each job's start, each node's time, and why a job failed. The last 3,000 lines are kept. The text is selected by dragging over it, across lines (the selection colour behind it; past an edge it scrolls), a word by double-click, a line by triple-click, further by Shift+click. A right-click opens a menu: Copy, Select all, Clear; outside the selection it takes the line under it first. Ctrl+C and Ctrl+A are the console's while it was pressed last, else the canvas's. The header's Copy takes the selection, or every line shown when there is none.

### Failure card
A failed run or an engine that stopped also floats a card over the canvas, 10 px under the run bar (and the monitor, when it sits under it), centred, 520 px wide: Panel with a 1 px Error Edge border, 8 px corners and a soft shadow (0, 3 px, blur 14, black at 35 %). An Error dot and the title in 13.5 px semibold ("Decode failed", "The engine stopped", "This workflow can't run yet"), the reason in 12.5 px Body Text (in plain words where the app knows the error, `src/app/run_errors.rs`: "The GPU ran out of memory.", "The engine's disk is full.", "x.safetensors is damaged, or did not finish downloading."; the console and a report keep the engine's words, and what is no fault of Pixelago's, as a full disk, offers no report), a Muted hint on what to do, then Restart Engine (primary, for a stopped engine), Choose Image… (primary, when a Load image node lacks one: the file dialog, then the upload, without going to the node), Show Node (when it is about one: its tab is shown, the node selected and centred), Show Console, natively Send Report… and Dismiss (ghost). Problems to fix in the workflow are up to four lines, each the node's name and what to do ("Load image: choose an image, or drop one on the node"), then "And 3 more problems, marked on the nodes."; that card has no Show Console or Send Report…, follows the fixes, and goes with the last of them. A node is named by the name on it and an input by its label, never by a number (`src/app/problems.rs` holds the words, for the card, the status bar, the canvas and the Node tab alike). Send Report… (and Help > Report a problem…) opens "Report a problem" (a window 620 px wide, less on a small screen, the card hidden while it is open; its parts are sized from the screen, never from the room left in the window, which made it grow with every frame): "What happened?" (12.5 px semibold) over an optional note (three rows, scrolling); "Sent with your report" over what that is and what it leaves out in 12 px Body Text, then all of it as pretty JSON in the 11.5 px mono on Field in a scrolling well (240 px at most); where it goes and for how long, Muted; then Send Report (primary) and Cancel (ghost); a spinner with "Sending…" while it goes; then "Report sent. Thank you.", the report's reference, Copy Reference and Close (primary). A failed send shows why in Error text at the top, and Send Report becomes Try Again. The next run takes it away. An engine the system killed (Linux's SIGKILL, nearly always for want of RAM) is said so, as the engine had no chance to.

### Menus
The top bar's menu titles are bare Body Text labels 2 px apart after the wordmark, square when hovered or open; each opens a square Panel-filled popup with the Popup shadow, its items square too (every menu and popup in the app is square). As in a desktop menu bar, once one menu is open, pointing at another title opens that one in its place. Items are Body Text, their keys right-aligned in Mono Figures and Faint (only keys the app itself takes; in the browser some belong to the browser), groups split by separators, items with nothing to act on disabled. Each item does what a key, button or panel does elsewhere:
- **File:** New workflow (Ctrl+N natively); Templates… (T); Open… (Ctrl+O); Open recent ▸ (the last 8 workflows opened or saved, kept in the settings; Clear the list); Save (Ctrl+S); Save as…; Save as template…; Close workflow (Ctrl+W natively); Next and Previous workflow (Ctrl+Tab and Ctrl+Shift+Tab natively); Import a file… and Export workflow…; Preferences… (Ctrl+,); natively Quit (Ctrl+Q).
- **Edit:** Undo, Redo; Cut, Copy, Paste (through egui's own clipboard events, as the keys), Duplicate, Delete, Select all, Find a node… (Ctrl+F); Bypass, Mute, Collapse, Group the selection; Align ▸ (the canvas menu's eight).
- **View:** Fit the workflow (F), Zoom in, Zoom out, Zoom to 100%; Show or Hide console (Ctrl+`); Fullscreen (F11, or Shift+F); Left sidebar ▸ and Right sidebar ▸ (their tabs as radio items, and Hidden); switches for Minimap, Stats box, Monitor bar, Grid, Snap to the grid while moving and Snap to the grid while resizing.
- **Run:** Run (Ctrl+Enter, its label saying how many); the run modes, Once, Repeat and Live; Stop; Show the queue.
- **Engine:** Connect or Disconnect; natively Start, Stop and Restart engine; Free memory; Engine preferences….
- **Help:** Keyboard shortcuts and About Pixelago, each a small centred window (About: Pixelago's version, the engine and its protocol, the address, the renderer); natively Report a problem… and Check for updates…; Developer ▸ (Every node, in a grid: a new tab with one node of each kind, unwired, to look them over, each of the Nodes tab's sections a group of its colour order, its nodes in rows of six; the 200-node test workflow; Benchmark the canvas).

### Node states (V3)
Bypassed: a Bypass Violet (`theme::BYPASS`, #a879ff) tint at 16 % over the node, a 1.5 px violet border and "bypassed" at the header's right. Muted: the node under Canvas at 60 % and "muted". Skipped (left out of a run because it needs a muted node): dimmed like queued, "skipped". Collapsed: the header alone, every socket at its middle, no labels. Resized: any width from 180 canvas units and any height down to its rows; the room goes to its picture, else its multiline fields; a multiline field's box fills its row down to the row's end (its text from the top, in as many whole lines as fit), and has its own grip: with the pointer over the box, two Faint diagonal ticks at its bottom right (3 px in, 4 and 8 px long), the resize cursor over its 14 px square; a drag makes that box taller or shorter (from three rows to 22, its label's included), the node growing or shrinking with it, and the node wider or narrower; a double-click fits the box to its text, and a second one gives it back its own five rows; the file keeps each box's height in its editor part; the text a run shows (Show text's, always, empty before its first run; any other node's once a run sends it one) is in a box right under the socket row, as a prompt's box is under its label, and of its own height whatever the text (96 canvas units by default, about six lines, in 11.5 px Body Text on Canvas at 50 %), the text scrolling and selectable inside it (drawn as a picture below the widgets' zoom), with the same grip as a multiline field's (its height kept under a key of its own); any of its four corners resizes it (12 px squares at the bottom, 8 px at the top so the collapse chevron keeps its place; groups 16 px, notes 14 px, the same for them), the opposite corner staying where it was; with the pointer over a node, group or note (or resizing it), every corner it can be resized from shows two Faint diagonal ticks, and none show otherwise, selected or not (on a node's header in white at 55 %; not on a locked or collapsed node or a locked group); and over a corner (and while resizing from it) the pointer turns to the resize cursor along that corner's diagonal. Over what a drag moves (a node that is not locked, an unlocked group's title band, a note, a reroute dot) the pointer is an open hand, closed while it moves; panning (a right- or middle-drag) and dragging the minimap's view show the closed hand too. Holding Space over the canvas (while no text field has the keyboard, and only while no command has Space for its key) shows the open hand over everything, and a left-drag anywhere, over nodes, their fields, groups and notes included, pans; a click does nothing. A drop-down on a node takes its own click, so it shows the plain pointer, not the hand. A seed has a mode button just after its label, in the accent: Fixed an equals sign, Random a wiggly arrow (up over a hook, down to the bottom left, a swoop up to the right into an arrowhead), Increment an arrow up, Decrement an arrow down; Raised Hi on hover. A click opens a menu: "On each run" (Faint) over Fixed, Random, Increment and Decrement. Beside it, ↺ puts back the seed of the last run once it has changed. Zoomed out past the widgets, a changing seed says so after its label instead ("seed · random", "· +1", "· −1"). Seeds change as a run is sent, so the seed shown is the one the picture was made with (Preferences, Interface, Runs: "Change seeds before each run", on by default; off, they change after it, showing the next run's).

### Groups, notes, dots, minimap (V3)
Groups take one of seven colours (`theme::GROUP_COLORS`: grey, blue, green, violet, teal, pink, amber) as a 7 % fill, a 24 % title band 30 canvas units tall, and a 45 % hairline, with square corners (Signal Blue 1.5 px when selected); the title is semibold 15 at zoom, never under 9 px, so regions stay named zoomed out; two diagonal ticks mark its resize corners while the pointer is over it. Notes are a warm dark card (`theme::note_colors`: Sand by default, #2e2c25 with a #3e3a2d strip) with a faint "Note" label, Hairline Strong border, text edited in place from 60 % zoom. Reroute dots are 5 px discs (3 to 7 px with zoom) in the colour of what passes through them, ringed in Canvas (Signal Blue when selected). The minimap sits 8 px above the zoom controls and as wide as them (they keep one width: the zoom figure has a fixed 48 px box), a Panel card with node boxes in their header colours, groups as tints, the selection in Signal Blue and the view outlined in Body Text. The canvas has no right-click menus: a right-click selects what is under it (on empty canvas it opens the node search); the selection toolbar holds what a menu would for nodes and groups, and a note or dot is removed with Delete (a dot also with a double-click).

### Right sidebar width and Outputs
The right sidebar keeps the width it is dragged to on every tab (each tab, in both sidebars, is laid out at exactly the panel's width: what would be wider is cut short, wrapped or cut off at the edge, never widening the panel) and remembers it between runs (the preferences' `right_width`, 320 to 1600 px); Properties' fields stretch with it. Outputs is the engine's output folder in the file browser (see the Workflows tab: the same rows, tiles and controls), as a grid newest first until changed; an engine before protocol 16 shows the old Gallery instead: a grid of square cells, as many columns of at least 120 px as fit, widened so a row spans the panel exactly with 6 px gaps; each cell is Field with 4 px corners, its image fitted whole inside it (contain, aspect kept, 3 px corners), and a 1.5 px Signal Blue ring on hover.

### Queue tab (V4)
A right sidebar tab (the list icon), with the number of jobs as a badge on it while any run or wait. Three sections under Section Labels: Running (an Signal Blue dot, the job's label in Text, its number in Mono Figures and Faint, "another window" when it is not this window's, the step count while it samples, and a Danger Stop); Waiting · N ("Cancel all" as a ghost at the right; each row its position in Faint figures, label, number, and ghost buttons Next, ↑, ↓, ×, the impossible ones disabled); History (Refresh at the right; each run a 44 px thumbnail of its first image on Field, the label and number, its outcome as a word in its state colour — done OK green, stopped Warning, rejected and failed Problem Text — then the time it ran and how long ago in Mono Figures and Muted, and an icon button at the right that opens its workflow in a new tab; a run without a picture shows an amber square if it was stopped, a red cross if it failed). Empty states in Faint 12.5.

### Left sidebar
A 52 px rail at the window's left edge (Panel, a Hairline on its right) with six tabs, icons only, 24 px icons in 40 px squares 6 px apart from 10 px down: Nodes (two nodes joined by a wire), Models (a cube), Inputs (a door frame open on its left, an arrow going in through it), Workflows (a page with a folded corner), Variables (an x between parentheses) and Assistant (a speech bubble). The left sidebar holds what goes into a workflow (the nodes, models and workflows it is built from, its variables, and the Assistant that builds it); the right sidebar what is looked at and what comes out (the selection's properties, the image, the queue, the outputs, the JSON). The icons are painted (drawn in a 16 px box and scaled, strokes about 1.5 px), Muted, Text on hover or when shown; each tab's name is its tooltip. The shown tab is Raised Hi with a 2 px Signal Blue mark at the rail's edge. Clicking the shown tab folds its panel away (the rail stays, nothing marked); clicking any tab opens it again. The graph stays where it is on screen as the panel opens, closes or is resized, the panel covering its edge as the right sidebar does on the right (Preferences, Canvas: "Keep the workflow still when the left sidebar opens or closes", on by default; off, the graph moves with the canvas's left edge). The tab and whether the panel is open are kept in the settings. The panel beside the rail holds the shown tab, with a search field at its top (the magnifier painted inside it) and 26 px rows, Raised on hover:
- **Nodes:** the catalog in sections by what a node does, the ones every model family uses first (Models: Load diffusion model, Load text encoder, Load VAE, LoRA, Attention; Conditioning: Encode text, Encode edit, SeedVR2 conditioning, Colour/depth control; Sampling: Empty latent, Sample, Set latent noise mask, Upscale latent, Upscale latent by; Image: Decode, Decode (tiled), Encode image, Encode image (tiled), Encode image for inpaint, Load image, Save image, Compare images, Preserve unchanged; Upscale: Upscale image, Upscale image by, SeedVR2 pre-process, SeedVR2 post-process; Text: Generate text, Magic prompt, Replace text, Read JSON field, Show text). The types a shared node resolves to for each family are not listed. A shared node takes its family from what is wired into it (a loader from its file, Encode text and Encode edit from their text encoder, Sample from its model, Decode from its VAE, Empty latent from the sampler it feeds; a VAE is "FLUX.2", the latent family MOSS-Image and FLUX.2 Klein share) and then shows that family's type: a new Sample shows only seed, and steps, CFG and the rest once a MOSS-Image model is wired in; their values start at the defaults and are kept, unsent, if the model changes to a family without them. Properties names the node's shared type and its family ("Sample · Sampling · MOSS-Image"). A click adds the node, centred in the canvas's view (on top of any node there: each click lands in the same place) and selected.
- **Models:** with protocol 16, the engine's model folders in the Workflows tab's browser, the same rows, selection, keyboard, renaming, dragging, menu, trash and Undo line, with these differences. The top holds the four model folders by their names on disk, in pipeline order (diffusion_models, text_encoders, vae, loras), each with its file count; they can't be renamed, moved or deleted, and nothing is put at the top. Folders inside them come and go as in Workflows, but there is no Duplicate, and at the top New folder asks which model folder it goes in; the header has Upload too (protocol 17), which puts models from this machine into the model folder shown (at the top, a menu of the model folders asks which), as do .safetensors files dropped on the panel from the desktop, and so does Upload… in a folder's menu. A model is a cube and its full name; one that no saved workflow names is drawn in Muted. The tooltip gives its size, its family (read from the file) and "Used by N saved workflows: …". A double click, Enter or the menu's Add to the workflow adds its loader with the file set, in a free spot at the view's centre; dragging it onto the canvas adds it at the pointer (onto a loader of its kind, it sets that loader's file). Moving or renaming a model that saved workflows name asks "Update the N workflows that use it?", listing them, with a primary Update, Move only and Cancel (Esc). Update makes the engine rewrite those files, and open tabs naming it follow as one edit that can be undone; Move only leaves them naming where it was. A model that a running or waiting job uses can't be moved, renamed or deleted (the engine says which job); one moved or deleted is let go from the engine's memory. In Workflows, a graph that names a model which isn't there is drawn in error text, its tooltip naming what is missing. An engine before protocol 16: a Section Label for each folder with its file count, each file by name with the full path as its tooltip, and Refresh (ghost).
- **Inputs:** the engine's input folder in the same browser (an engine before protocol 16: a Faint line asking to update it), listing the pictures, sounds and videos it holds (by extension; sounds and videos can be listed, renamed and moved, not yet loaded). The header has Upload as well as New folder: it chooses files on this machine (natively several; in the browser one, or several with protocol 17) and keeps them in the folder shown under their own names (a free name, "name copy", if another file has it; the same file already there is used as it is), and so do files dropped on the panel from the desktop. A double click or Enter shows a picture in the Image tab; dragging pictures onto the canvas adds Load image for each, its file set, where they are let go (dropped on a Load image, that node takes the first); the menu has Show in the Image tab and Add to the workflow. A picture a job waiting or running loads can't be moved, renamed or deleted. Outputs dragged here are copied in (into the folder they are let go on), never moved: Outputs keeps them. In Outputs the menu adds Copy to Inputs, and Add to the workflow or a drop onto the canvas copies the picture into the input folder's top first and loads it from there, so the workflow keeps working if the output is tidied away later.
- **Workflows:** the engine's graphs folder as a tree (protocol 16; an engine before it: the graphs listed flat under "Saved · N", with Refresh). Its header holds the search, on a row of its own. Under it, one row: the order (Name, Newest, Largest; folders always first, by name) and a List and Grid switch (icons on a Field track, 5 px corners), then at the right the actions as painted icon buttons, their names as tooltips: New folder and the trash (how many it holds small at its corner). A panel too narrow for one row puts the actions on a row above. In the grid, Ctrl+scroll or a pinch over the tiles sizes them (64 to 256 px); each tab's view is kept in the settings (`file_views`), a list by name until changed (Inputs a grid by name, Outputs a grid newest first). The grid shows one folder at a time: a path bar over it (the tab's name, then each folder down to this one, › between; a click goes up to it, a drop moves into it), then tiles as many as fit at the size, widened to span the panel with 6 px gaps: a square (Field, 6 px corners; Raised on hover) holding a picture's thumbnail fitted whole, or a folder, a sound's bars or a video's play mark painted large, its name centred under it (12 px, the file count after a folder's); selected, a 2 px Signal Blue ring and a 12 % wash. A double click goes into a folder, Backspace goes up, the arrows move by tiles and rows. Searching lists the files found anywhere, in both views. A folder holding only files the tab does not list (another program's, in a folder they share) is not shown, and the engine refuses to delete a folder holding any. 24 px rows, indented 14 px a level: a folder has a chevron (down when open) and a painted folder, a graph a small page and its name without ".json"; an open graph has a dot after its name, Signal Blue for the tab shown and Muted otherwise. Folders come first, then files, by name. Which folders are open is kept in the settings (`open_folders`). The tree follows the folder as the engine tells it, whoever changed it. A click selects a row (the selection at 22 % accent) and opens or closes a folder; a double click opens a graph in its own tab (or shows its tab); Ctrl+click adds or takes away, Shift+click selects a range; once a click is in the tree it has the keyboard (until a click elsewhere): Ctrl+A selects all, Esc nothing, the arrows move, Enter opens, F2 renames, Ctrl+D duplicates, Delete deletes. Renaming happens in place, the name selected without its extension (a graph keeps ".json" when it is typed without it); Enter or a click away renames, Esc doesn't. Dragging moves what is selected into a folder (a file row takes it into its own folder, the room below the rows to the top): the target ringed in the accent, a closed folder opening after 0.6 s, a label at the pointer with the name or "N items". A right click offers Open, Rename, Duplicate, New folder (here), Move to ▸ (the top and every folder) and Move to the trash (or Delete…). New folder makes "New folder" (or "New folder 2"…) and renames it at once. Deleting moves to the engine's trash and leaves a line under the header, "Moved … to the trash. Undo", for 12 s (Undo puts it back, and tabs that lost their file take it back); with the engine set to delete at once, a "Delete for good?" window asks first. Open tabs follow their files when moved or renamed (and Open recent with them); a tab whose file is deleted keeps its graph, untitled and unsaved. The Trash window lists what is in it, newest first (the name, the folder it came from, how long ago, its size), each with ghost Restore and Delete (asked first), and at the foot Empty the trash (danger, asked first) and Restore all. A connection from another machine reads only, until it gives the engine's access token: a Faint line under the header says so, with a link, "Enter it…", to Preferences, Engine.

Large files (protocol 17). Uploads into Models and Inputs go a piece (8 MiB) at a time, each with its SHA-256, read off the frame as they go (natively from the file; in the browser a slice of it at a time, so a model is never held whole); the engine keeps what has come hidden beside the file and puts it in place only when whole (a model only once it opens as one), so a cut-off upload carries on from where it stopped, after a lost connection or Stop. Under the header (and the Undo line), each transfer of the tab's folder under way: Faint "Uploading" or "Downloading", its name (the path as tooltip), and at the right ghost Stop (Resume once stopped or refused) and Cancel (stops and deletes what has come); then a 16 px bar with "8.4 MB of 21.0 MB · 85 MB/s · 2 min left" (11 px; "Stopped · …", "Waiting for the engine · …" while disconnected, or why it was refused, in error text), the full text as its tooltip. A finished one leaves, its outcome on the status line. The menu of Workflows, Inputs and Outputs has Download… for what is selected: natively one file into the file chosen in a Save dialog (the Downloads folder at first) and several, or a folder, into a folder chosen, keeping their folders; in the browser each file given to the browser to save. Downloads are got a piece at a time too, natively written hidden beside where they go and put there when whole. The Image tab's Download (natively Save copy) gets a picture of Inputs or Outputs as the engine keeps it, not the PNG shown.

Fetching models (protocol 18). The engine fetches model files from an address itself, so it works with any engine, on any machine, with the app closed. The Models header has Fetch, an icon button, beside Upload: a window "Fetch a model from an address" with the address (focused; a Hugging Face file page's address is taken as its file's), the model folder (the four and the folders in them; the one shown at first) and the name (taken from the address until typed), a line saying what stops it (in error text: not https, not .safetensors, there already, being fetched) or else what the engine does (Faint), a primary Fetch (Enter) and Cancel. The window closes once the engine lists the fetch; a refusal is said in the window. Under the header, each fetch the engine holds: Faint "Fetching", its name (path and address as tooltip), at the right ghost Stop (Resume once stopped, Retry once failed) and Cancel (Clear once failed); then the same 16 px bar ("Waiting · …", "Carrying on · …", "Stopped · …", or why it failed in error text). A fetched one leaves the list, "Fetched name." on the status line. The window of models a graph needs fetches the ticked files the same way (each checked against its size and SHA-256); with an older engine the app fetches them itself, only where it knows the engine's models folder.
- **Assistant:** a conversation with a language model the engine runs (protocol 14), which builds, changes and runs the workflow, and asks before it removes nodes; with no such model in the engine's folder, it says which kind it needs.
- **Templates:** not in the sidebar: the Templates button (framed) beside the + after the workflow tabs, T (Keymap: File, Templates) and File, Templates… show and hide the Templates window. The window opens too with each new workflow (the tabs' +, New workflow, its key; Preferences, Interface, Templates: "Show templates for a new workflow", on by default), and on a start with no workflows to reopen, over the new empty tab; Esc or its close leaves the tab empty. It fills most of the window (at most 1100 by 780 px, centred), with two rows over the cards. The first: the tasks as selectable buttons (Semibold 13 px, 28 px tall: All, Create, Edit, Upscale; All each time the app starts), and at the right the search (280 px, which has the keyboard as the window opens). The second: a family combo ("Every family" and each family), the order (Recommended, the default; Newest; Name; Family; kept in the settings) and "Only installed" (only the templates whose models are all in the engine's models folder; kept in the settings; disabled while not connected) and "Custom" (only the person's own; kept in the settings; with none yet, a Faint line says File, Save as template… keeps one). Down from the search chooses the first card, the arrow keys move between cards (Up from the top row goes back to the search), Enter opens the chosen card (with none chosen, the first); a click chooses a card, a double-click opens it; the chosen card has a 2 px accent edge and is scrolled into view. Pixelago's templates and the person's own are one list, ordered together. Recommended puts the person's own first, then Pixelago's as `BUILT_IN` lists them: simple, smaller and freely downloaded ones first, those needing a file by hand or a prompt writer later. Newest orders by when a template was added (Pixelago's each say so; the person's own, when last saved), in the recommended order among those added together. Each of Pixelago's says its task; one saved by a person takes its from its nodes (no Load image: Create; SeedVR2's: Upscale; else Edit). The tasks are for pictures; what a template makes (pictures, video, sound) would be a choice above them. The cards, in rows 8 px apart as the Gallery's cells (as many as fit at most 260 px wide each, widened so a row spans the window beside the scroll bar's room, kept free when it doesn't show; every card one height, with room for two lines of name, three about it and one on its models, so filtering never resizes them): the person's own (natively in `templates/` beside the settings, a JSON file and its PNG; in the browser, local storage) and Pixelago's (MOSS-Image text to image, edit an image, guide with colour and depth; MiniMax-H3 text to image, and with the prompt expanded, also for smaller GPUs; FLUX.2 Klein text to image, edit an image, image to image, inpaint; FLUX.2 Klein 4B text to image, edit an image; Z-Image text to image, hires fix; Krea 2 text to image, style reference; Qwen-Image 2.1 text to image (Turbo, with the prompt expanded, and the base model), edit (Turbo, with the instruction expanded); Ideogram 4.6 text to image and edit, each also with magic prompt; SeedVR2 upscale an image). A card is Field with a Hairline border and 8 px corners (Raised and Hairline Strong on hover): the picture the template made, filling a band 56 % as tall as the card is wide (cut to it, centred), then 10 px in, the family and name ("Z-Image · Text to image", Semibold 13 px, Text), one plain sentence about it (12 px, Body Text, at most three lines) and, along the card's foot once the engine's file lists are known, "Installed" (OK) or what there is to download (11.5 px, Muted: "14.6 GB to download", with "+ 1 file by hand" for a file whose licence has to be accepted first). A card without a picture shows the Image icon on Raised Hi. Under the cards, past a separator, the chosen card's family and name (Muted) at the left and two buttons at the right, both disabled until a card is chosen: Open (primary; a copy in a new tab, or in the untitled, untouched one shown) and Open in current workflow (ghost; into an empty workflow it opens as Open does). Either closes the window. Open in current workflow adds the template to the workflow shown without a group around it: its nodes', groups' and notes' outlines (1.5 px accent, a faint accent fill, the name and "click to place, Esc to cancel" over them) follow the pointer, the pointer the Move cursor, until a click on the canvas (not the minimap) drops them there, the new nodes selected (one undo takes them away); Esc lets it go (and does not leave full screen). While it is placed, the view still zooms and pans with the wheel and the right or middle button; a left drag does nothing. The person's own have Delete… on right-click, asked again first. Hovering a card says its technical details (the model's variant, the steps, what to set first) and lists its model files (the person's own say first that a right-click deletes them), each with its size (as the engine has it, else as Pixelago's download list does) and "installed" (OK), "to download" (Muted) or "to get by hand" (Warn). The search field filters by name, family, line and details. File, Save as template… opens Save as template: Name, Models (filled from the graph's loader), About (optional), and whether the image in the Image tab becomes its picture (kept at 360 px on its longer side); a name already used says saving replaces it, and the button reads Replace. A Load image left empty in a template shows its Choose Image… box.

### Run bar
Stop, Run and the "× N" count (1 to 99) float in one bar at the top middle of the canvas, 12 px below its edge, centred on the canvas; with the monitor bar beside it, the two are centred together. The bar is Panel with a Hairline border, 8 px corners, 4 px padding and a soft shadow (0, 2 px, blur 10, black at 27%), as it floats over the graph. Stop is a ghost until a job can be stopped, then Danger. Run is Primary, at least 72 px wide, and says how many it queues ("Run 5"); joined to it 1 px apart (the pair's outer corners rounded, the inner square) a 22 px Primary button with a painted white chevron opens the run modes, a menu 200 px wide: Once, Repeat and Live, each a selectable row over an 11 px Faint line saying what it does, then a separator and a switch, "Live: an edit stops the running run" (off by default, kept in the settings). Each tab keeps its own mode and only the shown tab's runs.
- **Once:** Run queues the count's runs.
- **Live:** Run reads "Live" with a white dot pulsing at its left (a 3.5 px dot and a 7 px halo, 55 to 100 % strength). Once the graph has stood still 0.4 s (and no button is held), if the graph as the engine would be sent it differs from the one Live last sent (its hash, maps written in key order; moves, colours, notes and the seeds a run moves on change nothing), the tab's runs still waiting are cancelled and one run is sent; one sent run at a time is ever unanswered. It waits while the check finds problems or model files are missing, saying so once in the status bar. Entering it runs the graph as it is.
- **Repeat:** Run reads "Repeat" (with "made/total" when counted) and the dot; whenever the tab has no job queued or running, the next run is sent. The count reads "× ∞" from 0 (choosing Repeat at a count of 1 makes it ∞; leaving Repeat puts 1 back) and otherwise stops Repeat after that many. Repeat can only be chosen while a run would change something for the next (a seed set to change, a text's choices, a sequence: tried on a copy of the graph), its row disabled and saying why otherwise; a failed or rejected run ends it.
In Live or Repeat a click on Run, or Stop, goes back to Once; Ctrl+Enter still queues runs as Once does. The count is a drag field. While no engine is connected, Run, its menu and the count are disabled (Stop still ends Live or Repeat). The bar takes the clicks that land on its padding, so none reach the canvas under it, and a fit of the graph leaves 46 px at the canvas's top so the graph does not start under the bar. Ctrl+Enter still runs.

### Monitor bar
The engine machine's load (protocol 7, sent once a second), floating 12 px left of the run bar, level with it, in the same shell (Panel, Hairline, 8 px corners, 4 px padding, the soft shadow). As tall as the run bar, so the two read as one row. Five bars 84 px wide, 4 px apart, each on Field with 5 px corners: CPU, RAM, GPU, VRAM and Temp (the GPU's, filled against 100 °C). The fill is rounded on the left like its track and straight on the right, its right corners rounding only over the track's last 5 px so a full bar meets the track's corners exactly. The fill (at 45%) steps rather than blends: OK green while normal, Warning, then Problem past each bar's own levels — CPU and RAM 85% and 95%, VRAM 90% and 97% (the engine keeps models in GPU memory on purpose), Temp 80 °C and 90 °C; the GPU's load stays green, as a busy GPU is the point. Signal Blue is not used here (The One Blue Rule). The label sits left at the run bar's button size (12.5 px, Body Text), the figure right in the 12 px mono. A figure the engine cannot read shows a dash on an empty bar. Each bar's tooltip says it in full ("RAM: 29.6 of 125.6 GB in use"). The two bars are centred on the canvas together; on a canvas too narrow for both side by side, the run bar is centred and the monitor goes under it, centred. Shown as soon as the engine is known to send its load (protocol 7), with dashes until its first figures, so the run bar does not move when they come; hidden otherwise; Preferences, Canvas: "Monitor bar" (off by default).

### Stats box
A 150 px box pinned 12 px from the canvas's bottom left, Panel with a Hairline border and 6 px corners, painted (no widgets). Four rows 15 px apart: FPS, Average (mean CPU time a frame over the last second), Worst (the slowest frame in that second, in Warning past 16.7 ms) and Renderer (the backend: Vulkan, Metal, WebGPU, WebGL2). Labels in Faint 11.5, figures in Mono Figures, right-aligned. The app draws only when something changes, so with fewer than 10 frames in the last second FPS says "idle" (the box's own wake-up and the engine's once-a-second messages are not a rate); the box wakes it once a second to keep that true. The figures shown change twice a second. Preferences, Canvas: "Stats box" (on by default). The graph's problems, written at the canvas's bottom left too, start right of it.

### Workflow tabs
A 34 px strip under the top bar, Panel with a Hairline above and below, one tab for each open workflow.
- **Tabs:** each is 26 px tall with 5 px corners, 96 to 220 px wide, its name in Body Dense and truncated with an ellipsis.
  - The tab shown is Raised Hi with Text and a 2 px Signal Blue line along its foot.
  - The others are bare and Muted, Raised on hover.
- **Marks before the name:** a 10 px Signal Blue spinner while one of its jobs runs, a Signal Blue dot while one waits, and a Muted dot for unsaved changes.
- **Closing:** a painted × at the right of every tab, on a Hair Strong square on hover; a middle click also closes. Closing a tab with unsaved changes shows it first and asks in a small centred window: Save (primary), Don't save (danger), Cancel.
- **New:** a painted + for a new workflow sits right after the last tab, with the framed Templates button 6 px beside it (both at the strip's end once the tabs overflow); the new workflow, like a graph opened in a new tab, goes after the last tab.
- **Reordering:** drag a tab along the strip. It takes its place as the pointer passes each tab's middle, and the strip scrolls when the pointer nears either end.
- **More tabs than fit:** the strip scrolls sideways with the wheel or a trackpad, and a 28 px fade to Panel at an edge says more tabs lie beyond it. A chevron button at the right opens a menu of every open workflow, with a filter field, the same marks and × per row.
- **Opening:** a graph opened from anywhere gets its own tab, unless the tab shown is an untouched untitled one. Opening a graph already open shows its tab.
- **Each tab keeps its own** graph, view, selection, undo, job marks, last image and status line, and a job's marks land on the tab that ran it.
- **Between runs:** the open tabs, with unsaved changes, each canvas's view (pan and zoom) and its stacking (a node selected comes to the front; a graph is stored, saved, exported or kept as a template with its nodes bottom to top, so it opens stacked as it was left, and raising a node is no unsaved change), are kept beside the settings (`session.json`; in the browser, local storage). A reopened tab shows its graph where it was left; a graph opened fresh is fitted before its first frame is drawn, and fitted again while the canvas settles (until the view is moved, or its size holds for half a second).

### Selection toolbar
With nodes, a group or a note selected, a small bar floats 10 px above the selection, centred on it (under it when the run bar is in the way, kept inside the canvas), in the floating shell (Panel, Hairline, 8 px corners, the soft shadow). It replaces the right-click menus (a right-click selects). It is hidden while anything is dragged, but stays (and follows) while a node or group is resized. Icons only, 18 px, painted (`icons.rs`), in Muted, Text on hover; each name, with its key, is the tooltip. Hairline separators group them.
- **Nodes:** Delete | Header colour, Rename (one node only), Show in Properties, Collapse, Bypass, Lock | More. Rename (a pencil, or a double-click on the header) edits the node's name in place over its header, all of it selected; Enter or a click away keeps it, an empty name (or its type's title) goes back to the type's title. A given name is kept in the graph's editor data and shows wherever the node is named: its header, the right sidebar (the type's title then leads the faint line under it), run labels and timings. With several selected it covers the whole selection and adds Group and Align before More. Collapse and Bypass show their state on Raised Hi (Bypass in its own violet). Header colour is a swatch of the first node's colour and opens a three-by-three grid: eight muted colours (`theme::NODE_COLORS`, kept in the graph's editor data), then in the ninth place the kind's own colour, a reset (an outlined square with a circular arrow, "Reset colour"; Faint and not clickable while every node selected already shows its kind's colour). A colour picked that is the node's kind's anyway (Slate on Generate text) is kept as no colour of its own. More holds Mute (marked when on), Duplicate and, for one node, Fields as inputs (a seed's mode is its field's button); then Copy, Cut and Paste; then Group and Align.
- **A group:** Remove | Colour (a swatch; its popup the seven group colours as discs, the current one ringed in Text), Rename (a pencil: the title is edited in place, as on a double-click), Fit to its nodes (corners round a box: shrink or grow it around the nodes inside), Lock | Select its nodes (the selection becomes the nodes wholly inside, so the node bar shows), Bypass its nodes and Mute its nodes (each on when all inside are, and a click switches them back on).
- **A note:** Remove | Colour (six tints, `theme::note_palette()`, each a card and its darker strip: Sand, the default, Blue, Green, Violet, Rose, Slate).
- **Locking:** a locked node cannot be moved (with the selection, a group carrying it, or Align), resized or deleted (Delete, Cut and the bar's Delete leave it, still selected; the bar's Delete is drawn faint); a locked group's frame cannot be moved, resized or removed, while the nodes inside still move on their own. A small padlock follows the title: a node's in white at 67 %, a group's in Muted. Kept in the graph's editor data.

Preferences, Canvas, Selection: "Toolbar above the selection" (on by default).

### Choices in texts
Any text field can hold choices, picked when a run is sent: `{red|green|blue}` one of them; `{3::red|blue}` weighted (an option without a weight weighs 1); `{2$$a|b|c}` two different ones joined by ", ", `{1-3$$a|b|c}` one to three; options may hold choices of their own; `\{`, `\}`, `\|` and `\\` are the characters themselves. Braces with no `|` at their top are kept as written, so JSON or a lone `{name}` is left alone. The workflow keeps one choices seed for all its texts (in its editor part, with what it does on each run (before or after it, as the seeds): random by default; fixed, increment or decrement), each text drawing its picks from it with its node and field mixed in, so changing one text never changes another's picks. What a run sends (and what the engine keeps with its images and history) holds the picked text; its source keeps the choices and the seed, so an image reopens the workflow and runs the same picks again. In Properties, under a text with choices: "next run", the text as it will be sent (Muted, selectable; not for a value node, whose text is picked in the field it feeds), and a row of "choices", what its seed does each run, a dice button (New picks: a new seed) and the seed.

### Variables
`{{name}}` in any text is a variable's value (a name is letters, digits, `_`, `-` and `.`; spaces inside the braces are allowed; `\{` keeps a brace as itself). A name is looked up through layers, the first that has it giving the value: a sweep's item for this run, the workflow's own variables (kept in its editor part), the environment chosen, then the global variables. The environments and the global variables are the person's, kept by the engine as one library (protocol 15: `watch_variables`, `save_variables`; the browser and the native app on one engine share it), saved 0.6 s after the last change; an engine before protocol 15 has none, and the tab says so. The environment chosen is a setting of this app (`environment`), switched from the Variables tab or the run bar. Each variable is a Text, put in as it is; a List, one item a line, one picked each run; or a Sequence, its items in turn, the next one each run (back to the first after the last; it moves on when a node that uses it runs, in whichever layer it is kept). A value may hold choices; a variable is picked once a run (its list item and its choices drawn from the workflow's choices seed, with its name mixed in), so it reads the same in every text that names it, and New picks picks it again. Its value goes in as written: its braces and bars don't become choices of the text around it, and a value doesn't name other variables. Names starting with `$` are built in: `$seed` (the first seed among the nodes by number, or the choices seed), `$run` (the runs of this workflow that used it, counted from 1, kept in the workflow), `$date` (2026-12-09) and `$time` (14-05-09) where the person is (natively on Windows, in UTC), `$random` (0 to 999999; `$random:1-100` in that range; picked once a run from the choices seed) and `$model` (the model file the workflow loads, without folder or extension). What a run sends carries `"variables"`, each name its texts used with the value it was given. A text naming a variable no layer has, a list or sequence with no items, or a built-in there is not, is a problem on that field, found while editing, on the nodes a run would run; a run leaves such a name as written. A sweep queues one run for each combination of the items of every list and sequence the workflow's texts use (two items or more, from any layer; the first name's items changing slowest), each as many times as the run count says, at most 500 runs; each run's label adds its values ("subject=fox, style=oil"), and a sequence it sets does not move on.
The left sidebar's Variables tab (its icon an x between parentheses, after Workflows): a Muted line on the syntax; the Environment row (a Faint label, a 150 px combo of None and the environments, New, which adds one and chooses it), and for the one chosen its Name field (renamed when the field is left) and a bin, which asks once more in error text ("Remove Portraits and its 3 variables?") with a danger Remove and Cancel. Then the layers under Section Labels: This workflow, Environment · <name> (when one is chosen), Global; each a card per variable on Raised (6 px corners, 10 px in), or Faint "None yet.", and Add variable. A card: the name in a 13 px mono field (it takes the width the kind and the bin leave; the card's fields 8 by 6 px inside, its rows 4 px apart) (renamed when the field is left, every text of the workflow naming it following unless a narrower layer has the name; a name that is not one, or is another's in that layer, is said in error text under it and not kept), the kind's combo (100 px) and a bin at the right; the value under them (one row for a text, four for a list or sequence, "one item a line"); then in Faint 12 px where it is used (wrapped; "used in 2 texts", "not used in this workflow", or "this workflow's of this name wins here" when a narrower layer has it) with, for a list, its item count, for a sequence, which item the next run takes and a Restart button once it has moved on; and for a list, a sequence or a value with choices, "next run" with the value it will put in. Under This workflow, beside Add variable, an "Add {{name}}" button for each name the texts use that no layer has (it adds it to the workflow). Under Global, a Faint line: every workflow can use these, and a workflow's or the environment's of the same name win. Built-in values: a row for each (18 px, no gap between them), the name in the 12 px mono in a 96 px column and what the next run puts in, in Muted, cut short to the sidebar (in full, with what it is, on hover). Sweep (when there is one): the names with their item counts ("subject (3) × style (4)") and "Run all 12 combinations" ("× 2" after it with a run count of 2; disabled past 500 runs or when not connected). Last, when a variable is picked, the choices row (as under a text with choices). The run bar, once there is an environment, ends with a 130 px combo of No environment and the environments. In Properties, a text with variables has the "next run" row as a text with choices does (the choices row only when something in it is picked); hovering such a text on the canvas shows a tooltip, "Next run" in Faint over the text the next run sends.

### Value nodes and fields as sockets
The editor's own, never sent to the engine (a value node, like a Primitive). A node's number, text or choice field can be shown as an input socket instead of a widget: the node bar's More menu, "Fields as inputs" (one node selected), a checkbox for each field; the field moves up among the sockets on the left, as an optional input. Quicker: a field's socket shows at its row's left edge while the pointer is over the row (a ring in the shape's colour), and while a wire is in hand, on every field it fits; dropping a wire on it, or drawing one back from it to an output, turns the field into a socket, and a field's wire taken out and dropped elsewhere turns it back into a field. Double-clicking such a socket (shown, or shown under the pointer) with nothing wired in (or More, "Fields as inputs", "Value node for …") adds a value node 60 px to the left of the node, holding the field's value and wired into it. A value node is a small node titled after the field ("Width", "Seed") with an olive header (`kind_color("value")` #4a4f2a), the field as its one widget and one output; its output wires into any socket of the same shape (the same kind, range, decimals or choices: the port is a hash of the shape), on any node, so one value can drive several fields. A seed's value node has the seed's "after each run" control, and changes after a run of the nodes it feeds. When a graph runs or is saved, each active value node's value is written into the fields it is wired to and the value nodes are left out (a muted or bypassed value node feeds nothing: the field keeps its own value); a file keeps the value nodes, their wires and the sockets in its editor part, and a wired field is saved holding its value node's value. A text field with a wired twin (an engine input its type uses instead when wired, as Encode text's prompt and "prompt (wired)") is one row: the twin has no row of its own, the field's socket takes the twin's wire (a text from Generate text, say, not a value node), and while the twin is wired the field gives way to the twin's socket under the field's name, its typed text kept for when the wire is taken out; such a field is not in Fields as inputs, and a file keeps only the wire.

### Find a node
Ctrl+F (or Edit: "Find a node…") opens a box 340 px wide, 56 px below the canvas's top, centred (under the run bar), in the popup frame: a field ("Find a node") over up to ten 24 px rows, the nodes in reading order (top to bottom, then left to right). Each row: the node's name in Text 12.5, its type's title after it in Faint when the node was renamed, its number (#5) at the right in the 11 px mono. Typing filters by name, type title or kind; Up and Down move the picked row (Raised Hi), Enter or a click selects that node alone and centres the view on it (zoomed to 100% if the view was under 60%); Esc, Ctrl+F again or a click away closes it.

### Notifications
When the last of a tab's runs ends (done or failed) while the app is in the background (natively its window unfocused, in the browser its page hidden or unfocused), a desktop notification says "<workflow> is done" with the time, or "<workflow> failed" with the error. Natively through the system's notifications (`notify-rust`), in the browser through the page's Notification API, whose permission is asked on the first click of Run. Preferences, Interface, Runs: "Tell me when a run ends while Pixelago is in the background" (on by default).

### First start (the packaged app)
A plain egui window titled by what it asks for, centred 40 px above the middle, 460 px wide, one question at a time. "Where should Pixelago keep its models?": two sentences on what models are, how large they are and that Pixelago downloads them as they are needed. With no models folder on the machine, `~/Pixelago/models` in the 11.5 px mono, then "Use this folder" (primary; the folder is made then), "Choose another…" and "Not now" (ghost). With some found (the home folder is searched once, as the window opens), under a Section Label "Found on this machine" a 26 px row each, its path with "Use this folder" at the right, primary on the first, scrolling past 180 px; a Faint line that the folder is used as it is and nothing in it is moved; then under "Or start a new one" the new folder's row, and "Choose another…" and "Not now". A folder that cannot be made says why in error text and the window stays. A Faint note says Preferences, Engine changes it later. Put off, an empty canvas shows a Muted line and "Choose a models folder" (primary) in its middle until there is one. "NVIDIA driver" (when the engine finds no driver, or one older than CUDA 13 needs): the engine's own reason in body text, a Faint line on where the driver comes from, "Check again" (primary) and "Not now". "NVIDIA's CUDA libraries": what is missing and what Pixelago can fetch (the size, from NVIDIA's packages on PyPI, into which folder, nothing installed system-wide), "Download 462 MB" (primary) and "Not now"; while it downloads, a 6 px bar (corners 1.5 px, the accent on Hair Strong) with 6 px above and 10 px below, then "Downloading cuBLAS: 120 MB of 462 MB" in the 11 px mono; "Stop" keeps what has come, for "Carry on" later; a failure says why in error text, with "Try again". Put off, the engine waits; Engine, "Start engine" asks again. The status line says what the start waits on, and on a first start that the GPU kernels are being compiled. An engine the app started that stops by itself leaves its reason in the status line, as one sentence ("The engine stopped: " and the last thing it said, without its program name), with two small buttons beside it: "Restart Engine" and "Open Log".

### Models this workflow needs

Opens when a workflow or template is opened that names a model file the engine's lists lack (once the lists are known; not for workflows reopened at a start), when Run finds one, or when the engine refuses a job for one. Each open workflow has its own list, shown while its tab is; the list follows the workflow (a node deleted or given another file takes its row away), and a file several nodes name has one row. A plain egui window like First start's, 500 px wide: two or three body-text sentences on what is missing and what Pixelago can do about it, then a row per missing file, separated by hairlines. A row: a checkbox (Pixelago fetches it; ticked for every file it knows, disabled where it cannot write to the engine's models folder), the file name in 12 px mono, then in 11.5 px Faint its folder and the node using it, "Copy link" in the accent text when it is left to the user, and at the right its size, or a combo of the other files Pixelago knows for that input ("base, int8 · 5.41 GB"). A file Pixelago knows for the input that is already in the folder gives a Muted "You have X" with "Use it instead" (ghost). A file whose licence has to be accepted first is never fetched or ticked: its row links "1. Accept the licence" and "2. Download the file". A file found shows a green ✔ and "found in <folder>". While fetching, each row has the 6 px bar (corners 1.5 px, the accent on Hair Strong) and an 11 px mono line ("6.04 GB of 9.75 GB · 48 MB/s · about 1 min left", "waiting", "done · checked", or the failure in error text). Under the rows: where the files come from with a link to each repository's licence, the size to download and the disk's free space (in error text, "Not enough space: ...", when it is less), "Open models folder" at the right. Buttons: "Download 15.4 GB and run" (primary; "Download 15.4 GB" when "Run when ready" is unticked; "I'll add them myself" when nothing is ticked, which hides the window and keeps waiting) and "Not now"; while fetching, "Hide" and "Stop download". The checkbox "Run when ready" sits at the right: ticked when Run opened the window, unticked when opening the workflow did; the run starts in its own workflow, whichever is shown by then. A list taller than the window scrolls. Hidden, the status line says what it waits on (or the download's progress) with a small "Show Models" button.

### Paint mask window
Properties shows a Paint mask… button under the picture for a selected Load image that names a picture. It opens the picture at full size in a centred, resizable window, 80 % of the app's size at first, titled "Paint mask: <file>". A row of tools first: Brush and Eraser as a selectable pair (B, E), Size (a logarithmic slider, the brush's radius in pixels, 1 to 500; [ and ]), Clear, Invert, Undo and Redo (Ctrl+Z, Ctrl+Shift+Z; 40 steps, a stroke each), and at the right Save and Cancel. Under it, a line in Faint says what to do. The picture fills the rest on Canvas, fitted at first, opaque even where it has alpha, with a 1 px Hairline round it; the mask lies over it in Mask Mint at half opacity, sharp at each pixel. The left button paints, a stroke starting where the button went down; scrolling or pinching zooms at the pointer; the right or middle button drags the view. The brush is a circle the brush's size at the pointer, drawn in black and white so it reads on any picture. A picture with alpha opens with its transparent part painted. Save writes the picture with the paint as its alpha (painted pixels transparent) as a new PNG upload, which the node then names; the file it named before is left as it was. While the window is open the app's own shortcuts do not run.

### Preferences window
A resizable egui window (880 × 640 px to start, 760 × 360 px at least, never larger than the app's window) opened in the middle of the screen and kept in its place in proportion when the interface's scale or the app's window changes, with the Window shadow and 8 px corners. Its own 40 px title bar (egui's put the close button against the resize edge): "Preferences" in SemiBold 14 px 16 px in, a painted × in a 28 px square inset 8 px from the right (Raised Hi on hover), a Hairline under it; dragging the bar moves the window, and Esc closes it when no field has the keyboard. Below it, on the left a 204 px list of sections on Field (Interface, Appearance, Canvas, Keymap, Engine, Files, About), 28 px rows in Body Text, the shown section Raised Hi with a 2 px accent mark at its left, the others Muted (Raised on hover); a search field (the magnifier painted in it) heads the list. The page on the right (18 by 12 px margins, scrolling) starts with the section's name in Headline and a ghost "Restore defaults" at the right, then its groups under Section Labels; labelled rows put the label in a 150 px column of Body Text and the control beside it, switches line up with the controls, notes sit under them in Faint 11.5 px. Nothing in a page sets the window's size: a row of choices and a switch's name go on more lines where the page is narrow, one-line values (the renderer, the engine's status, file paths) are cut at its edge with an ellipsis and shown whole on hover, notes wrap. Typing in the search shows every preference whose name or group matches, from all sections (a section's name shows it whole), and dims the sections with none. Every change applies at once and is stored; the window reopens on the section last shown.
- **Interface:** Display (Tooltip delay), Window (natively, the desktop's title bar in place of Pixelago's own), Templates (show them for a new workflow), Runs (change seeds before each run; tell me when a run ends in the background), Panels (Panel widths: Reset, with the widths now).
- **Appearance:** Theme (three picture cards, each the theme's canvas, a panel and a node, the chosen one ringed in the accent: Grey, the default, the neutral greys this document gives; Dark, the same roles nearer black (canvas #0a0a0b, panel #111113, raised #19191c, field #070708, hairlines #212124 and #2e2e33); Light (canvas #ebebee, panel #f7f7f8, raised #ffffff, field #f0f0f3, hairlines #dadadf and #c2c2c9, text #18181b, body #36363c, muted #55555e, faint #696972, error text #c0302b, lighter shadows, notes in pale tints, the selection's other wires dimmed to 50% rather than 30%); node headers, wires and the accent are the same in all three; `theme::THEMES`, switched at once), Accent (four swatches: blue, the default, violet, teal and orange, `theme::ACCENTS`; the chosen one ringed in Text): Run, selection, focus and progress follow it. Size (UI scale, 75 to 200 %, applied when its slider is let go).
- **Canvas:** On the canvas (Stats box, Monitor bar, Minimap), Navigation (Zoom sensitivity; keep the workflow still when the left sidebar opens or closes), Selection (the toolbar above it), Grid (Show the grid; Grid style; Grid size; Major lines; Grid strength; Snap to the grid while moving; Snap to the grid while resizing), Wires: the style (Curved; Straight, a line between short sideways stubs; Right angles, out to the right, across at the middle, in from the left, a wire going back running between the rows; Rounded, right angles with 10 px arcs at the corners; Cable, hanging like an audio cable, a parabola sagging below the line between its ends by a quarter of the span, at most 160 canvas units, that swings when a node moves (its middle lags the move, then a damped spring brings it back, settling in about a second; panning and zooming do not swing it); Hidden, only the sockets, the wire being dragged still drawn), Thickness (0.5 to 2.5×), Highlight the selection's wires (with nodes selected, the other wires at 30%), Flow along the wires into a running node (white dashes at 67% moving toward it). Fullscreen (Fullscreen shows: Canvas only, the default; Canvas and sidebar rails; Whole app).
- **Keymap:** every command a key runs (`keys::DEFS`), by group (File, Edit, Run, View), each a row: its name (¹ for the keys a browser keeps), its key on a 150 × 24 px button in the 11.5 px mono ("None" when it has none), then ghost buttons Clear (no key) and, when changed, Reset (back to its default). Clicking the key button waits for a new key ("Press a key…" in the accent text, an accent border; Esc cancels; a modifier on its own is not taken); while waiting no key runs a command. A key used by two commands outlines both buttons in error red with "also <command>" beside them. Zoom in, Zoom out and Zoom to 100% have no key until given one. Then "Mouse and clipboard", fixed: copy, cut and paste (the system's clipboard keys) and the canvas's double-clicks and drags; and "Fields", fixed too: the keys and drags of number fields, drop-downs and text boxes. The keys chosen are kept in the settings (`keys`, by command, only those changed); the menus, the selection toolbar's tooltips and Help's table show the keys in use. Restore defaults puts every key back.
- **A dropped connection:** tried again by itself after 1, 2, 4, 8, then every 15 s, until it is back, the person disconnects or stops it, or the address changes. The status line says so once in Problem Text, then "Reconnected." An engine too old to use, or the app's own engine having stopped (which has its Restart Engine button), is not tried again.
- **Engine:** Connection (Address with Connect; Status with its light and what the engine reports; Access token, a hidden field with an eye that shows it, kept for the engine's address in the settings (`tokens`), sent with Enter or Use token, and a note on what the engine said: on its own machine none is needed, accepted, or read only; and where an engine keeps its token; New access token, where the engine lets this app replace it), natively Starting (Command; start it when none answers at the address; Start, Stop and Restart engine) and, for the engine Pixelago carries, Folders (Models folder and Output folder, each with Choose…, used when the engine starts), Memory (Unload models when idle; Release text encoders after encoding).
- **Files:** Deleting (When deleting: Move to the trash, the default, or Delete at once, asking each time; Empty the trash after: Never, 7, 30 or 90 days; the engine keeps both, for every app that uses it, and they are disabled on a connection that may not change files), Downloads (Downloads folder: where saved images and downloaded files go, natively with Choose…; empty is the person's own Downloads folder).
- **About:** Version, Updates (natively: the daily check, Check now, going back to the version before), Graphics (Renderer), This app's files (natively the preferences, open workflows and engine log files, each with Open folder; in the browser, its local storage).

## Do's and Don'ts

### Do:
- **Do** take every colour from `src/theme.rs`; add a token there before using a new value.
- **Do** keep chrome greys untinted (The Neutral Ground Rule) and the accent to selection, focus, progress and Run (The One Blue Rule).
- **Do** colour a new carrier in `carrier_color` and a new node kind in `kind_color` at OKLCH lightness 0.44, chroma 0.10.
- **Do** set every measured figure in the monospace, right-aligned in columns.
- **Do** keep every control 26 px tall with 5 px corners, and gather actions into the menus rather than adding buttons to the top bar.
- **Do** head a group of rows with `theme::section` (10.5 px SemiBold, uppercase, Faint).
- **Do** draw a node's state on the node: header right for the state, a red border and the reason under it for a problem.
- **Do** scale anything drawn on the canvas with zoom and respect the 35 / 45 / 60 % detail thresholds.
- **Do** draw icons with the painter, as `theme::magnifier` does.

### Don't:
- **Don't** tint the panels or canvas, or add gradients, glows or coloured shadows.
- **Don't** use Signal Blue for a node header, a carrier, or decoration.
- **Don't** give a node kind a brighter or more saturated header than the Jewel set.
- **Don't** put a shadow on a panel, button, field or tab; separate them by tone and hairline.
- **Don't** write a problem only in the status bar or a log; it lands on the node and input it names.
- **Don't** use type larger than 15 px or smaller than 10.5 px in the interface.
- **Don't** draw corners, hairlines or socket rings below 35 % zoom, or text below 45 %.
