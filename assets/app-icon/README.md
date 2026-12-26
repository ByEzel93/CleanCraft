# CleanCraft app icon

**Creature:** an engraved raccoon, the animal that washes its food and goes through the bins. A close head-and-shoulders portrait from the front, the body running off the edges.

## Palette

Exactly three colours, as in the other Crafting Apps:

| Colour | Hex | Used for |
|---|---|---|
| Ink | `#0b0b0c` | line work and dark fur |
| Paper | `#efe9dc` | light fur |
| CleanCraft violet (app colour) | `#b92bd6` | the flat field |

## Geometry

A rounded square tile, corner radius 112 on a 512 grid (224 at 1024), no border.

## Provenance

The lines follow the fur in the photo [Raton laveur zoo la garenne](https://commons.wikimedia.org/wiki/File:Raton_laveur_zoo_la_garenne.jpg) by Raoul Feignoux, who released it into the public domain. A small program of ours found the way of each hair and turned light and shade into lines of ink and paper; the outline and the open eyes are our own drawing. The paths were then drawn and exported in VectorCraft.

## Files

- `source/cleancraft.vectorcraft`: the drawing, in layers. Open it with VectorCraft to change it, then export `cleancraft.svg`.
- `cleancraft.svg`: vector master.
- `make-icon.sh`: makes the files below from the master.
- `cleancraft-1024.png`: the tile.
- `macos/cleancraft-mac-1024.png`, `macos/cleancraft-mac-512.png`: the tile on Apple's icon grid (824 of 1024, centred), so the Dock shows it as large as other apps.
- `../../crates/ui-egui/assets/icon.png`: the tile in the About window.
- `cleancraft.icns`: the macOS icon (16 to 1024), from the picture on Apple's grid.
