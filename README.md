# Linea

Synced lyrics floating over whatever is playing: any player, any language, on macOS, Windows and Linux.

It follows the player you already use, or plays by itself: YouTube Music, with its own Home, search and queue. Signing in
to YouTube Music is optional; it brings your library's shelves and playlists.

## Install

From the [latest release](https://github.com/gabrielaguiar96/linea/releases/latest):

- **macOS 15 or later, Apple Silicon:** open the `.dmg` and drag Linea to Applications. The release is not notarized by
  Apple yet, so the first time macOS refuses it: open System Settings, Privacy & Security, and press "Open Anyway". Or,
  in the Terminal, `xattr -d -r com.apple.quarantine /Applications/Linea.app`.
- **Windows 10 or 11, 64-bit:** run the `-setup.exe`. If "Windows protected your PC" shows, press "More info", then "Run
  anyway". It asks for the administrator only when the machine lacks Microsoft's Visual C++ runtime, which the audio
  sync needs. The "N" editions of Windows also need Microsoft's Media Feature Pack.
- **Ubuntu 24.04 or later, Debian 13 or later:** `sudo apt install ./Linea_*_amd64.deb`.
- **Any other Linux with glibc 2.39 or later:** the AppImage: `chmod +x Linea_*.AppImage`, and run it. If it asks for FUSE,
  install your system's `libfuse2`, or run it with `APPIMAGE_EXTRACT_AND_RUN=1`.

**Updates.** Linea asks GitHub for the last version 30 seconds after it opens and every 6 hours, downloads a new one by itself,
and puts it in place when you quit; "Restart now", in the tray, does it at once. Nothing interrupts what is playing.
On Linux and Windows only the tray's "Quit Linea" installs it, never the end of the session. Installed from the `.deb`,
or in a folder you cannot write to, it only says that there is a new version. On a Linux desktop with no tray, Linea's Home
has the "Restart now". "Check for updates automatically", in the
tray, turns all of it off.

## Development

Work in progress. See `AGENTS.md` for the layout and how to test.

Linea is not affiliated with, endorsed by or sponsored by YouTube or Google. YouTube and YouTube Music are trademarks of
Google LLC.

License: MIT.
