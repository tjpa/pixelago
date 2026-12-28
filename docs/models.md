# Model files

Pixelago reads models from one folder, which you choose the first time it starts (later: **Preferences > Engine >
Models folder**). It has a folder for each kind of file, and Pixelago makes the ones that are missing:

```
models/
├── diffusion_models/
├── latent_upscale_models/
├── loras/
├── text_encoders/
└── vae/
```

You rarely need to do this by hand. Open a template, and Pixelago lists the files you're missing and offers to download
them. Each Hugging Face page has the model's licence; read it before you download.

Some files need a Hugging Face account, because their makers ask you to accept a licence first: all of LTX-2.5's,
FLUX.2 Klein 9B's diffusion model, Ideogram's own int8 model, and Ideogram's magic prompt LoRA. Pixelago never asks for
your Hugging Face sign-in. It links the page instead:

1. Open the page, sign in and accept the licence.
2. Download the file in your browser.
3. Put it in the folder shown.

You can also add any file yourself. Put it in the folder shown below, and Pixelago notices it. Or copy a file's address
on Hugging Face, and paste it into **Fetch a model from an address** in the **Models** tab. That doesn't work for files
you must sign in for.

If a model comes in a format your card handles better, you can use that instead: pick it in the loader node.
Pixelago reads bf16, fp8, int8 (convrot) and NVFP4 files for most models. If it can't run a file, it says why before
the run starts.

## MOSS-Image

From [Comfy-Org/MOSS-Image](https://huggingface.co/Comfy-Org/MOSS-Image/tree/main):

| File | Folder | Size |
| --- | --- | --- |
| `moss_image_base_int8_convrot.safetensors` (text to image, colour and depth) | `diffusion_models` | 5.4 GB |
| `moss_image_sft_int8_convrot.safetensors` (editing) | `diffusion_models` | 5.4 GB |
| `qwen3.5_9b_int8_convrot.safetensors` | `text_encoders` | 9.7 GB |
| `flux2-vae_small.safetensors` | `vae` | 0.2 GB |
| `moss_image_edit_lora_rank_64_bf16.safetensors` (editing) | `loras` | 0.3 GB |
| `moss_image_color_depth_control.safetensors` (colour and depth) | `loras` | 0.3 GB |

## MiniMax-H3

From [Comfy-Org/MiniMax-H3-Image](https://huggingface.co/Comfy-Org/MiniMax-H3-Image/tree/main):

| File | Folder | Size |
| --- | --- | --- |
| `minimax_h3_image_pruned_int8_convrot.safetensors` | `diffusion_models` | 21.0 GB |
| `qwen3vl_32b_minimax_h3_int8_convrot.safetensors` | `text_encoders` | 27.1 GB |
| `minimax_h3_image_vae_fp16.safetensors` | `vae` | 1.2 GB |

## MiniMax-H3 (video)

From [Comfy-Org/MiniMax-H3](https://huggingface.co/Comfy-Org/MiniMax-H3/tree/main). The text encoder is the image
model's file.

| File | Folder | Size |
| --- | --- | --- |
| `minimax_h3_fl2va_pruned_int8_convrot.safetensors` | `diffusion_models` | 21.0 GB |
| `qwen3vl_32b_minimax_h3_int8_convrot.safetensors` | `text_encoders` | 27.1 GB |
| `minimax_h3_video_vae_int8_convrot.safetensors` | `vae` | 2.8 GB |
| `minimax_h3_audio_vae_fp32.safetensors` | `vae` | 0.6 GB |

"First and last frame to video" also needs the turbo LoRA, which makes a video in 4 to 8 steps instead of 20:

| File | Folder | Size |
| --- | --- | --- |
| `minimax_h3_fl2v_turbo_8step_v1.0_comfyui_bf16.safetensors` | `loras` | 2.0 GB |

`minimax_h3_video_vae_fp16.safetensors` (5.2 GB) works in place of the int8 video VAE.

## LTX-2.5 (video)

From [Lightricks/LTX-2.5](https://huggingface.co/Lightricks/LTX-2.5/tree/main). You have to sign in to Hugging Face and
accept the licence to download these files.

| File | Folder | Size |
| --- | --- | --- |
| `ltx-2.5-22b-distilled-transformer-comfy-int8-convrot.safetensors` | `diffusion_models` | 21.5 GB |
| `gemma4-12b-with-proj-ltx-2.5-comfy-int8-convrot.safetensors` | `text_encoders` | 15.4 GB |
| `ltx-2.5-video-vae-bf16.safetensors` | `vae` | 1.5 GB |
| `ltx-2.5-audio-vae-bf16.safetensors` | `vae` | 0.4 GB |
| `ltx-2.5-latent-spatial-upscaler-x2-bf16-1.0.safetensors` (text to video, image to video) | `latent_upscale_models` | 1.0 GB |

## Z-Image Turbo

From [Comfy-Org/Z-Image-Turbo](https://huggingface.co/Comfy-Org/Z-Image-Turbo/tree/main/split_files):

| File | Folder | Size |
| --- | --- | --- |
| `z_image_turbo_int8_convrot.safetensors` | `diffusion_models` | 6.2 GB |
| `qwen_3_4b.safetensors` | `text_encoders` | 8.0 GB |
| `ae.safetensors` | `vae` | 0.3 GB |

## FLUX.2 Klein 4B

Runs slower on an RTX 30 series card, which can't multiply fp8 directly. No RTX 30 card has been tested.

| File | Folder | Size | From |
| --- | --- | --- | --- |
| `flux-2-klein-4b-fp8.safetensors` | `diffusion_models` | 4.1 GB | [black-forest-labs/FLUX.2-klein-4b-fp8](https://huggingface.co/black-forest-labs/FLUX.2-klein-4b-fp8) |
| `qwen_3_4b.safetensors` | `text_encoders` | 8.0 GB | [Comfy-Org/Flux-2-Klein-4B](https://huggingface.co/Comfy-Org/Flux-2-Klein-4B/tree/main/split_files) |
| `flux2-vae_small.safetensors` | `vae` | 0.2 GB | [Comfy-Org/MOSS-Image](https://huggingface.co/Comfy-Org/MOSS-Image/tree/main/vae) |

## FLUX.2 Klein 9B

Runs slower on an RTX 30 series card, which can't multiply fp8 directly. No RTX 30 card has been tested.

You have to sign in to Hugging Face and accept the licence to download the diffusion model.
Pixelago downloads the other two files.

| File | Folder | Size | From |
| --- | --- | --- | --- |
| `flux-2-klein-9b-fp8.safetensors` | `diffusion_models` | 9.4 GB | [black-forest-labs/FLUX.2-klein-9b-fp8](https://huggingface.co/black-forest-labs/FLUX.2-klein-9b-fp8) |
| `qwen_3_8b_fp8mixed.safetensors` | `text_encoders` | 8.7 GB | [Comfy-Org/Flux-2-Klein-9B](https://huggingface.co/Comfy-Org/Flux-2-Klein-9B/tree/main/split_files) |
| `flux2-vae_small.safetensors` | `vae` | 0.2 GB | [Comfy-Org/MOSS-Image](https://huggingface.co/Comfy-Org/MOSS-Image/tree/main/vae) |

## Krea 2 Turbo

From [Comfy-Org/Krea-2](https://huggingface.co/Comfy-Org/Krea-2/tree/main):

| File | Folder | Size |
| --- | --- | --- |
| `krea2_turbo_int8_convrot.safetensors` | `diffusion_models` | 13.5 GB |
| `qwen3vl_4b_bf16.safetensors` | `text_encoders` | 8.9 GB |
| `qwen_image_vae.safetensors` | `vae` | 0.3 GB |
| `krea2_style_reference.safetensors` (Style reference only) | `loras` | 0.5 GB |

## Qwen-Image 2.1

From [Comfy-Org/Qwen-Image-2.1](https://huggingface.co/Comfy-Org/Qwen-Image-2.1/tree/main):

| File | Folder | Size |
| --- | --- | --- |
| `qwen_image_2.1_turbo_int8_convrot.safetensors` (the Turbo templates) | `diffusion_models` | 7.3 GB |
| `qwen_image_2.1_int8_convrot.safetensors` (the full model) | `diffusion_models` | 7.3 GB |
| `qwen3vl_8b_int8_convrot.safetensors` | `text_encoders` | 9.4 GB |
| `qwen_image_2.1_vae_bf16.safetensors` | `vae` | 0.7 GB |
| `qwen3.5_9b_qwen_image_2.1_pe_t2i.int8_convrot.safetensors` (prompt expanded) | `text_encoders` | 9.5 GB |
| `qwen3.5_9b_qwen_image_2.1_pe_i2i.int8_convrot.safetensors` (instruction expanded) | `text_encoders` | 9.5 GB |

## Ideogram 4.6

| File | Folder | Size | From |
| --- | --- | --- | --- |
| `ideogram_4.6_int8_convrot_gptq.safetensors` | `diffusion_models` | 9.9 GB | [tjpa/Ideogram-4.6-dev-int8-GPTQ](https://huggingface.co/tjpa/Ideogram-4.6-dev-int8-GPTQ) |
| `qwen3vl_8b_int8_convrot.safetensors` | `text_encoders` | 9.4 GB | [Comfy-Org/Qwen-Image-2.1](https://huggingface.co/Comfy-Org/Qwen-Image-2.1/tree/main/text_encoders) |
| `flux2-vae.safetensors` | `vae` | 0.3 GB | [Comfy-Org/MOSS-Image](https://huggingface.co/Comfy-Org/MOSS-Image/tree/main/vae) |
| `qwen3vl_8b_ideogram_4.6_magic_prompt_lora_bf16.safetensors` (magic prompt only) | `loras` | 0.8 GB | [ideogram-ai/Ideogram-4.6-dev-Comfy](https://huggingface.co/ideogram-ai/Ideogram-4.6-dev-Comfy) (sign in first) |

Ideogram's own int8 model, `ideogram_4.6_int8_convrot.safetensors` (9.6 GB), works too. It's on the same page as the
magic prompt LoRA, so you have to sign in for it. Its images drift a little further from the full model's.

## SeedVR2

From [Comfy-Org/SeedVR2](https://huggingface.co/Comfy-Org/SeedVR2/tree/main):

| File | Folder | Size |
| --- | --- | --- |
| `seedvr2_7b_int8_convrot.safetensors` | `diffusion_models` | 8.3 GB |
| `seedvr2_ema_vae_fp16.safetensors` | `vae` | 0.5 GB |

## MiniMax-H3 with a prompt expander

The two "prompt expanded" templates each need one more file than MiniMax-H3 itself:

| File | Folder | Size | From |
| --- | --- | --- | --- |
| `qwen3.5_9b_w4a8_gptq.safetensors` (smaller GPUs) | `text_encoders` | 7.3 GB | [Comfy-Org/Qwen3.5](https://huggingface.co/Comfy-Org/Qwen3.5/tree/main/text_encoders) |
| `qwen3.8_27b_minimax_h3_image_pe_w4a8_gptq.safetensors` | `text_encoders` | 17.3 GB | [Comfy-Org/MiniMax-H3-Image](https://huggingface.co/Comfy-Org/MiniMax-H3-Image/tree/main/text_encoders) |

## The Assistant

The [Assistant](using-pixelago.md#the-assistant) needs a Qwen3.5-family language model. A good one to start with, from
[Comfy-Org/Qwen3.5](https://huggingface.co/Comfy-Org/Qwen3.5/tree/main/text_encoders):

| File | Folder | Size |
| --- | --- | --- |
| `qwen3.5_9b_w4a8_gptq.safetensors` | `text_encoders` | 7.3 GB |

MOSS-Image's own text encoder is a similar model, but the Assistant doesn't use it.
