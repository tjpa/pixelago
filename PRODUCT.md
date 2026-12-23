# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

One Rust codebase on egui and wgpu, built natively (for Linux and Windows) and for the browser (WebAssembly, served by the engine). The design language is the app's own, the same in both builds; it does not adopt a per-OS look.

## Users

People who already build node graphs for image models in other tools and want a faster, safer and more reliable tool for the same work. They know samplers, schedulers, CFG, LoRAs, VAEs and control models by name, and expect to wire graphs themselves.

## Product Purpose

Pixelago is a node-based image generation tool. A graph of model nodes (load, encode, sample, decode, save) runs on a native engine (Rust and CUDA kernels) whose graph core is Rust, its rules held by law tests. Success: the user builds, runs and iterates on graphs for long sessions, with every run's state, preview and problem visible where it happens.

## Positioning

- The graph is checked before it runs: problems land on the node and input they name; finished work is reused exactly.
- No Python plugins: extensions, when they come, will be sandboxed WebAssembly.
- One app natively and in the browser, against an engine on the same computer or another.
- Graph files, clipboard and saved images share one documented format (graph format version 1); an image reopens the graph that made it.

## Operating Context

- Long sessions at a desktop monitor, often in a dim room; the graph and its images side by side.
- Runs take seconds to tens of seconds; the live preview and progress are watched while they run.
- Models: MOSS-Image (with edit and colour/depth control LoRAs), MiniMax-H3, FLUX.2 Klein (9B and 4B), Krea 2, Qwen-Image 2.1 (with editing and LoRAs), Z-Image, Ideogram 4.6 and SeedVR2 (upscaling) today, and Qwen3.5-family language models as prompt expanders and for the Assistant; more families later.
- The engine keeps models, inputs, outputs and graph files in its folders; the frontend lists them.

## Capabilities and Constraints

- Node canvas: palette by category, search, wires coloured by port type with wrong connections refused, widgets from the catalog's hints, per-node status, live sampler preview, problems on nodes, Properties panel, Outputs panel, image viewer, graph files, undo/redo, copy/paste.
- Built with egui (immediate mode): the design must be expressible as egui styles and painter shapes; custom fonts can be embedded.
- Performance: a 200-node graph pans at 60 frames a second natively and in the browser; the design must keep it.
- Terminology: node, input, output, wire, port (a wire's type), graph, run/job, preview, catalog.

## Brand Commitments

- The name is Pixelago; no logo, colour or typeface is fixed beyond what the design system records.
- Standing preference (chosen 2026-11-15 over three distinctive directions): the category standard, a familiar dark node editor executed at full craft, no thematic world. Peers that set the craft bar: Blender's node editor, Linear and Figma (panel, spacing and type polish), Nuke and Houdini (dense, utilitarian graph tools for long sessions).

## Evidence on Hand

Real outputs from the engine in the output folder, and each built-in template's picture; saved graphs "moss t2i", "lighthouse v1", "edit gate", "control gate". No users, testimonials or benchmarks beyond the engine's own timings.

## Product Principles

- The graph is the work: the canvas gets the space; panels serve it.
- Show state where it happens: running, cached, failed and previews live on the node.
- Dense and calm over flashy: long sessions, many nodes, nothing that tires the eye.
- Expert vocabulary, no hand-holding, but no hidden state.
- Native and browser are one product.
