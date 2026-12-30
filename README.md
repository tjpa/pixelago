# Pixelago

Pixelago generates images, video and text locally on your own computer using a node-based interface. Choose a workflow,
type a prompt, press Run and see the result on the canvas. A fast desktop app for Linux and Windows with its own engine,
written in Rust and CUDA.

![A text-to-image workflow in Pixelago, with the finished image of a bakery beside it](docs/images/pixelago.png)

This repository is the app. The program that runs the models is
[pixelago-engine](https://github.com/tjpa/pixelago-engine). The downloads below include it, so you only need that
repository to run just a server or build your own client.

Pixelago is new and still changing. Expect rough edges and please
[report the ones you find](https://github.com/tjpa/pixelago/issues).

## Why use it

- **Mistakes show before you run.** A missing wire or a value out of range is marked on its node as you edit.
- **Work isn't repeated.** Change one setting and only the nodes it affects run again.
- **Images and videos remember how they were made.** Drop one you saved onto the canvas to get its workflow back.
- **Smaller cards work too.** A model that doesn't fit in GPU memory is streamed through it in pieces. That is slower,
  but it gets there.
- **Stays on your computer.** Models run locally and nothing about your prompts or what you make is sent anywhere.

## What you need

- **An NVIDIA graphics card**: RTX 30 series or newer, with driver 580 or newer.
- **Linux or Windows**: On Linux, glibc 2.39 or newer (Ubuntu 24.04, Debian 13, Fedora 40 or later). On
  Windows, it's been tested on Windows 11.
- **Disk space for models**: from about 10 GB, depending on [the model](#models).

It's tested on an RTX 5090 (32GB VRAM & 128GB RAM) and an RTX 4070 (12GB VRAM & 16GB RAM).
It hasn't been tested on an RTX 30 series card however it should be compatible.

## Install

Download the latest version from the [releases page](https://github.com/tjpa/pixelago/releases/latest).

**Linux, AppImage:** make it executable, then open it.

```sh
chmod +x pixelago-*-linux-x86_64.AppImage
./pixelago-*-linux-x86_64.AppImage
```

**Linux, tar.gz:** unpack it and run `./install.sh`, which adds Pixelago to your applications menu. It installs into
your home folder and doesn't need `sudo`.

**Windows:** unpack the zip and open `pixelago.exe`. [Pixelago on Windows](WINDOWS.md) has more.

The first time it starts, Pixelago:

1. Asks where to keep its models. It suggests a new folder, or a ComfyUI models folder if it finds one you already have.
2. Offers to download NVIDIA's CUDA 13 libraries (about 460 MB) if you don't have them. They go in Pixelago's own
   folder and your driver isn't touched.

## Building it yourself

You need Rust 1.95 or newer (rustup fetches the right version by itself), and both repositories side by side. On Linux
you also need ALSA's development files (`libasound2-dev` on Debian and Ubuntu).

```sh
git clone https://github.com/tjpa/pixelago-engine
git clone https://github.com/tjpa/pixelago
cd pixelago
cargo run --release
```

This builds the app only. [Building Pixelago](docs/building.md) explains how to build the engine, the browser version
and the packages.

## Make your first image

1. On first run the Templates window will open. After that, press **T** or **Templates**
   beside the workflow tabs.
2. Open the first one, **Z-Image · Text to image**. Pixelago can download this model for you.
3. Pixelago lists the model files you're missing. Press **Download** and wait for them to finish. You
   only need to do this once.
4. Type a prompt in the **Encode text** node, then press **Run**, or Ctrl+Enter.

The very first run also prepares the engine for your graphics card, which can take a few minutes. Later runs skip
that. Finished images go to the specified outputs folder (for Windows, `Pixelago` in your Pictures folder).

[Using Pixelago](docs/using-pixelago.md) covers the canvas, the Assistant, memory settings and more.

## Models

Pixelago comes with 32 templates for these models. The size is for the smallest template's files together.

| Model | Templates | Size | Files | Licence |
| --- | --- | --- | --- | --- |
| MOSS-Image | text to image, edit, guide with colour and depth | 15.4 GB | [downloadable](https://huggingface.co/Comfy-Org/MOSS-Image) | Apache 2.0 |
| MiniMax-H3 | text to image at 2048 × 2048 | 49.3 GB | [downloadable](https://huggingface.co/Comfy-Org/MiniMax-H3-Image) | MiniMax community licence |
| MiniMax-H3 (video) | text to video, first and last frame to video, reference images to video, all with sound | 51.5 GB | [downloadable](https://huggingface.co/Comfy-Org/MiniMax-H3) | MiniMax community licence |
| LTX-2.5 (video) | text to video, image to video, first and last frame to video, all with sound | 38.7 GB | [sign in first](docs/models.md#ltx-25-video) | LTX-2.x community licence |
| Z-Image Turbo | text to image, hires fix | 14.6 GB | [downloadable](https://huggingface.co/Comfy-Org/Z-Image-Turbo) | Apache 2.0 |
| FLUX.2 Klein 4B | text to image, edit | 12.4 GB | [downloadable](docs/models.md#flux2-klein-4b) | Apache 2.0 |
| FLUX.2 Klein 9B | text to image, edit, image to image, inpaint | 18.3 GB | [downloadable, except one](docs/models.md#flux2-klein-9b) | non-commercial |
| Krea 2 Turbo | text to image, style reference | 22.6 GB | [downloadable](https://huggingface.co/Comfy-Org/Krea-2) | Krea 2 community licence |
| Qwen-Image 2.1 | text to image, edit | 17.3 GB | [downloadable](https://huggingface.co/Comfy-Org/Qwen-Image-2.1) | Qwen research licence |
| Ideogram 4.6 | text to image, edit | 19.6 GB | [downloadable, except magic prompt](docs/models.md#ideogram-46) | non-commercial |
| SeedVR2 | 4× upscale | 8.8 GB | [downloadable](https://huggingface.co/Comfy-Org/SeedVR2) | Apache 2.0 |

The two exceptions need a Hugging Face account and an accepted licence. Pixelago links their pages and you download
those files yourself. [Model files](docs/models.md) lists every file and the folder it goes in.

**The models aren't part of Pixelago and each has its own licence.** Some don't allow commercial use, so read the
licence on the model's page before you use its images commercially.

## Using it from another computer

The engine can run on one computer and the app on another, or in a browser. See
[Running a server](https://github.com/tjpa/pixelago-engine/blob/main/docs/running-a-server.md) in the engine's
documentation.

## Getting help

- **Something failed?** The message on the canvas says which node and why. **Help > Report a problem…** shows you a
  full report and sends it only if you press Send Report. It contains no images or prompts.
- **Found a bug, or have an idea?** [Open an issue](https://github.com/tjpa/pixelago/issues).

## Credits and licence

Pixelago is free software under the [GNU General Public License, version 3 or later](LICENSE). The methods and
projects the engine builds on are credited in its
[CREDITS](https://github.com/tjpa/pixelago-engine/blob/main/CREDITS.md). The interface uses the
[Inter](assets/fonts/Inter-LICENSE.txt) and [Geist](assets/fonts/Geist-OFL.txt) typefaces, both under the SIL Open
Font License.
