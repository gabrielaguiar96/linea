# Linea

**Synced lyrics in a floating window, for whatever is playing on your computer.** Spotify, Apple Music, a browser tab: Linea
follows the player you already use. Or pick a song in Linea itself, which plays YouTube Music. macOS, Windows and Linux.

<p align="center">
  <img src="docs/assets/demo.webp" width="760" alt="Linea follows a song line by line while its window goes from one column to two columns, to a bar, and back.">
</p>

You choose the song and how the lyrics show. Linea finds the lyrics and times them.

[**Download**](#download) · [First song](#the-first-song) · [Privacy](#privacy) · [Limits](#limits)

## Three ways to show the lyrics

<table>
  <tr>
    <td align="center" width="30%"><img src="docs/assets/one-column.webp" width="230" alt="One column: the lyrics over the blurred cover, with the player's controls below."></td>
    <td align="center"><img src="docs/assets/two-columns.webp" width="560" alt="Two columns: the clip on the left, the lyrics on the right."></td>
  </tr>
  <tr>
    <td align="center"><b>One column</b></td>
    <td align="center"><b>Two columns</b>, with the cover, or with the clip when Linea plays the song</td>
  </tr>
  <tr>
    <td align="center" colspan="2"><img src="docs/assets/bar.webp" width="480" alt="Bar: the current line and the next one, with the player's controls."><br><b>Bar</b>: this line and the next</td>
  </tr>
</table>

The window stays above the others in all three. Play, pause, skip, or click a line to go to it: Linea tells the player
that is playing.

## What it does

- **Follows any player that your system knows of**, the ones that show up in the media controls of macOS, Windows or Linux.
  There is no account to connect.
- **Plays YouTube Music by itself**, with Home, search and a queue. Signing in is optional; it brings your own shelves and
  playlists.
- **Times the lyrics by the audio.** Lyrics made for another version of the song, or that came with no timing, are matched to
  the recording that plays, on your computer.
- **Writes Japanese, Chinese and Korean in Latin letters** under each line: 今日は雨です *kyou wa ame desu*, 你好世界
  *nǐ hǎo shì jiè*, 사랑 *sarang*.

## Download

From the [latest release](https://github.com/gabrielaguiar96/linea/releases/latest):

| System | File | How |
|---|---|---|
| **macOS** 15 or later, Apple Silicon | `.dmg` | Open it and drag Linea to Applications. |
| **Windows** 10 or 11, x64 | `-setup.exe` | Run it. See below about the warning. |
| **Ubuntu** 24.04 or later, **Debian** 13 or later, and systems made from them, such as Linux Mint 22, x64 | `.deb` | Open a terminal in the folder it was downloaded to, and type `sudo apt install ./Linea_*_amd64.deb` |
| **Any other Linux** of mid-2024 or later (glibc 2.39), such as Fedora, Arch or openSUSE, x64 | `.AppImage` | There is nothing to install: in the file's properties, allow it to run as a program, and open it. In a terminal: `chmod +x Linea_*.AppImage`, and run it. |

- **On Linux, take the `.deb` if your system is in its row**, and the AppImage if not. The `.deb` is six times smaller, since it
  uses what your system already has; the AppImage brings with it all that it needs to play, so that it runs on any other.
- **Windows may show "Windows protected your PC".** SmartScreen says that of new programs with no Windows code-signing
  certificate, and Linea has none. Press "More info", then "Run anyway".
- Windows asks for the administrator only when the machine lacks Microsoft's Visual C++ runtime, which the audio sync needs.
  The "N" editions also need Microsoft's Media Feature Pack.
- If the AppImage says it needs FUSE or `fusermount`, install your system's `fuse3`, or run it with `APPIMAGE_EXTRACT_AND_RUN=1`.

**Updates.** Linea looks for a new version on GitHub, downloads it, and installs it when you quit; "Restart now", in the tray,
does it at once. On Windows and Linux that button is on Linea's Home too, since there a version does not go in as you turn the
computer off: it waits for the next time. Installed from the `.deb`, or in a folder you cannot write to, it only tells you
there is one. "Check for updates automatically", in the tray, turns it off.

**With no tray**, as on GNOME without the AppIndicator extension, closing the window quits Linea, and what the tray would have
is in the "…" menu of Linea's Home.

## Uninstall

**First, sign out:** if you signed in to YouTube Music, open Linea's Home and choose "Disconnect from YouTube Music" in the
menu at the top right. That takes the session off your computer. Then quit Linea and remove it:

| System | Remove the app | Then delete what it leaves |
|---|---|---|
| **macOS** | Drag Linea from Applications to the Trash. | In the Finder, Go > Go to Folder: `~/Library/Caches/app.linea.Linea`, `~/Library/Application Support/app.linea.Linea`, `~/Library/WebKit/app.linea.desktop`, `~/Library/Caches/app.linea.desktop`. In `~/Library/HTTPStorages`, delete what begins with `app.linea.desktop` |
| **Windows** | Settings > Apps > Linea > Uninstall. Tick "Delete the application data", and there is nothing else to do. | If you did not tick it, paste each in the Explorer's address bar: `%LOCALAPPDATA%\linea`, `%APPDATA%\linea` and `%LOCALAPPDATA%\app.linea.desktop` |
| **Linux**, `.deb` | `sudo apt remove linea` | `~/.cache/linea`, `~/.config/linea` and `~/.local/share/app.linea.desktop` |
| **Linux**, `.AppImage` | Delete the file. | The same three |

- The first folder of each has the speech model, about 500 MB, with the lyrics, the covers and the error log.
- The second has your settings and your queue.
- The ones named `app.linea.desktop` have what YouTube Music's and Google's pages keep, your session among it. Some may not be
  there.

The browser's extension, if you have it, goes in the browser's own list of extensions.

## The first song

Play something. The lyrics show as soon as they are found. The first song that Linea times by the audio also downloads the
speech model, about 500 MB, once. The lyrics stay on screen meanwhile, with the timing they came with.

## Privacy

Linea has no telemetry, no analytics and no server of its own. It does not use the microphone or record your computer's sound.

**On your computer:** the speech recognition, the timing and the pronunciation under the lyrics. Lyrics, covers and the
words heard in each song are kept in a local cache, and so are your queue, Home's last shelves and, if you sign in, YouTube
Music's session. The audio downloaded to time a song is deleted once it is decoded. A short log of errors, half a megabyte at most, stays on your
computer too, and is sent nowhere: it has no song, lyrics, account, web address or name of yours. "Open the error log folder",
in the tray, shows it.

**Over the network:**

| What for | Who is asked | With what |
|---|---|---|
| Lyrics | [LRCLIB](https://lrclib.net), NetEase Cloud Music; YouTube Music when the song is a YouTube video they do not have | The title and artist, the length, or the video's id |
| Covers | Apple's iTunes Search; YouTube's pictures for what comes from there | The title and artist |
| The audio that times the lyrics | YouTube: Linea searches it for the same recording and downloads it, or the captions written for it, with [yt-dlp](https://github.com/yt-dlp/yt-dlp). For a song Linea itself plays, the audio may come from its own YouTube Music page | The title and artist, or the video's id |
| Home, search and playing | YouTube Music: its search, and its own page, opened inside Linea; Home is also what opens when nothing is playing | What you search for and do there. Google's terms and privacy policy apply |
| The speech model and the programs that use it | Hugging Face and GitHub, once; yt-dlp also updates itself | Nothing about you or your music |
| New versions of Linea | GitHub, 30 seconds after it opens and every 6 hours | Nothing about you or your music |

You sign in to YouTube Music on Google's own page: Linea never sees your password. Signing out deletes from your computer what
Google's and YouTube's sites left in Linea.

## Limits

- **Lyrics come in any language; timing them by the audio works in 14:** Arabic, Chinese, Dutch, English, French, German,
  Greek, Italian, Japanese, Korean, Polish, Portuguese, Spanish and Vietnamese. In other languages the lyrics keep the timing
  they came with, if any.
- **Tracks over 20 minutes** are not timed by the audio either.
- The same recording has to be on YouTube, and YouTube has to let it be downloaded. When it does not, the lyrics also keep the
  timing they came with, or show with none.
- Some songs have no lyrics in any of the sources. Linea never makes them up from the audio.
- On Linux with Wayland, Linea's window runs under XWayland, where your desktop has it. Whether it stays above the others is up
  to your desktop: COSMIC lets no window of XWayland do so. At a scale that is not whole, such as 150%, Linea is drawn smaller
  than the other windows.
- There is no version for Intel Macs, or for Windows and Linux on ARM.

## Development

`AGENTS.md` has the layout and how to test. What Linea is built with, and under which licenses, is in
[`THIRD_PARTY.md`](THIRD_PARTY.md).

## Credits

The pictures here show ["Gravity"](https://www.joshwoodward.com/song/Gravity), from *Dirty Wings*, by Josh Woodward: words and
cover under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), the cover cropped and resized. In the two columns the
cover stands in for the clip.

Linea is not affiliated with, endorsed by or sponsored by YouTube, Google, Spotify, Apple or any other service named here.
YouTube and YouTube Music are trademarks of Google LLC; the other names are trademarks of their owners.

License: [MIT](LICENSE).
