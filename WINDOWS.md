# Pixelago on Windows

Pixelago works the same on Windows as on Linux. This page covers what's particular to Windows. For everything else,
see [Using Pixelago](docs/using-pixelago.md).

## What you need

- **64-bit Windows 11.** Windows 10 should work, but hasn't been tested.
- **An NVIDIA graphics card**, RTX 30 series or newer, with driver 580 or newer. Windows Update may give you an older
  one; the newest is on [NVIDIA's site](https://www.nvidia.com/drivers).

You don't need Python, the CUDA toolkit or administrator rights.

## Install

1. Download the zip from the [releases page](https://github.com/tjpa/pixelago/releases/latest).
2. Unpack it into a folder of your own, such as `Documents`. Avoid `Program Files`: Pixelago can't update itself there.
3. Open `pixelago.exe` in the `Pixelago` folder.

Windows may warn that it doesn't recognise the app, because Pixelago isn't signed with a Windows certificate. If you
downloaded it from the page above, choose **More info**, then **Run anyway**.

## The first start

Pixelago asks where to keep its models. It suggests a new folder, or a ComfyUI models folder if it finds one you already
have.

If you don't have NVIDIA's CUDA 13 libraries, it offers to download them (about 440 MB) into its own folder. The first
run then prepares the engine for your graphics card, which can take a few minutes. Later runs skip that.

## Where things are kept

Paste any of these into File Explorer's address bar:

| What | Where |
| --- | --- |
| Images | `Pixelago` in your Pictures folder |
| Workflows and inputs | `%LOCALAPPDATA%\pixelago` |
| CUDA libraries Pixelago downloaded | `%LOCALAPPDATA%\pixelago\cuda-13` |
| Settings and logs | `%APPDATA%\pixelago` |

If you've moved your Pictures folder, to OneDrive or another drive, Pixelago follows it.

## Updating

Press **Install** when Pixelago shows **Update available**. Windows can't replace a program while it's open, so the
new version takes over when Pixelago closes: choose **Restart now**, or carry on and quit later. The version you had is
kept, and you can go back to it in **Preferences > About**.

## Removing it

Delete the `Pixelago` folder and the `.pixelago-previous` folder beside it, if there is one. To remove your workflows,
settings and the downloaded libraries too, delete `%LOCALAPPDATA%\pixelago` and `%APPDATA%\pixelago`. Pixelago's name
and icon for notifications are in the registry, under `HKEY_CURRENT_USER\Software\Classes\AppUserModelId\Pixelago`.
Your images and model files stay where they are.

## If something goes wrong

- **The engine doesn't start.** Check that your NVIDIA driver is version 580 or newer: run `nvidia-smi` in a terminal,
  and it shows the version at the top. The engine's own messages are in `%APPDATA%\pixelago\engine.log`.
- **Pixelago closes by itself.** The reason is usually in `%APPDATA%\pixelago\crash.log`.
- **A model loads slowly.** Keep model files on an SSD. If the model is bigger than your free memory, it's read from the
  disk as it's needed.

If that doesn't help, choose **Help > Report a problem…**, or
[open an issue](https://github.com/tjpa/pixelago/issues).

## Building it

[Building Pixelago](docs/building.md#the-packages) explains how to build the Windows package.
