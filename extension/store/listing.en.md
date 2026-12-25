# Store texts (English)

For the Chrome Web Store's dashboard and Edge Add-ons'. The package is the `linea-extension` artifact of the `extension` workflow, on `main`. The project's owner is who submits it.

## Listing

- **Name** and **summary:** they come from the package (`_locales/en/messages.json`): "Linea: lyrics on YouTube" and "Tells the Linea app which video is playing and where it is, so that its synced lyrics follow it exactly."
- **Category:** Entertainment.
- **Languages:** English and Portuguese (Brazil).
- **Homepage and support:** https://github.com/gabrielaguiar96/linea and https://github.com/gabrielaguiar96/linea/issues.
- **Images:** a 128 × 128 icon (`extension/icons/icon-128.png`) and one to five 1280 × 800 screenshots.

**Description:**

> Linea shows the synced lyrics of whatever is playing on your computer. With this extension, it follows YouTube and YouTube Music exactly.
>
> What changes:
>
> • The lyrics show on the video itself, at its lower corner, while the browser's window is in front. They follow the window, leave during ads and in full screen, and go back to where they were when you change tabs.
> • Linea knows exactly which video plays and where it is, even when you skip forward or back.
> • YouTube's captions can give way to the lyrics while they are on the video. You choose.
>
> You need the Linea app open, on macOS, Windows or Linux (on Linux with Wayland, the lyrics stay in the app's window). On its own, the extension shows no lyrics.
>
> Your privacy: the extension works only on YouTube and YouTube Music, and talks only to the app, on your own computer. It does not read your account, your password or your history, and it does not touch ads.
>
> Linea is free and open source. It is not affiliated with YouTube or Google.

## Privacy practices

- **Single purpose:** to tell the Linea app, on the same computer, which YouTube video is playing, at what point, and where it is on the screen, so that the synced lyrics follow it.
- **Privacy policy:** https://github.com/gabrielaguiar96/linea/blob/main/extension/PRIVACY.md
- **Remote code:** no. All the code is in the package.

**Justification of each permission:**

| Permission | Justification |
| --- | --- |
| `storage` | Keeps one choice of the person's: whether to hide YouTube's captions while the lyrics are on the video. |
| `scripting` | When the extension is installed or updated, it puts its scripts in the YouTube tabs that were already open, so that nobody has to reload them. It only runs files of its own package. |
| `https://www.youtube.com/*` | To read, on the video's page, which video it is, its title and position, whether it is an ad, and where it is in the window. |
| `https://music.youtube.com/*` | The same, on YouTube Music. |
| `http://127.0.0.1:17931/*` | The Linea app, on this same computer: the only place the extension sends anything to. |

**Data handled.** The Chrome Web Store asks for what is handled only on the person's computer to be declared too. Check:

- **Website content:** the video's code, title, artist and position.
- **User activity:** the mouse's last move over the page, used only to work out where the page starts in the window. The mouse's place never leaves the browser.
- **Web history** (recommended; check the definition the dashboard shows): the extension does not read the browser's history, but each video's code and title say which YouTube page is open, and the store's policy counts that as browsing activity.

Leave the others unchecked: the extension handles no identification, health, financial, authentication, message or location data.

**Certify** the three statements, which are true: the data is not sold or transferred, not used for anything outside the single purpose, and not used to determine creditworthiness.

**To decide before submitting.** The store's policy also asks that the person be told of the data handled, and agree, inside the product itself; the store's description and the privacy policy do not count for that. The extension has no such screen yet ([Disclosure Requirements](https://developer.chrome.com/docs/webstore/program-policies/disclosure-requirements), [User Data FAQ, 10](https://developer.chrome.com/docs/webstore/program-policies/user-data-faq)).

## Note to the reviewer

> Without the app open, the extension says "Linea is not open" on its page and does nothing else. To test it: 1) install Linea from https://github.com/gabrielaguiar96/linea/releases and open it; 2) open a music video on www.youtube.com; 3) within a few seconds the lyrics show at the video's lower corner. The request to http://127.0.0.1:17931 goes to the app, on the same computer.
