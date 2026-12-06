# Nexus Mods page kit

Everything to fill in the Nexus Mods upload form for Dead Space 2.
Upload `dist\DS2ModLoader-<version>.zip`, built with `.\scripts\package.ps1`.

## Form fields

| Field | Value |
|---|---|
| Mod name | DS2 Mod Loader - TexMod Replacement |
| Category | Utilities |
| Version | Same as `crates/launcher/tauri.conf.json` (e.g. 1.1.0) |
| Language | English (the app itself has 7 languages) |
| Requirements | None. Windows 10/11 (WebView2 is built in) |
| Images | `docs/screenshot-en.png` as the main image, `docs/screenshot-fr.png` as a second one |
| Source code | https://github.com/MikuArt/ds2-mod-loader (once the repository is public) |

**Brief overview** (Nexus limits it to 350 characters):

> Play Dead Space 2 with your TexMod .tpf texture packs without running TexMod. Add packs once, then
> start the game from Steam, EA or a shortcut: a small d3d9.dll applies them. Profiles, load order,
> one-click disable, automatic game detection, 7 languages.

## Permissions (suggestion)

- Upload to other sites: ask me first. Others can modify and convert: yes, under the MIT license
  (the source is on GitHub). Use in other mods: yes, with credit.
- Donation points: your choice.

## Description (BBCode, paste into the Nexus editor)

```bbcode
[center][size=5][b]DS2 Mod Loader[/b][/size]
[i]A modern TexMod replacement for Dead Space 2[/i][/center]

Add your [b].tpf[/b] texture packs once, then play the way you always do: [b]Steam, EA app or a desktop shortcut[/b]. The mods are applied automatically, TexMod is not needed anymore.

[size=4][b]Features[/b][/size]
[list]
[*][b]No TexMod at runtime[/b]: a small d3d9.dll next to the game swaps textures as they load.
[*][b]Your existing .tpf packs work as is[/b]: no conversion, no repacking.
[*][b]Profiles[/b]: keep several mod lists and switch with one click.
[*][b]Load order[/b]: move packs up or down; the lowest pack wins conflicts.
[*][b]Enable or disable[/b] each pack, or all mods at once, without uninstalling anything.
[*][b]Finds the game by itself[/b]: Steam libraries, EA app / Origin, then a quick drive scan.
[*][b]Drag and drop[/b] .tpf files onto the window.
[*][b]7 languages[/b]: English, French, Spanish, German, Italian, Portuguese, Russian.
[*][b]Works with ReShade[/b]: an existing d3d9.dll (ReShade, ENB...) is kept and loaded after the mods, so you get both.
[/list]

[size=4][b]Installation[/b][/size]
[list=1]
[*]Extract the archive anywhere. There is nothing to install.
[*]Run [b]DS2 Mod Loader.exe[/b]. It finds the game by itself, or lets you pick the folder that contains deadspace2.exe.
[*]Add your .tpf packs with the button or by drag and drop.
[*]Click [b]Launch Dead Space 2[/b], or start the game normally.
[/list]

[size=4][b]Uninstall[/b][/size]
Click [b]Disable mods[/b] in the app, then delete [i]dsmod.json[/i], [i]dsmod.log[/i] and the [i]dsmods[/i] folder from the game folder.

[size=4][b]Compatibility[/b][/size]
[list]
[*]Dead Space 2 PC: Steam, EA app and Origin versions.
[*]Windows 10 and 11.
[*]Works with texture packs made for TexMod (.tpf) and plain .zip packs with a texmod.def.
[*]ReShade: install it as usual (Direct3D 9), then click [b]Enable mods[/b] or [b]Launch[/b] in the app. ReShade is renamed d3d9_chain.dll and runs after the mods. Disabling the mods puts it back.
[/list]

[size=4][b]Troubleshooting[/b][/size]
Open [i]dsmod.log[/i] in the game folder: it lists every pack loaded and how many textures it contains. Please include it when you report a bug.

[size=4][b]Source code[/b][/size]
Open source (MIT), written in Rust: [url=https://github.com/MikuArt/ds2-mod-loader]github.com/MikuArt/ds2-mod-loader[/url]

[size=4][b]Credits[/b][/size]
TexMod by RS and uMod, which defined the .tpf format. Dead Space is a trademark of Electronic Arts; this project is not affiliated with or endorsed by EA.
```

## Changelog

```
1.1.0
- ReShade compatibility: an existing d3d9.dll (ReShade, ENB...) is kept, renamed d3d9_chain.dll and loaded after the mods. Disabling the mods puts it back.
- Works with older ReShade versions (tested with 3.4.1).

1.0.0
First release: .tpf loading through a d3d9.dll proxy, profiles, load order, automatic game detection, 7 languages.
```
