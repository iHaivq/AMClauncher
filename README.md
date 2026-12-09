<div align="center">

<img src=".github/media/RepoBanner.png" alt="AMC Launcher Banner" />

# AMC Launcher (`1.0 patch 2`)

**AMC Launcher** by **AMC Studio** — an Obsidian & Gold performance-focused Minecraft launcher, forked from [**OneClient / OneLauncher**](https://github.com/Polyfrost/OneLauncher) (GPL-3.0-only).

[![Discord Support](https://img.shields.io/badge/Discord-Support-5865F2?logo=discord&logoColor=white)](https://discord.gg/xBegeUGEx2)

</div>

## Highlights

- **Obsidian & Gold UI** with matching Light, Dark, and System presets alongside Minecraft pixel themes.
- **Optimization Mods & Clean Profiles** built on the OneLauncher / OneClient Rust core (`oneclient_core`).
- **Microsoft & Offline Accounts**, including standalone offline play with zero forced Microsoft sign-in.
- **Skins, Capes & Outfits Studio** supporting Mojang account updates, saved multi-outfit presets, and free client-side official and custom HD/classic skins & capes via CustomSkinLoader.

## Support

Need help or want to report a bug? Join our Discord support server: **https://discord.gg/xBegeUGEx2**

## Running & Building (Windows)

### Quick Launch
Download **`AMC-Launcher-1.0.2-windows-x86_64.zip`** from Releases, extract, and run **`AMC Launcher.exe`**.

From the source workspace, run [`run-amc-launcher.bat`](./run-amc-launcher.bat) to start the release build (`dist\AMC Launcher.exe` or `target\release\oneclient_app.exe`).

### Build From Source
```powershell
# Run workspace test suite
powershell -NoProfile -ExecutionPolicy Bypass -File .\build-amc-launcher.ps1 -Test

# Build final optimized release executable
powershell -NoProfile -ExecutionPolicy Bypass -File .\build-amc-launcher.ps1 -Release
```

Optional build-time environment overrides:
- `AMC_MICROSOFT_CLIENT_ID` / `AMC_CURSEFORGE_API_KEY` / `AMC_DISCORD_CLIENT_ID` (defaults match upstream OneLauncher)
- `AMC_SENTRY_DSN` (disabled by default)
- `AMC_UPDATER_ENDPOINT` / `AMC_UPDATER_PUBKEY` (optional self-updater endpoints)

## Running & Building (Linux)

### Quick Launch
Download one of the Linux `1.0 patch 2` (`1.0.2`) packages from Releases:
- **AppImage**: `chmod +x AMC-Launcher-1.0.2-linux-x86_64.AppImage && ./AMC-Launcher-1.0.2-linux-x86_64.AppImage`
- **Debian / Ubuntu (`.deb`)**: `sudo apt install ./AMC-Launcher-1.0.2-linux-x86_64.deb`
- **Portable Tarball (`.tar.gz`)**: extract `AMC-Launcher-1.0.2-linux-x86_64.tar.gz` and run `./amc-launcher` (or `./install.sh` to install desktop entry, icons, and `oneclient://` handler into `~/.local`)

### Build From Source
```bash
chmod +x ./build-amc-launcher-linux.sh
./build-amc-launcher-linux.sh --test --release --package
```

## Attribution & License

AMC Launcher is maintained by **AMC Studio** as a fork of **OneClient / OneLauncher** by **Polyfrost and Contributors**.
Licensed under **GPL-3.0-only** — see [`LICENSE`](./LICENSE) and [`ATTRIBUTION.md`](./ATTRIBUTION.md).
