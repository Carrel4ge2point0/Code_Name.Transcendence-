# Plugging in another game

AC Animations is a three-part pipeline. Only the two ends depend on the game:

```text
  INPUT (game-specific)             MIDDLE (shared)                          OUTPUT (game-specific)
  game files  ──►  pivot JSON  ──►  Blender (add-on)  ──►  pivot JSON  ──►  game files
  moteur/src/jeux/<game>/           docs/FORMAT.md, addon/                   moteur/src/jeux/<game>/
```

The pivot format is described in [FORMAT.md](FORMAT.md). The whole middle (index, work folder, manifest,
backups, verified copies, Blender add-on, `.bat` launchers) only knows that format.

## Three ways to plug in

1. **Blender only** (simplest, no Rust). Write a converter from your files to the pivot JSON (and back).
   The add-on opens and rewrites them without knowing anything about the game. A `.psa` (Unreal) → JSON converter is an example.
2. **A full game in the engine**: a `moteur/src/jeux/<game>/` module implementing the `Jeu` trait (below).
   You then get indexing, extraction, measuring, replacement and the Blender buttons.
3. **Replace a single end**: keep a game's input and write another output (or the reverse).
   An output only needs `Animation::encoder` (pivot JSON to the game's format) and `Jeu::fabriquer_patch` (the file placed in the game).

## The `Jeu` trait (`moteur/src/jeux/mod.rs`)

| Method | Part | Role |
|---|---|---|
| `nom`, `processus` | — | name for `--jeu`; the game's process (writing is refused while it runs) |
| `archives`, `priorite` | input | files to read; which one wins when a resource is duplicated (patches) |
| `ouvrir` → `Archive` | input | list of entries (identifiers) and reading a resource |
| `animation` | input | is this resource an animation, and its name |
| `decoder` → `Animation` | input | a decoded animation: `document()` gives the pivot JSON |
| `squelette`, `variantes_squelette` | input | the character skeleton as pivot JSON (and variants, e.g. Origins female) |
| `Animation::encoder` | output | pivot JSON (edited) → game bytes, starting from the original |
| `fichier_patch`, `fabriquer_patch` | output | the file placed in the game, and how to build it (empty name: no patch file) |
| `annexes`, `fabriquer_annexe` (optional) | output | game files to modify when the game reads some animations elsewhere (Valhalla vault packs, Origins animation pack in `DataPC.forge`); backed up on first replace, rebuilt from that backup, restored by `vider` and `retablir` |

Mirage (`jeux/mirage/`) is the complete example. Origins and Valhalla reuse its decoder with variants.
Unity (`jeux/unity/`) shows a partly supported game: every missing part returns a clear error instead of crashing.

## Step by step

1. Copy `moteur/src/jeux/unity/mod.rs` to `moteur/src/jeux/<game>/mod.rs` and change `nom`, `processus`.
2. In `moteur/src/jeux/mod.rs`: `pub mod <game>;`, add the name to `JEUX` and a line to `choisir`.
3. Write the input, in order: `archives` + `ouvrir` → `animation` (try `acanim-extraire --jeu <game> indexer`)
   → `decoder` (try `extraire` then `mesurer`: the round trip must be identical) → `squelette`.
4. Write the output: `encoder` then `fabriquer_patch` (try `acanim-replacer --jeu <game> replacer`, game closed).
5. On the Blender side: copy `addon/ac_animations/jeux/unity.py` to `<game>.py` (armature name, reading of tracks
   kept as hex) and add it to `PROFILS` in `jeux/__init__.py`.

The game is chosen with `--jeu NAME`; it is then recorded in the work folder (`manifeste.json`, `squelette.json`),
so later commands and the add-on find it on their own. One work folder = one game.

Rule for every game: game files are only modified with the game closed, after a dated backup, and checked afterwards.

## Finding where the game reads an animation

An animation's name does not tell whether the game plays it, nor where it reads it from. Two tools, before any change:

1. **The player tracer** (Cheat Engine, read only): a hardware breakpoint where an animation player starts records the
   id of each animation played. Mirage `ACMirage+274BA9B` and Valhalla `ACValhalla+56F1AB` (player in `r14`, id through
   `[player+38]` → slot → entry `+10`); Origins `ACOrigins+6F626A` (player in `rsi`, id directly at `[player+58]`, VEH
   debugger required). The spot can be found in another game by its shape: `movzx eax,[player+…] ; lea rbx,[rax+rax*2] ;
   shl rbx,4 ; add rbx,rdx ; mov rdx,rdi ; call`.
2. **`acanim-extraire paquets GAME_DIR 0xID…`**: lists the animation packs (indexed entries) that contain these ids.
   If the game ignores an animation's own entry, it reads it from a pack.
