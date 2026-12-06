# AC Animations — Blender add-on

Open Assassin's Creed animations in Blender (4.2 or later), on the game's own skeleton, edit them, and send them back to the game.
The interface is available in English, French, Chinese and Russian (it follows Blender's language).

Supported games (PC):

| Game | Status |
|---|---|
| Assassin's Creed Mirage 1.1.1 | Main target, tested the most |
| Assassin's Creed Origins | Reading and output work; output tested in game on one animation |
| Assassin's Creed Valhalla | Works for vaults; some animation packs are not handled yet |
| Assassin's Creed Unity | Reading works; output is experimental |

The add-on needs the two command-line programs shipped alongside it: **Extractor** (`acanim-extraire.exe`) and **Replacer** (`acanim-replacer.exe`).

## Installation

1. Unzip the Extractor and the Replacer **into the same folder** (for example `C:\ACAnimations\modules`).
2. Blender → Edit → Preferences → Add-ons → *Install from Disk…* → `AC-Animations-Addon-Blender.zip`, then enable it.
3. In the add-on preferences:
   - **On this machine** (usual case: Blender, the game and the programs on the same Windows PC):
     - *Modules folder*: the folder holding `acanim-extraire.exe` and `acanim-replacer.exe`;
     - *Game folder*: the game's install folder (the one containing `DataPC.forge`);
     - *Work folder (here)*: where animations are extracted (one work folder per game).
   - **On a PC (SSH)**: Blender on another computer, the game and programs on a Windows PC reachable over SSH (address, user, key, and the work and modules folders on the PC).
4. 3D view → sidebar (N key) → **AC Animations** tab → *Fetch the animation list*.

**Games other than Mirage:** create the work folder once from the command line, with the game named. The add-on then reads the game from that folder:

```
acanim-extraire --jeu origins indexer "C:\...\Assassin's Creed Origins" "C:\ACAnimations\work-origins"
acanim-extraire --jeu origins squelette "C:\...\Assassin's Creed Origins" "C:\ACAnimations\work-origins"
```

Use `origins`, `valhalla` or `unity` as needed, then set *Work folder* and *Game folder* to match.

## Use

- **Click a name** in the list: the animation is extracted if needed and opens on the character. Filters: search, personal list, category, entity.
- **Character movement (root motion)** is carried by the armature object itself. To change the path, select the armature object (not a bone), move or rotate it and key it. The curves are in the "Racine" group.
- **Send to game** re-encodes the open animation and puts it in the game. **Close the game first.** A package icon in the list marks replaced animations.
- **Replace another…** puts the open animation in place of another animation of the game.
- **Empty patch_02** removes your animations. **Restore game** puts the game back as it was before your first send.
- **Save JSON…** saves the edited animation wherever you want.
- **Personal lists**: create, rename, delete, add the open animation, and **Import JSON…** (AC-Animations or Puppet Native format, e.g. animations converted from other games).

## Limits

- Duration and track order stay those of the original animation. Some tracks only accept keys on even frames; the error message names the track.
- Some tracks are kept read-only (shown, but written back unchanged).
- Mirage: the output file has the same name as Puppet Native's `DataPC_extra_patch_02.forge`, so the two cannot be used together.

## Safety

- Nothing from the game is included. Everyone extracts from their own copy.
- The Replacer **does modify game files** (Mirage: adds one file; Origins, Valhalla, Unity: rewrites a game file). It always keeps a dated backup in the work folder, and *Restore game* puts it back. Keep your own backup anyway, and verify game files in Ubisoft Connect if anything goes wrong.
- The work folder holds originals extracted from the game (`moules\`): do not publish it.

## License and credits

MIT. Replacement method first proven in the Puppet Killer mod. JSON import compatible with Puppet Native by venvyl (MIT). Developed with Claude Code (Anthropic).
