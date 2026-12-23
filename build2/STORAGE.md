# Build 2 model storage

`models.tsv` lists every large file, its source and its exact size. Small settings files (config, tokenizer) come along with each model.

## Where things go on the Dell
- `/data/models/core/`: mind, repair, hearing, voice. Needed for her to work.
- `/data/models/kizzy-set/`: one folder per model, for the KIZZY SET rebuild later.
- Models are data only. Nothing in `/data/models` is allowed to run.
- Updates from a new USB keep `/data`.

## Loading order (last step of Build 2)
1. core
2. kizzy-set voices
3. kizzy-set video

The writer Gemma E4B is on both lists and is stored once, in core.

## Rules for every copy
- USB sticks use ext4: FAT32 cannot hold files over 4 GB.
- Check the SHA-256 after download, after writing the USB and after copying to the Dell. Only then mark a model ready.
- `.pt`, `.pth` and `.bin` files can hide code. Convert them to safetensors on the HP, in a sandbox with no network, and ship only the converted files.
- Keep the HP copy until the Dell copy is verified.

## Later, only when the user asks
- KIZZY SET rebuilt in Rust. Until then the kizzy-set models are stored, not usable.
- Own trips: Kandinsky 6 Lite, PersonaPlex, Qwen-Image-2.1-Turbo-Uncensored.
