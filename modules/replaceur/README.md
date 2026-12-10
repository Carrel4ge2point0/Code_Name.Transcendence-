# AC Animations — Replacer

Re-encodes edited animations and puts them in the game. **The game must be closed.**
Games: Mirage 1.1.1 (default), Origins, Valhalla, Unity, AC III Remastered, Revelations, Brotherhood, AC1. The game is read from the work folder.

An animation must first have been **extracted** (Extractor or Blender add-on): its original is used as the mould (same tracks, same duration).

## What it writes

| Game | Output |
|---|---|
| Mirage | One extra file, `DataPC_extra_patch_02.forge`, next to the game's files. No original file is changed. |
| Origins, Valhalla, AC III, Revelations, Brotherhood, AC1 | The game file holding the animation is rewritten (new data appended at the end). |
| Unity | `DataPC_patch_01.forge` is rewritten (experimental). |

Every file it replaces is first backed up, dated, in `WORK_FOLDER\sauvegardes`. **Restore** puts everything back as it was before your first send.
Keep your own backup anyway. If anything goes wrong, *Verify files* in Ubisoft Connect also restores the originals.

## Without the command line (Mirage)

- **Replacer.bat**: drop one or more edited JSON files on it. Each send adds to the previous ones.
- **Vider.bat**: removes all your animations from the game.
- **Retablir.bat**: restores the game exactly as before your first send (including another mod's `patch_02`).

## Command line

```
acanim-replacer replacer GAME_FOLDER WORK_FOLDER NAME|FILE.json...
acanim-replacer vider    GAME_FOLDER WORK_FOLDER     remove your animations
acanim-replacer retablir GAME_FOLDER WORK_FOLDER     restore the game
```

Option `--jeu mirage|origins|valhalla|unity|ac3|revelations|brotherhood|ac1` if the work folder does not name the game yet.

## Limits

- Duration and track order stay those of the original. Some tracks only accept keys on even frames; the error message names the track.
- Mirage: same file name as Puppet Native's `patch_02`, so the two cannot be used together.

## License and credits

MIT. Developed with Claude Code (Anthropic).
