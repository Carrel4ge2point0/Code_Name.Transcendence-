# AC Animations

Extract, edit in Blender, and put back into the game the animations of **Assassin's Creed** games on PC.
MIT license.

| Game | Status |
|---|---|
| Assassin's Creed Mirage 1.1.1 | Main target, tested the most |
| Assassin's Creed Origins | Reading and output work; output tested in game on one animation |
| Assassin's Creed Valhalla | Works for vaults; some animation packs are not handled yet |
| Assassin's Creed Unity | Reading works; output is experimental |

Three independent parts, usable without any AI tool:

| Part | Role | Folder |
|---|---|---|
| **Extractor** (`acanim-extraire`) | reads the game, writes animations as JSON | `modules/extracteur` |
| **Blender add-on** | opens, edits and sends animations back from Blender | `addon` |
| **Replacer** (`acanim-replacer`) | re-encodes the JSON and puts it in the game, with backup and restore | `modules/replaceur` |

Ready-to-use archives are in the **Releases** page. Each archive has its own README.

The Extractor and the Replacer work on their own (double-click or command line); the add-on calls them.
The shared Rust code is in `moteur/`: `cargo build --release` builds both programs.

**Nothing from the game is in this repository or in the archives.** Everyone extracts from their own copy.
The Replacer modifies game files (always with a dated backup and a restore command): close the game first and keep your own backup.

## Documentation

- [docs/FORMAT.md](docs/FORMAT.md): the JSON formats (animation and skeleton).
- [docs/ADDING-A-GAME.md](docs/ADDING-A-GAME.md): how to plug in another game.

Some command names and messages are in French: `extraire` = extract, `chercher` = search, `squelette` = skeleton,
`mesurer` = measure, `replacer` = replace, `vider` = empty, `retablir` = restore, `travail` = work folder,
`moules` = original animations, `sauvegardes` = backups.

## Credits

Replacement method first proven in the Puppet Killer mod. JSON import compatible with Puppet Native by venvyl (MIT).
Developed with Claude Code (Anthropic).
