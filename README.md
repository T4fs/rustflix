<div align="center">

<img src="docs/media/logo.png" width="112" alt="Rustflix logo: a white star with a play button in the middle">

# Rustflix

[![MIT License](https://img.shields.io/badge/license-MIT-5a78d1?style=flat-square)](LICENSE) [![Built with Rust](https://img.shields.io/badge/built_with-Rust-5a78d1?style=flat-square&logo=rust)](https://www.rust-lang.org) [![Old and new devices](https://img.shields.io/badge/devices-old_%26_new-5a78d1?style=flat-square)](#-old-and-new-devices) [![GitHub stars](https://img.shields.io/github/stars/T4fs/rustflix?style=flat-square&color=5a78d1)](https://github.com/T4fs/rustflix/stargazers)

### Your own streaming page at home. Even the old tablet gets to play.

_One PC. Every screen in the house._

![The home page of Rustflix: a featured series, Continue Watching and the floating glass bar](docs/media/home.jpg)

Rustflix runs on your PC. Every other device just opens a web page: nothing to install, no account, and no app store that dropped your model years ago.

**[Start it now](#-quick-start)** · **[See what it does](#-what-it-does)** · **[Report a problem](https://github.com/T4fs/rustflix/issues)**

<sub>All films, covers and sources in these pictures are invented.</sub>

</div>

---

<div align="center">

**[Quick Start](#-quick-start) · [What It Does](#-what-it-does) · [First Five Minutes](#-the-first-five-minutes) · [Devices](#-old-and-new-devices) · [Your Videos](#-videos-from-your-pc) · [Sources](#-connect-your-own-sources) · [Under the Hood](#-under-the-hood) · [What's Next](#-whats-next)**

</div>

---

## 🌍 Why This Exists

Old tablets rarely die. They get left behind. The screen is still fine, but apps stop installing and modern pages stop loading.

Rustflix takes the hard work off them. Your PC finds, sorts and converts the videos. The device only has to show a light page and play a format it understands. And because it is just a web page, a brand-new phone or laptop gets the same thing.

> If it has a browser, it deserves a movie night.

---

## 🎬 What It Does

Add folders from your PC, or connect the sources you use yourself. Everything ends up on one page.

<table>
<tr>
<td width="33%" valign="top"><img src="docs/media/player.jpg" alt="The player with subtitles and the list of episodes" width="100%"><br><b>A player that keeps going</b><br><sub>Subtitles, resume where you stopped, and the next episode starts by itself.</sub></td>
<td width="33%" valign="top"><img src="docs/media/seasons.jpg" alt="A row of seasons with servers, playback, audio and subtitles below" width="100%"><br><b>Every season in one row</b><br><sub>Seasons, specials and films of a series side by side. Servers, dub, sub and subtitles sit right below.</sub></td>
<td width="33%" valign="top"><img src="docs/media/glass.jpg" alt="The glass bar bending the covers behind it" width="100%"><br><b>Covers under glass</b><br><sub>The floating bar and buttons bend and tint whatever scrolls behind them.</sub></td>
</tr>
<tr>
<td width="33%" valign="top"><img src="docs/media/connections.jpg" alt="The list of connected sources in the settings" width="100%"><br><b>Your sources, your choice</b><br><sub>Add a website, a playlist, an add-on or an API. Switch each one on or off and test it.</sub></td>
<td width="33%" valign="top"><img src="docs/media/search.jpg" alt="Search results for a series" width="100%"><br><b>One search for everything</b><br><sub>All your sources answer at once, and you can filter the results by source.</sub></td>
<td width="33%" valign="top"><img src="docs/media/tablet.jpg" alt="The TV Shows page at the screen size of an old iPad" width="100%"><br><b>Made for old tablets too</b><br><sub>The same page at the screen size of a 2012 iPad, kept light for 1 GB of memory.</sub></td>
</tr>
</table>

<details>
<summary><b>Everything else it does</b></summary>

- **▶️ Continue Watching:** start on one device and go on with another. Your progress is kept on the PC.
- **🔖 My List:** keep titles for later.
- **⚡ Best server first:** when a source offers several, Rustflix tries them and starts with the best one, dub before sub.
- **🎞️ Conversion while you watch:** what a device cannot play is converted with the fastest encoder your PC has.
- **🌈 A page that glows:** every title lights the page with the colours of its cover.
- **🖼️ Small covers:** pictures are shrunk on the PC before an old device has to load them.
- **⌨️ Keys on a PC:** Space, ← →, `N` for the next episode, `/` for search.
- **🩺 Diagnostics:** a page that shows what the browser can play and what went wrong.

</details>

---

## ⚡ Quick Start

### Path 1: Windows, with a double-click

1. Install [Rust](https://rustup.rs). If it offers to install the Visual Studio build tools, say yes.
2. Install [FFmpeg](https://ffmpeg.org/download.html), which converts videos: `winget install Gyan.FFmpeg`
3. [Download Rustflix](https://github.com/T4fs/rustflix/archive/refs/heads/main.zip) and unzip it.
4. Double-click `start-rustflix.bat`.

### Path 2: Terminal

```bash
git clone https://github.com/T4fs/rustflix.git
cd rustflix
./start-rustflix.sh        # on Windows: .\start-rustflix.bat
```

The first start builds the program and takes 10 to 15 minutes. Later starts take a few seconds. The window then shows the address for your other devices, for example `http://192.168.1.20:8080`. Always use `http://`, not `https://`.

<details>
<summary><b>A device cannot reach the PC?</b></summary>

Windows Firewall is the usual reason. Set your home Wi-Fi to *Private*, then allow Rustflix there. In PowerShell **as
administrator** (use the path of your own `rustflix.exe`):

```powershell
Set-NetConnectionProfile -InterfaceAlias 'Wi-Fi' -NetworkCategory Private
New-NetFirewallRule -DisplayName 'Rustflix (home network)' -Direction Inbound -Action Allow -Profile Private -Protocol TCP -LocalPort 8080 -Program 'C:\path\to\rustflix.exe'
```

</details>

<details>
<summary><b>Change the port or the data folder</b></summary>

Copy `rustflix.env.example` to `rustflix.env` and change it there. Keep the data folder out of OneDrive.

</details>

---

## 🕐 The First Five Minutes

| Minute | Do this | And then |
|---|---|---|
| **1** | Open `http://localhost:8080` on the PC | The home page appears, still empty |
| **2** | **Settings → Local Folders**: add a folder with videos | Your films and series show up |
| **3** | Open the address from the window on a tablet, phone or laptop | The same page, in the same network |
| **4** | On an iPad or iPhone, tap Share, then **Add to Home Screen** | A full-screen icon, like an app |
| **5** | Start a film on one device, then open Rustflix on another | It goes on where you stopped |

---

## 📱 Old and New Devices

| Device | How it goes |
|---|---|
| **iPad 4 from 2012** (iOS 10.3.3) | The first old device Rustflix is tuned for |
| **Computers, phones and tablets with a current browser** | Open the address and watch. HLS streams need Safari, or a current Chrome or Edge |
| **More old and new devices** | Planned. [Tell me which one you have](https://github.com/T4fs/rustflix/issues/new) |

---

## 📁 Videos From Your PC

**Settings → Local Folders**: enter a folder such as `D:\Videos\Movies`, choose what it contains, and tap *Add folder*.

- Series are recognised by names such as `Show S01E02.mkv`, `Show/Season 1/02 - Title.mkv` or `[Group] Show - 07.mkv`.
- `poster.jpg` in a title's folder, or `Film.jpg` next to `Film.mkv`, becomes its artwork.
- `Film.srt` or `Film.en.srt` next to the video becomes a subtitle track. Text subtitles inside the file work too.
- With a TMDB key (Settings → Playback & iPad 4), posters and descriptions are looked up.

---

## 🔌 Connect Your Own Sources

**Settings → Connections → Add Connection**. Read and accept the notice first: you are responsible for what you connect.

| You enter | Rustflix does |
|---|---|
| A website | Finds the title cards, search and player, and drafts a blueprint |
| `.../manifest.json` | Uses it as a Stremio add-on (direct links only, no torrents) |
| `.../list.m3u` | Lists the channels or videos of the playlist |
| A JSON API | Finds the list of titles and drafts a blueprint |

*Inspect & Build API* creates a draft. Check it in the **Live Test Console**: *Test Home* fills in an item id,
*Test Details* fills in an episode id, and *Test Stream* looks for the video. Change a rule and test again until it
fits, then save. *Export* leaves out cookies and access keys, so the text can be shared.

What cannot work: DRM-protected streams, sites that show a browser check or captcha, and sites that need a sign-in
(unless you add your own session cookie as a header).

<details>
<summary><b>All blueprint fields and rules</b></summary>

```json
{
  "base_url": "https://example.com",
  "display_name": "Example",
  "media_types": ["movie", "tv", "anime"],
  "headers": { "Referer": "https://example.com/" },
  "allow_private_network": false,
  "document": "html",
  "endpoints": {
    "home": "/",
    "search_url_template": "/search?q={query}&page={page}",
    "catalog_url_template": { "movie": "/movies?page={page}", "tv": "/tv?page={page}" },
    "detail_url_template": "/title/{id}"
  },
  "extractors": {
    "cards": "div.card",
    "id": "a@href",
    "title": "h3",
    "poster": ["img@data-src", "img@src"],
    "year": { "rule": "@text", "regex": "((?:19|20)\\d{2})" },
    "episodes": "a[href*=\"/episode\"]",
    "embed_or_stream_url": "iframe@src"
  },
  "stream_resolver": "direct_regex"
}
```

**Rules**

| Rule | Meaning |
|---|---|
| `h3.title` | Text of the first match |
| `img@data-src`, `@href` | An attribute; without a selector, of the element itself |
| `json:data.items[*].name` | A path in JSON; `..key` searches every level |
| `regex:"file":"([^"]+)"` | First group of a pattern |
| `const:Movie` | Fixed text |
| `["a", "b"]` | The first rule that finds something |
| `{"rule": ..., "regex": ..., "template": "https://x/{value}"}` | Clean up what a rule found |

**`document`** (and `detail_document` for title pages): `html`, `json`, `next_data`, `nuxt`, `sveltekit`, `jsonld`, `rss`,
or `rendered` to read the page after its scripts ran.

**`endpoints`** also has `episodes_url_template` and `stream_url_template`. Templates know `{id}`, `{query}`, `{page}`,
`{type}`, `{episode}`, `{season_number}` and `{episode_number}`.

**`extractors`**
- In a card: `cards`, `id`, `title`, `poster`, `year`, `badge`, `rating`, `card_synopsis`, `card_backdrop`, `card_type`, `card_genres`
- On the title page: `detail_title`, `detail_poster`, `backdrop`, `synopsis`, `detail_year`, `detail_rating`, `genres`, `cast`
- Episodes: `seasons`, `season_number`, `episodes`, `episode_id`, `episode_number`, `episode_season`, `episode_title`, `episode_thumbnail`
- Streams: `streams`, `embed_or_stream_url`, `stream_label`, `stream_audio`, `subtitle_url`, `subtitle_label`

**`stream_resolver`**
- `direct_regex` looks for `.m3u8`, `.mp4` and `.mpd` addresses in the watch page and the players it embeds.
- `json_api` reads the answer of `stream_url_template`.
- `headless_sniff` opens the page in the Chrome, Edge or Brave installed on the PC, with ads and pop-ups blocked, and
  notes what its player requests. It takes up to 15 seconds.

</details>

---

## 📺 Playback

- **Direct Proxy (Fast)** sends the video as it is. The iPad 4 plays H.264 up to 1080p30 with AAC sound.
- **iPad 4 Safe Transcode** converts anything else. Rustflix switches to it by itself when direct playback fails.

At startup Rustflix measures the encoders of your PC and uses the fastest. Conversion stops 45 seconds after the last
request and its files are deleted.

---

## 🔧 Under the Hood

| Part | What it is |
|---|---|
| **Server** | One Rust program with Axum. The database (SQLite) is built in |
| **Video** | FFmpeg, with x264 or the encoder of your NVIDIA, Intel or AMD graphics, whichever is fastest |
| **Pages** | 117 KB of hand-written ES5. No framework, and everything comes from your own PC |
| **Glass** | [06-glass.js](web/src/js/06-glass.js), the optics of [liquid-rust](https://github.com/al1h3n/liquid-rust) translated to WebGL 1 |
| **Tests** | 111, from single rules up to connecting, browsing, playing and converting |

<details>
<summary><b>Work on it yourself</b></summary>

```
cargo test                          # unit tests and end-to-end gates (uses FFmpeg and Chrome when installed)
node web/build.js                   # web/src → web/dist
cd web && npm install && npm run check   # proves ES5 only, and no CSS that iOS 10 lacks
```

`web/dist` is part of the project, so building the server needs no Node. The running program reads the interface
from `web/dist` in the project folder, so after `node web/build.js` a reload of the page is enough. The copy inside
the program is only used when that folder is missing.

</details>

---

## 🔒 Private by Design

Rustflix has no password. It only answers devices in your home network, and everyone there can use it. Program paths and
access from outside can only be changed on the PC itself, at `http://localhost:8080`. Pages you connect cannot reach devices in your network unless
you allow it for that connection.

---

## 📋 Responsible & Open

Rustflix comes without content. It plays your own files and the sources you connect, and you are responsible for those: only connect what you are allowed to watch. It does not get around copy protection.

[MIT License](LICENSE). Built on ideas and code from [rustyfin](https://github.com/mensonones/rustyfin), [shizu](https://github.com/iori-rs/shizu) and [liquid-rust](https://github.com/al1h3n/liquid-rust), all MIT.

---

## 🧭 What's Next

More devices. The iPad 4 was the first, and other old and new ones will follow.

Got one lying in a drawer? [Open an issue](https://github.com/T4fs/rustflix/issues/new) and tell me what it is and which browser it has.
