<div align="center">

<img src="docs/media/logo.png" width="112" alt="Rustflix logo: a white star with a play button in the middle">

# Rustflix

[![MIT License](https://img.shields.io/badge/license-MIT-5a78d1?style=flat-square)](LICENSE) [![Built with Rust](https://img.shields.io/badge/built_with-Rust-5a78d1?style=flat-square&logo=rust)](https://www.rust-lang.org) [![Old and new devices](https://img.shields.io/badge/devices-old_%26_new-5a78d1?style=flat-square)](#-old-and-new-devices) [![GitHub stars](https://img.shields.io/github/stars/T4fs/rustflix?style=flat-square&color=5a78d1)](https://github.com/T4fs/rustflix/stargazers)

### Your own streaming page at home. Even the old tablet gets to play.

_One PC or phone. Every screen in the house._

![The home page of Rustflix: a featured series, Continue Watching and the floating glass bar](docs/media/home.jpg)

Rustflix runs on your PC or on an Android phone. Every other device just opens a web page: nothing to install, no account, and no app store that dropped your model years ago.

**[Download for Windows](https://github.com/T4fs/rustflix/releases/latest/download/Rustflix.exe)** · **[Download for Android](https://github.com/T4fs/rustflix/releases/latest/download/Rustflix.apk)** · **[See what it does](#-what-it-does)** · **[Report a problem](https://github.com/T4fs/rustflix/issues)**

<sub>Real screenshots. Covers and film stills belong to their owners and are not part of Rustflix.</sub>

</div>

---

<div align="center">

**[Quick Start](#-quick-start) · [What It Does](#-what-it-does) · [First Five Minutes](#-the-first-five-minutes) · [Devices](#-old-and-new-devices) · [Your Videos](#-videos-from-your-pc) · [Sources](#-connect-your-own-sources) · [Under the Hood](#-under-the-hood) · [What's Next](#-whats-next)**

</div>

---

## 🌍 Why This Exists

Old tablets rarely die. They get left behind. The screen is still fine, but apps stop installing and modern pages stop loading.

Rustflix takes the hard work off them. Your PC or phone finds, sorts and converts the videos. The device only has to show a light page and play a format it understands. And because it is just a web page, a brand-new phone or laptop gets the same thing.

> If it has a browser, it deserves a movie night.

---

## 🎬 What It Does

Add folders from your PC, or connect the sources you use yourself. Everything ends up on one page.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/media/player.jpg" alt="The player with the list of episodes beside it" width="100%"><br><b>A player that keeps going</b><br><sub>Resume where you stopped, and the next episode starts by itself.</sub></td>
<td width="50%" valign="top"><img src="docs/media/rows.jpg" alt="Rows of covers behind the glass bar" width="100%"><br><b>Everything on one page, under glass</b><br><sub>The floating bar and buttons bend and tint the covers that scroll behind them.</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/media/seasons.jpg" alt="A row of seasons with servers, playback, audio and subtitles below" width="100%"><br><b>Every season in one row</b><br><sub>Seasons, specials and films of a series side by side. Servers, dub, sub and subtitles sit right below.</sub></td>
<td width="50%" valign="top"><img src="docs/media/connections.jpg" alt="The list of connected sources in the settings" width="100%"><br><b>Your sources, your choice</b><br><sub>Add a website, a playlist, an add-on or an API. Switch each one on or off, test it and share its blueprint.</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><b>👤 A profile for everyone</b><br><sub>With two or more, Rustflix asks who is watching. Everybody has their own list, progress and suggestions, and one of twelve faces.</sub></td>
<td width="50%" valign="top"><b>✨ Suggestions that fit you</b><br><sub>Right below Continue Watching, picked from all your sources by what you usually watch. The next season comes first.</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><b>🎚️ Filters across all sources</b><br><sub>Genre, season, year, type, status, language, rating, episodes and source, in any combination.</sub></td>
<td width="50%" valign="top"><b>🤝 Others' Connections</b><br><sub>Add with one click what others use: from the [public list](https://t4fs.github.io/rustflix/#connections), or from the other devices in your home.</sub></td>
</tr>
</table>

<details>
<summary><b>Everything else it does</b></summary>

- **▶️ Continue Watching:** start on one device and go on with another. After an episode it offers the next one.
- **🔐 Your taste stays yours:** suggestions are worked out on your own PC or phone. Nobody else learns what you watch.
- **📚 Filters that keep looking:** what a source leaves out of its lists, Rustflix looks up on the page of each title while you wait.
- **🔖 My List:** keep titles for later.
- **🔎 One search for everything:** all your sources answer at once, and you can filter the results by source.
- **⚡ Best server first:** when a source offers several, Rustflix tries them and starts with the best one, dub before sub. The one you pick yourself becomes the default, and a server that does not play is passed over.
- **🎞️ Conversion while you watch:** what a device cannot play is converted with the fastest encoder your PC has.
- **🌈 A page that glows:** every title lights the page with the colours of its cover.
- **🪶 Light pages:** covers are shrunk on the PC and pages stay small, so a tablet with 1 GB of memory can keep up.
- **📷 One look and you are in:** Settings → Devices shows the address as a QR code for the other screens.
- **⌨️ Keys on a PC:** Space, ← →, `N` for the next episode, `/` for search, `F11` for the whole screen in the Windows app.
- **🩺 Diagnostics:** a page that shows what the browser can play and what went wrong.

</details>

---

## ⚡ Quick Start

### 💻 Windows 10 and 11

The newest version is **1.3**, the first stable one. If something does not work, [tell me](https://github.com/T4fs/rustflix/issues/new).

1. Download **[Rustflix.exe](https://github.com/T4fs/rustflix/releases/latest/download/Rustflix.exe)** and double-click it. That is all: nothing gets installed, and Rustflix opens in a window of its own.
2. The app is new and carries no paid certificate, so Windows may stop it. Then choose **More info** and **Run anyway**.
3. If Windows asks whether Rustflix may use your network, allow it. The other devices need that.

Close the window whenever you like: the star beside the clock keeps Rustflix running for the other devices. Right-click it to quit, or to start Rustflix together with Windows. For videos that a device cannot play, **Settings → Playback** installs FFmpeg with one click.

### 📱 Android 7 and later

1. Download **[Rustflix.apk](https://github.com/T4fs/rustflix/releases/latest/download/Rustflix.apk)** on the phone, open it and allow the installation from your browser.
2. Choose a folder with videos, or connect a source.
3. **Settings → Devices** shows the address for the other screens. They have to be in the same Wi-Fi, or in the hotspot of the phone.

The phone does what a PC would do, conversion included: its video chip does the work. A notification shows that Rustflix is running and stops it. Converting takes battery, so plug the phone in for a long evening. Websites that only work in a full browser need Rustflix on a PC.

### 🛠️ From the source, also on Linux and Mac

Install [Rust](https://rustup.rs) and [FFmpeg](https://ffmpeg.org/download.html) (on Windows: `winget install Gyan.FFmpeg`), then:

```bash
git clone https://github.com/T4fs/rustflix.git
cd rustflix
./start-rustflix.sh        # on Windows: double-click start-rustflix.bat
```

The first start builds the program and takes 10 to 15 minutes. Later starts take a few seconds. The window then shows the address for your other devices, for example `http://192.168.1.20:8080`. Always use `http://`, not `https://`.

<details>
<summary><b>Where do the apps come from, and how do I update them?</b></summary>

[GitHub builds both apps](.github/workflows/apps.yml) from the code you see here. The [release page](https://github.com/T4fs/rustflix/releases/latest) lists the SHA-256 fingerprint of each file, so you can check your download: `Get-FileHash Rustflix.exe`.

To update, download the new file. On Windows it replaces the old one, on Android you install it over the old one. Your sources, lists and progress stay: they are kept in `%LOCALAPPDATA%\Rustflix` on Windows and inside the app on Android. If a `rustflix.env` lies beside `Rustflix.exe`, the data folder named in there is used instead.

</details>

<details>
<summary><b>A device cannot reach the PC?</b></summary>

Both have to be in the same network. Some guest networks and hotel Wi-Fis keep devices apart.

On Windows, the firewall is the usual reason. Set your home Wi-Fi to *Private*, then allow Rustflix there. In PowerShell **as
administrator** (use the path of your own `Rustflix.exe`):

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
| **1** | Start Rustflix | It asks what you are into, anime or movies, and connects sources that fit from the [public list](https://t4fs.github.io/rustflix/#connections). Or skip that and set it up yourself |
| **2** | **Add your videos**: tap your way to a folder | Your films and series show up |
| **3** | **Watch on another screen**: scan the code with a tablet or phone | The same page, in the same network |
| **4** | On an iPad or iPhone, tap Share, then **Add to Home Screen** | A full-screen icon, like an app |
| **5** | Start a film on one device, then open Rustflix on another | It goes on where you stopped |

---

## 📱 Old and New Devices

Rustflix opens in any browser from about 2016 on: Safari 10, Chrome 49, Edge 16, Firefox 36 or anything newer. That is a lot of devices, so here they are by name.

> It is in use on a Windows PC and tuned for the iPad 4. The others have a new enough browser, but not every one has been tried yet. [Tell me how yours does](https://github.com/T4fs/rustflix/issues/new).

### 🍎 Apple

| Device | Models |
|---|---|
| **iPhone** | 5, 5c, 5s, 6, 6 Plus, 6s, 6s Plus, SE (1st, 2nd and 3rd generation), 7, 7 Plus, 8, 8 Plus, X, XR, XS, XS Max, 11, 11 Pro, 11 Pro Max, 12 mini, 12, 12 Pro, 12 Pro Max, 13 mini, 13, 13 Pro, 13 Pro Max, 14, 14 Plus, 14 Pro, 14 Pro Max, 15, 15 Plus, 15 Pro, 15 Pro Max, 16e, 16, 16 Plus, 16 Pro, 16 Pro Max, 17e, 17, Air, 17 Pro, 17 Pro Max, 18 Pro, 18 Pro Max, Duo |
| **iPad** | iPad 4 (the one Rustflix is tuned for), 5th, 6th, 7th, 8th, 9th and 10th generation, iPad (A16) |
| **iPad mini** | mini 2, mini 3, mini 4, 5th and 6th generation, mini (A17 Pro), mini (A20 Pro) |
| **iPad Air** | Air, Air 2, 3rd, 4th and 5th generation, 11-inch and 13-inch with M2, M3 or M4 |
| **iPad Pro** | 9.7-inch, 10.5-inch, 12.9-inch (1st to 6th generation), 11-inch (1st to 4th generation), 11-inch and 13-inch with M4 or M5 |
| **iPod touch** | 6th and 7th generation |
| **Mac** | iMac and MacBook from late 2009, MacBook Pro, Mac mini and Mac Pro from mid 2010, MacBook Air from late 2010, iMac Pro, Mac Studio, and every later Mac |
| **Vision** | Apple Vision Pro |

### 🤖 Android

Every phone and tablet with **Android 5 or later**. Update Chrome first, to the newest version your device can get.

| Brand | Models |
|---|---|
| **Samsung** | Galaxy S4 and every later S, Note 3 and every later Note, every Z Fold and Z Flip, the A, M and F series, Tab S, Tab A and Tab Active |
| **Google** | Every Pixel, Pixel Fold and Pixel Tablet, Nexus 4, 5, 5X, 6, 6P, 7, 9 and 10 |
| **Xiaomi** | Xiaomi, Redmi and POCO |
| **OnePlus, OPPO, realme, vivo** | Every OnePlus, and the others with Android 5 or later |
| **Motorola, Lenovo** | Every Moto G, Moto E and Moto X, Edge, Razr with Android, Lenovo Tab and Yoga Tab |
| **Sony** | Xperia Z and every later Xperia |
| **Huawei, HONOR** | Phones and tablets with Android 5 or later |
| **Nothing, Fairphone** | Every Nothing Phone, Fairphone 2 and later |
| **ASUS** | ZenFone 2 and later, every ROG Phone |
| **Nokia, HMD** | Every Android phone from 2017 on |
| **LG, HTC** | LG G2 and later, V10 and later, HTC One (M7) and later |
| **BlackBerry** | Priv, DTEK50, DTEK60, KEYone, Motion, KEY2 |
| **Amazon** | Fire tablets from 2015 on, in the Silk browser |
| **More brands** | TECNO, Infinix, itel, TCL, Alcatel, ZTE, nubia, Symphony, Walton, Micromax, Doogee, Ulefone, Blackview and others with Android 5 or later |

### 💻 Computers

| Device | Models |
|---|---|
| **Windows** | Every PC, laptop and tablet with Windows 10 or 11, Surface included |
| **Linux** | Every PC with a current Firefox, Zen, Chrome or Edge |
| **Chromebook** | Every model that still gets updates |
| **Steam Deck** | In desktop mode, with Firefox, Chrome or Edge |

Firefox, Zen, Chrome, Edge and Safari play everything, converted videos and HLS streams included. Firefox and Zen have no HLS player of their own, so Rustflix brings one along for them. It was tested in Zen, which is built on Firefox.

### 📺 TVs, consoles and headsets

| Device | Models |
|---|---|
| **Samsung TV** | Every Tizen TV from 2018 on: QLED, Neo QLED, OLED, Crystal UHD, The Frame, The Serif |
| **LG TV** | Every webOS TV from 2018 on: UHD, NanoCell, QNED, and OLED from B8, C8, E8, G8 and W8 up to today's models |
| **Fire TV** | Fire TV, Fire TV Stick, Fire TV Cube and TVs with Fire TV built in, in the Silk browser |
| **Echo Show** | In the Silk browser |
| **Xbox** | Xbox One, One S, One X, Series S and Series X, in Microsoft Edge |
| **Meta Quest** | Quest 2, Quest Pro, Quest 3 and Quest 3S |

### 🕰️ Not yet

| Device | Why |
|---|---|
| **iPhone 4s and older, iPad 1, 2 and 3, the first iPad mini, iPod touch 5 and older** | They stop at iOS 9 or earlier |
| **Samsung and LG TVs from 2017 and older** | Their built-in browser is too old |
| **Apple TV, Apple Watch, Chromecast, Nintendo Switch** | They have no normal web browser |

More old and new devices are planned.

---

## 📁 Videos From Your PC

**Settings → Local Folders**: tap your way to a folder, choose what it contains, and tap *Add folder*. From another device you can type the path, such as `D:\Videos\Movies`.

- Series are recognised by names such as `Show S01E02.mkv`, `Show/Season 1/02 - Title.mkv` or `[Group] Show - 07.mkv`.
- `poster.jpg` in a title's folder, or `Film.jpg` next to `Film.mkv`, becomes its artwork.
- `Film.srt` or `Film.en.srt` next to the video becomes a subtitle track. Text subtitles inside the file work too.
- With a TMDB key (Settings → Playback), posters and descriptions are looked up.
- On a phone with Android 11 or later, apps see videos but not the subtitle files beside them. Subtitles inside a video work.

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

**Settings → Others' Connections** has two lists, and adds anything on them with one click:

- **From everywhere:** the [public list](https://t4fs.github.io/rustflix/#connections), a [file on GitHub](https://github.com/T4fs/rustflix/tree/connections). Nothing gets there by itself. *Suggest one of yours* fills in a form, and the connection appears once it has been approved. Sites that stream without permission are not accepted.
- **At home:** what every other Rustflix in your home network has connected. Your own connections are visible there too, until you hide them with their switch.

Each connection stays on the device of its owner. Cookies and access keys are never passed on, and connections with a key in
their address are not shared at all. For a friend, the same page makes a code to send with any messenger.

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
- **Safe Transcode** converts anything else. Rustflix switches to it by itself when direct playback fails.

At startup Rustflix measures the encoders of your PC and uses the fastest. A phone uses its video chip. Conversion stops 45 seconds after the last
request and its files are deleted.

---

## 🔧 Under the Hood

| Part | What it is |
|---|---|
| **Server** | One Rust program with Axum. The database (SQLite) is built in |
| **Video** | FFmpeg, with x264 or the encoder of your NVIDIA, Intel or AMD graphics, whichever is fastest |
| **Pages** | 191 KB of hand-written ES5. No framework, and everything comes from your own PC or phone |
| **Windows app** | The same server in a window of WebView2, the part of Edge that comes with Windows ([src/desktop](src/desktop)) |
| **Android app** | The same server as a program inside a small Java app, with FFmpeg under the LGPL ([android](android)) |
| **Firefox and Zen** | [hls.js](https://github.com/video-dev/hls.js) plays HLS there. Browsers that can do it themselves, like Safari on the iPad, never load it |
| **Glass** | [06-glass.js](web/src/js/06-glass.js), the optics of [liquid-rust](https://github.com/al1h3n/liquid-rust) translated to WebGL 1 |
| **Suggestions and filters** | A memory of the titles your sources have ([titles.rs](src/titles.rs)), filled while you use Rustflix ([learn.rs](src/learn.rs)), and a small formula for taste ([suggest.rs](src/suggest.rs)) |
| **Tests** | 144, from single rules up to connecting, browsing, playing and converting. GitHub also tries both apps, on Windows and on two virtual phones |

<details>
<summary><b>Work on it yourself</b></summary>

```
cargo test                          # unit tests and end-to-end gates (uses FFmpeg and Chrome when installed)
node web/build.js                   # web/src → web/dist
cd web && npm install && npm run check   # proves ES5 only, and no CSS that iOS 10 lacks
cargo build --release --features desktop --bin rustflix-desktop   # the Windows app
```

The Android app needs the Android SDK and NDK, on Linux: `android/ffmpeg.sh` and `android/server.sh` build the programs for one kind of phone, `android/build.sh` puts the app together, and `tests/phone.js` tries it on an emulator. [The workflow](.github/workflows/apps.yml) shows all steps.

`web/dist` is part of the project, so building the server needs no Node. The running program reads the interface
from `web/dist` in the project folder, so after `node web/build.js` a reload of the page is enough. The copy inside
the program is only used when that folder is missing.

</details>

---

## 🔒 Private by Design

Rustflix has no password. It only answers devices in your home network, and everyone there can use it and open every profile. What you watch, your lists and your suggestions stay on the PC or phone that runs Rustflix. Program paths and
access from outside can only be changed on the PC or phone itself. Pages you connect cannot reach devices in your network unless
you allow it for that connection.

---

## 📋 Responsible & Open

Rustflix comes without content. It plays your own files and the sources you connect, and you are responsible for those: only connect what you are allowed to watch. It does not get around copy protection.

[MIT License](LICENSE). Built on ideas and code from [rustyfin](https://github.com/mensonones/rustyfin), [shizu](https://github.com/iori-rs/shizu) and [liquid-rust](https://github.com/al1h3n/liquid-rust), all MIT. It also comes with [hls.js](https://github.com/video-dev/hls.js), under the [Apache License 2.0](web/src/hls.LICENSE.txt). The Android app also contains [FFmpeg](https://ffmpeg.org) (LGPL 2.1 or later) and [dav1d](https://github.com/videolan/dav1d) (BSD 2-Clause), [built from their source](android/ffmpeg.sh) with [one small change to FFmpeg](android/ffmpeg.patch); their licences travel inside the app.

---

## 🧭 What's Next

More devices. The iPad 4 was the first, and other old and new ones will follow.

Got one lying in a drawer? [Open an issue](https://github.com/T4fs/rustflix/issues/new) and tell me what it is and which browser it has.
