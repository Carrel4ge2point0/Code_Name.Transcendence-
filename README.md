# AC Animations

Extract, edit in Blender, and put back into the game the animations of **Assassin's Creed** games on PC.
MIT license.

| Game | Status |
|---|---|
| Assassin's Creed Mirage 1.1.1 | Main target, tested the most |
| Assassin's Creed Origins | Reading and output work; output tested in game |
| Assassin's Creed Valhalla | Works for vaults; some animation packs are not handled yet |
| Assassin's Creed Unity | Reading works; output is experimental |
| Assassin's Creed III Remastered | Reading and output work; output tested in game (vault ejections) |
| Assassin's Creed Revelations | Reading and output work; output tested in game |
| Assassin's Creed Brotherhood | Reading and output work; output tested in game (also with an animation taken from Unity) |
| Assassin's Creed (AC1) | Reading and output work; output tested in game (vault ejections). Not in the Blender add-on yet: use the Extractor and Replacer |

Three independent parts, usable without any AI tool:

| Part | Role | Folder |
|---|---|---|
| **Extractor** (`acanim-extraire`) | reads the game, writes animations as JSON | `modules/extracteur` |
| **Blender add-on** | opens, edits and sends animations back from Blender | `addon` |
| **Replacer** (`acanim-replacer`) | re-encodes the JSON and puts it in the game, with backup and restore | `modules/replaceur` |

**Easiest way:** download `AC-Animations.zip` from the **Releases** page, unzip it, double-click `AC Animations.exe`.
The launcher finds your games and Blender (4.2 or later, not included), installs the add-on and opens Blender.
An animation can be put back in the same game or in another one (for example a Unity animation in Brotherhood).

The three parts are also released as separate archives, each with its own README.

The Extractor and the Replacer work on their own (double-click or command line); the add-on calls them.
The shared Rust code is in `moteur/`: `cargo build --release` builds both programs and the launcher (`ac-animations`, Windows only, uses WebView2).

**Nothing from the game is in this repository or in the archives.** Everyone extracts from their own copy.
The Replacer modifies game files (always with a dated backup and a restore command): close the game first and keep your own backup.

## Documentation

- [docs/FORMAT.md](docs/FORMAT.md): the JSON formats (animation and skeleton).
- [docs/ADDING-A-GAME.md](docs/ADDING-A-GAME.md): how to plug in another game.

Some command names and messages are in French: `extraire` = extract, `chercher` = search, `squelette` = skeleton,
`mesurer` = measure, `replacer` = replace, `vider` = empty, `retablir` = restore, `travail` = work folder,
`moules` = original animations, `sauvegardes` = backups.

## Credits

JSON import compatible with Puppet Native by venvyl (MIT).
Developed with Claude Code (Anthropic).
