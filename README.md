# DS2 Mod Loader

**A modern TexMod replacement for Dead Space 2.** Load your `.tpf` texture packs once, then play
the game the way you always do (Steam, EA app, desktop shortcut): the mods are applied automatically.

*[Version française](README.fr.md)*

![DS2 Mod Loader](docs/screenshot-en.png)

## Why

TexMod works, but it has to wrap the game every single time you play, it does not run well on
modern Windows, and it has no way to keep several mod setups. DS2 Mod Loader does the same job
from inside the game itself:

- **No TexMod at runtime.** A small `d3d9.dll` placed next to the game swaps textures as they load.
  Start the game from anywhere and the mods are there.
- **Your existing `.tpf` packs work as is.** No conversion, no repacking.
- **Profiles.** Keep separate mod lists ("Default", "Hardcore HD", "Vanilla+"…) and switch with one click.
- **Load order.** Move packs up or down; when two packs replace the same texture, the lowest one wins.
- **Turn mods off without uninstalling anything.** Per pack, or all at once.
- **Finds the game by itself.** Steam libraries, EA app / Origin, then a quick scan of your drives.
- **7 languages.** English, French, Spanish, German, Italian, Portuguese, Russian; follows your
  Windows language by default.
- **Works with ReShade.** If another `d3d9.dll` is already there (ReShade, ENB…), it is kept and loaded
  after the mods, so you get both. Disabling the mods puts it back exactly as it was.

## Requirements

- Dead Space 2 for PC (Steam, EA app or Origin version).
- Windows 10 or 11. The app uses Microsoft Edge WebView2, which is already installed on both.

## Install and use

1. Download `DS2ModLoader-x.y.z.zip` from the [Releases](../../releases) page (or from Nexus Mods)
   and extract it anywhere. There is nothing to install: it is a single `.exe`.
2. Run **`DS2 Mod Loader.exe`**. It looks for Dead Space 2 on its own. If it does not find it,
   click **Choose the game folder** and pick the folder that contains `deadspace2.exe`.
3. Click **+ Add .tpf files**, or drag and drop your packs onto the window.
4. Click **Launch Dead Space 2**, or simply start the game the usual way.

Packs added from outside the game folder are copied into `Dead Space 2\dsmods\`, so you can delete
your downloads. Removing a pack from every profile deletes that copy.

### Profiles

Use **+ New** for an empty list, **Duplicate** to start from the current one, **Rename** and
**Delete** as you would expect. The selected profile is the one the game loads.

### Disable or uninstall

- **Disable mods** removes the mods' `d3d9.dll` from the game folder (and puts ReShade back in its
  place if you use it): the game starts without mods. **Enable mods** or **Launch** puts it back.
- To uninstall completely: click **Disable mods**, then delete `dsmod.json`, `dsmod.log` and the
  `dsmods` folder from the game folder, and delete the app.

## Troubleshooting

| Problem | What to do |
|---|---|
| "Another d3d9.dll detected" | Another tool (ReShade, ENB…) uses `d3d9.dll`. Click **Enable mods** or **Launch**: it is renamed `d3d9_chain.dll` and loaded after the mods. |
| ReShade was updated and the mods stopped working | The ReShade installer replaced `d3d9.dll`. Click **Enable mods** again: the new ReShade is chained and the old one is kept as `d3d9_chain.dll.bak`. |
| A texture is not replaced | Open `dsmod.log` in the game folder: it lists every pack loaded and how many textures it contains. Packs made for another game or another version will not match. |
| "DLL update available" | The app contains a newer `d3d9.dll`. Click **Launch** or **Enable mods** to install it. |
| A pack shows "Unreadable" | The file is damaged or is not a TexMod pack. Hover the label for details. |

## How it works

TexMod identifies each texture by a CRC32 of its pixels. DS2 Mod Loader does the same thing in a
`d3d9.dll` proxy:

1. The game loads `d3d9.dll` from its own folder. The proxy loads the next one in the chain and
   forwards everything to it: `d3d9_chain.dll` if present (ReShade, ENB… renamed by the app), otherwise
   the real one from Windows.
2. When the game creates its Direct3D device, the proxy hooks `SetTexture`.
3. The first time a texture is used, its top mip level is hashed exactly like TexMod does. If an
   enabled pack has a replacement for that hash, the replacement is created with D3DX and used instead.
4. The list of packs comes from `dsmod.json`, which the app writes next to the game.

A `.tpf` file is a password-protected ZIP archive whose bytes are XOR-obfuscated. It contains `.dds`
files and a `texmod.def` index mapping texture hashes to files. Plain `.zip` packs with the same
layout are accepted too.

## Build from source

You need [Rust](https://rustup.rs) (MSVC toolchain) on Windows. The game is 32-bit, so the DLL must be
built for `i686`; the launcher embeds it, so build the DLL first.

```powershell
rustup target add i686-pc-windows-msvc
cargo build --release -p d3d9-proxy --target i686-pc-windows-msvc
cargo build --release -p dsmod-launcher
cargo test
```

The app is `target\release\dsmod-launcher.exe`. To build the release zip:

```powershell
.\scripts\package.ps1
```

| Folder | Content |
|---|---|
| `crates/dsmod-core` | `.tpf` reader and `dsmod.json` format, shared by the DLL and the app |
| `crates/d3d9-proxy` | The `d3d9.dll` loaded by the game |
| `crates/launcher` | The [Tauri](https://tauri.app) app; its interface is plain HTML/CSS/JS in `ui/` |

### Manual setup (without the app)

Copy `d3d9.dll` next to `deadspace2.exe` and create `dsmod.json` in the same folder:

```json
{
  "mods": [
    { "path": "dsmods/textures_hd.tpf", "enabled": true }
  ]
}
```

Paths are absolute or relative to the game folder; the last pack in the list wins conflicts.

### Adding a language

Copy the `en` block in [`crates/launcher/ui/i18n.js`](crates/launcher/ui/i18n.js), translate it, and add
the language code to `LANGUAGES`. Translation fixes are welcome.

## Credits

- **TexMod** by RS, and **uMod**, which defined the `.tpf` format that the community's packs use.
- Dead Space is a trademark of Electronic Arts. This project is not affiliated with or endorsed by EA.

## License

[MIT](LICENSE)
