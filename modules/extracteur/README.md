# AC Animations — Extractor

Reads the `.forge` files of Assassin's Creed games (PC) **without ever modifying them** and writes animations as `AC-Animations/1` JSON into a work folder.
Games: Mirage 1.1.1 (default), Origins, Valhalla, Unity, AC III Remastered, Revelations, Brotherhood, AC1.

## Without the command line (Mirage)

1. Double-click `Extraire.bat`.
2. On first run it looks for Mirage in the Ubisoft Connect folder (or asks where it is) and builds the animation list (1–2 minutes).
3. Type a word (`Vault`, `Climb`…), then the exact name of an animation from the list. Its JSON lands in `Documents\ACAnimations\travail\animations`.

The game and work folders are remembered in `reglages.txt`, shared with the Replacer if both are in the same folder.

## Command line

```
acanim-extraire indexer   GAME_FOLDER WORK_FOLDER          animation list (index.tsv)
acanim-extraire chercher  WORK_FOLDER WORD                 search the list
acanim-extraire extraire  GAME_FOLDER WORK_FOLDER NAME|0xID...
acanim-extraire squelette GAME_FOLDER WORK_FOLDER [VARIANT] character skeleton (squelette.json, for Blender)
acanim-extraire mesurer   GAME_FOLDER WORK_FOLDER          how many animations decode (mesure.tsv)
```

(`chercher` = search, `extraire` = extract, `squelette` = skeleton, `mesurer` = measure.)

Option `--jeu mirage|origins|valhalla|unity|ac3|revelations|brotherhood|ac1` picks the game on first use. The game is then remembered in the work folder, so use **one work folder per game**.
Origins also has a female skeleton: `squelette … femme`.

The work folder also holds `moules\NAME.bin`, the original of each extracted animation, which the Replacer needs. It is game data: do not publish it.

## License and credits

MIT. Developed with Claude Code (Anthropic). JSON format compatible with Puppet Native by venvyl (MIT).
