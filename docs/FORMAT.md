# AC Animations pivot format

Everything shared (work folder, Blender add-on, Replacer) only knows these two JSON formats.
A supported game can produce them from its files (input) and, for animations, rebuild its files from them (output).

Coordinate system: the game's own (for Mirage: Z up, meters). Quaternions are written `[x, y, z, w]`.
Time: `Frame` in file units, 60 per second (`Duration` in seconds).

## Animation: `AC-Animations/1`

```json
{
  "Format": "AC-Animations/1",
  "Name": "ACE_Nav_Sprint_SlideOver_Fd200cm_Up200cm_LeftForward",
  "Duration": 2.0,
  "Tracks": [
    { "TrackIndex": 0, "TrackID": "0", "codec": 27,
      "Keyframes": [ { "Frame": 0, "LocalPosition": [0.0, 0.0, 0.0] } ] },
    { "TrackIndex": 1, "TrackID": "2793604151", "codec": 18,
      "Keyframes": [ { "Frame": 0, "LocalRotation": [0.0, 0.0, 0.0, 1.0] } ] },
    { "TrackIndex": 2, "TrackID": "1166357370", "codec": 21, "PreserveHex": "15000000…" }
  ]
}
```

- `TrackID`: bone identifier (the skeleton's `Id`), as text. Track `"0"` carries the character's movement (root motion);
  in Blender it is carried by the armature object.
- A track has either `Keyframes` (editable) or `PreserveHex` (format not decoded yet, copied back unchanged on output).
- `LocalPosition` / `LocalRotation`: bone pose in its parent's space (not an offset from the rest pose).
- `codec`: the track's internal format in the game; only that game's output uses it.

Output always starts from the original animation (the "mould", kept by the Extractor): an unmodified JSON
must give back exactly the original, and this is checked on every extraction.

## Skeleton: `AC-Animations-squelette/1`

```json
{
  "Format": "AC-Animations-squelette/1",
  "Jeu": "mirage",
  "Nom": "CHR_BaseSkeleton_Human_FULL",
  "Os": [
    { "Id": "0", "Nom": "Reference", "Parent": null,
      "LocalPosition": [0, 0, 0], "LocalRotation": [0, 0, 0, 1] }
  ]
}
```

(`Jeu` = game, `Nom` = name, `Os` = bones.)

- `Parent`: index of the parent bone in `Os` (or `null`). A parent always comes before its children.
- `LocalPosition` / `LocalRotation`: rest pose in the parent's space.
- `Jeu`: written by the Extractor; the Blender add-on uses it to pick its profile (`addon/ac_animations/jeux/`).
