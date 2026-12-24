# ENDYMION ENGINEER: overview (version 0.1.0)

A desktop app written in Rust that works on one project folder at a time with a model running on the same computer. No internet is used.

## How it works
1. On opening, it looks for a .gguf model in /data/models and ~/models and starts llama-server on 127.0.0.1:8080.
2. You pick a project and type a request (Ctrl+Enter).
3. The model reads files and answers with "tool calls". ENDYMION carries them out and hands the results back, up to 25 steps per request.
4. The canvas beside the chat refreshes every second and shows the newest text file or PNG.

## Features once the model is copied over
- Chat about the selected project
- List, read and search files; write and edit them (Build mode)
- Replies appear as they are written; Esc stops one, so you can type something else
- Run one program at a time (no shell, so no pipes; 10 minute limit)
- Plan mode looks only. Build mode asks Allow before writing, editing, running or shipping
- Undo for its own file writes and edits, while the app stays open
- One saved conversation per project, plus saved notes (~/.endymion/MEMORY.md, ENDYMION.md in a project) and skills it writes
- Look at PNG pictures (needs the vision file)
- Ship a built program to the home screen with its own tile
- It can only reach files inside the chosen project. A program you allow it to run is not confined that way.

## Tested and not tested
Tested with a stand-in model: writing needs a yes, Plan mode cannot write, undo, staying inside the folder.
Not tested: the real model, llama-server on the Dell, speed (processor only, so expect slow), shipping an app.
Not built: KIZZY CODE, computer use, web page preview, helper agents, code error checking.

## Adding features
The Dell has Rust, Cargo and a C compiler with offline libraries, so projects build there. ENDYMION itself is part of the system, so a change to it is packed on the HP and carried over on an update stick.

| File | What is in it |
|---|---|
| src/agent.rs | Talking to the model, the tools, permissions, undo, saved conversations |
| src/canvas.rs | The live canvas |
| src/main.rs | The window, project list, starting the model |

To add a tool, in src/agent.rs:
1. Describe it in `tools()`: name, what it does, its arguments. Add it inside `if build` if it changes anything.
2. Add a matching arm in `tool()`. Use `inside()` for every path, and call `allow(...)` before changing or running anything.
3. Add a test beside the existing one.

Then on the HP:

    cargo test --offline          (in endymion/)
    cargo build --release --offline
    bash pack.sh                  (in build1/)

and write the stick. Rust libraries come from ../vendor; a new library has to be downloaded there first.
