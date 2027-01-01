# Using Pixelago

New here? Start with [your first image](../README.md#make-your-first-image), then come back for the details.

## The window

- **The canvas**, in the middle, holds your workflow.
- **The left panel** has tabs for Nodes, Models, Inputs, Workflows, Variables and the Assistant.
- **The right panel** shows the selected node's properties, the latest image, the queue, your outputs, and the
  workflow as JSON.
  Both panels start closed: click an icon at either edge to open one, and again to close it.
- **The bar at the bottom** shows progress and how many problems the workflow has. Click the problems to go to each
  one. **Console** shows the engine's messages; drag over them to select a part, then right-click to copy it.
- **The button at the top right** shows whether the engine is connected. If the connection drops, Pixelago reconnects
  by itself; click the button to connect at once or to stop trying. If the engine goes quiet, the button says
  **Engine not responding…** and Pixelago reconnects after about 30 seconds.

## Working on the canvas

| To | Do this |
| --- | --- |
| Zoom | Turn the wheel, or pinch |
| Move the view | Drag with the right or middle button, or hold Space and drag |
| See the whole workflow | F |
| Add a node | Double-click empty space and search, or click one in the Nodes tab |
| Connect two nodes | Drag from an output to an input of the same colour |
| Add a node already connected | Drag a wire onto empty space, then choose a node that fits |
| Disconnect | Drag the wire out of its input |
| Move all wires of an output to another | Hold Shift and drag from the output |
| Select several | Drag a box around them (Shift adds to the selection) |
| Rename a node | Double-click its header |
| Resize a node | Drag any corner; double-click the corner to undo it |
| Bend a wire | Double-click it to add a dot, then drag the dot |

Useful keys (change them in **Preferences > Keymap**):

| Key | Action |
| --- | --- |
| Ctrl+Enter | Run |
| T | Templates |
| Ctrl+Z, Ctrl+Shift+Z | Undo, redo |
| Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+D | Copy, cut, paste, duplicate |
| Ctrl+F | Find a node |
| Ctrl+G | Group the selection |
| Ctrl+B | Bypass: the workflow runs as if the node weren't there |
| Ctrl+M | Mute: the node, and what depends on it, doesn't run |
| Alt+C | Collapse |

**Help > Keyboard shortcuts** has the full list.

## Running

**Run** sends the workflow to the engine. The number beside it sets how many runs to queue. The menu on the button
has two more modes: **Repeat** runs back to back until you stop it, and **Live** runs after each edit.

To get a different image each time, set the seed to change after each run.

- Problems are marked on their nodes in red, with the reason, while you edit.
- Nodes marked **cached** won't run again, because nothing they depend on has changed.
- The **Queue** tab shows what's waiting. You can reorder or cancel runs there. Below it is a history of past runs,
  and you can open the workflow of any of them.
- **Pause** in the Queue tab lets the running job finish and starts no other, such as when you want the graphics card for
  a game. **Engine > Free memory** then gives the card its memory back. **Resume**, there or beside **Run**, goes on.
- Runs that were waiting when Pixelago closed are still there the next time, paused until you press **Resume**. The
  one that was running starts again from its beginning.

Images, video, sound and text can all be saved: **Save image**, **Save video**, **Save audio** and **Save text** write to
the outputs folder, listed in the **Outputs** panel. Images and sound are always saved without loss of quality, so you can use
them as inputs again.

To extend an image, open the template *Edit an image*, put a **Pad image** between **Load image** and the nodes it
goes to, and ask for the grey areas to be filled, saying what belongs there. **Crop image** takes a part of an image.

## Images and workflows

- **See an image at full size:** double-click it on its node, or point at it and press the arrows icon. Scroll to zoom,
  drag to move, and press **Esc** to close. The left and right arrow keys go through your recent images.
- **Play a video:** double-click it on its **Save video** node or in **Outputs**, or click it in **Queue**. It plays
  in Pixelago, over and over; **Space** stops and starts it. To use your own video player, choose it in **Preferences >
  Interface > Videos**. In the app for your computer, a video that isn't H.264 always opens there.
- **See an image's size:** it is under the image on **Load image**, **Save image** and **Compare images**.
- **Compare two images:** add a **Compare images** node, wire an image to each input and run. Move the pointer over the
  result to slide between them, or double-click it to compare them at full size. It saves nothing.
- **Save an image:** point at it on its node and press the download icon. It goes to your Downloads folder, unless you
  choose another in Preferences.
- **Get a workflow back from an image or a video:** drop it on the canvas, or press **Open its workflow** in the Image
  tab for an image. This works for what Pixelago saved.
- **Use an image as input:** drop it on a **Load image** node, press **Choose Image…** on an empty one, or press
  **Use as input** in the Image tab.
- **Start from a template:** press **T** or **Templates** beside the workflow tabs. **Create**, **Edit** and **Upscale**
  narrow them down, and each card says how much there is to download.
- **Make your own templates:** **File > Save as template…** keeps a workflow to start from again.

Where things are kept:

| | Linux | Windows |
| --- | --- | --- |
| Images | `~/Pictures/Pixelago` | `Pictures\Pixelago` |
| Workflows and inputs | `~/.local/share/pixelago` | `%LOCALAPPDATA%\pixelago` |
| Settings | `~/.config/pixelago` | `%APPDATA%\pixelago` |

## The Assistant

Ask the Assistant for what you want in your own words, and it builds, changes and runs the workflow for you. It runs
on your computer like everything else, and needs [a language model](models.md#the-assistant).

It asks before it removes nodes, and **Undo** takes back anything it did.

## If memory is tight

Pixelago adjusts to your card by itself. To leave more room for other programs:

- **Engine > Free memory** unloads the models now. The next run loads them again.
- **Preferences > Engine > Unload models when idle** does the same after a while without a run.
- **Preferences > Engine > Release text encoders after encoding** uses less memory during a run. A new prompt then
  takes longer, because the text encoder has to be loaded again.

## Updates

Pixelago checks for a new version once a day and shows **Update available** in the bottom bar. It checks each
download's signature before installing it. You can go back to the previous version in **Preferences > About**.

## Reporting a problem

**Help > Report a problem…** opens a report for you to read first. It has your versions, graphics card and memory, the
kinds of node in the workflow, and the end of the engine's log. It leaves out images and prompts, and hides your
home folder and model file names. Nothing is sent until you press **Send Report**.
