# Changelog

## Unreleased

- **Bass effect can follow the beat, all systems.** "Follows: BPM" in the Bass boost section locks onto the song's tempo (60 to 190 BPM) and fires the bass effect on the beat, even where the drums are quiet. It takes a few seconds to lock on, and the panel shows the tempo it has found. Choose Half time, Every beat or Double time; the phone remote has the same choice. `--bpm` starts in this mode, and R button 6 on the controller now steps through Bass, Kick and BPM. The Bunjee Jump, Colours of the Rainbow and Golden State presets use it.
- **Phone remote, all systems.** A small web server built into the app lets a phone on the same Wi-Fi change every setting from its browser, with nothing to install. Turn on "Control from a phone" in the new Phone remote section and open the address shown, or scan the QR code. The page has the controller's buttons, the presets and the preset cycle, every slider and switch laid out like the panel, and a live miniature of the picture that can be shown full screen. Changes from the phone glide like the controller's faders. Off by default; anyone on the network can use it while it is on. The port (8640 by default) can be changed, and `--remote` turns it on for one run.
- **Lyrics round the circle stand up in 3D, all systems with lyrics.** At a steep 3D tilt the letters used to lie flat on the picture and were squashed into thin, shimmering slivers. Each letter now stands up facing the camera, at its place on the circle and sized by how far away it is, so the words stay solid and readable. "Letters stand up in 3D" in the Lyrics section (Circle only, on by default) switches back to the flat look.

## 0.5.0 (2026-12-22)

- **No more crash with Bluetooth headsets, all systems.** Some Bluetooth headsets play at 16 kHz (when their microphone is in use, for example), and the app closed as soon as it started listening to one. It now works at any sample rate; the very top of the picture stays dark, since that sound isn't in the audio at all.
- **Bass effect can follow the kick drum alone, all systems.** "Follows: Kick" in the Bass boost section picks kick drums out from the rest of the bass, so a held bass note or a sub bass no longer keeps the effect lit, and it stops at once when the drums drop out. Two new sliders, Kick sensitivity and Kick min interval; `--kick` starts in this mode; R button 6 on the controller switches. "Bass", the default, is as before.
- **Lyrics fade away when the singing stops.** A line now fades out slowly once it has been sung and the next one comes in quickly, so the words are no longer left on screen through a stretch of music with no singing, the introduction included. Two new sliders in the Lyrics section, Lyrics fade out and Lyrics fade in. Lines that follow straight on from one another look as before.
- **Preset cycle, all systems.** The Presets section can run through the saved presets by itself, in order or at random (never the same one twice running). Each is held for a set time, then every slider and colour morphs smoothly into the next preset's over a set time. Switches change half way through; stars, bass boost and the cover background fade in and out rather than popping; and a change of layout, such as cross to circle or a different mirror, dims the picture briefly as it switches.

## 0.4.1 (2026-10-10)

An Android release; the Windows and macOS apps are the same as 0.4.0 apart from the version number.

- **Lyrics, track card and album cover on Android.** The Android app now knows what is playing, so lyrics, the track card, colours from the cover and the cover background work there. For other apps' music Android requires notification access, which the Lyrics section of the panel leads to; the app's own audio file is identified from its tags, and can be given a `.lrc` file by hand. Lyrics are fetched with Android's own networking, so the app now asks for the internet permission; it is only used while "Show lyrics" is on. Windows behaviour is unchanged.
- **Android: tried on a real phone, and a crash at start fixed.** The app now runs on a Pixel 11 Pro XL. On that phone's graphics chip the app could close a moment after opening, when the screen was set up a second time before the chip had finished its earlier work; it now waits and tries again.
- **Android: says why it stopped.** If the app stops by itself, the next time it is opened it first shows what is known about why, with a button to send that on.

## 0.4.0 (2026-10-10)

Everything new here is for Windows unless it says otherwise; the macOS and Android builds gain the parts that don't depend on knowing what is playing.

- **Lyrics (Windows).** The words of the song over the picture, in time with the music. The track is read from Windows' media controls and time-synced lyrics come from LRCLIB. Off by default, because turning it on sends the title and artist of what you play to lrclib.net. They can sit at the top, middle or bottom, run round a circle that follows the 3D view, or roll away into the distance as a yellow crawl, optionally justified. The words take the palette's colours; sliders set how much they show and how much the line being sung stands out. Size, next-line preview and a sync offset kept per music app are adjustable.
- **Track card (Windows).** Title, artist, album and cover in the corner for a few seconds as each track starts, or flown in from the distance. F5, or the controller's PLAY button, flies it in on demand.
- **Colours from the album cover (Windows).** The palette can be taken from the cover of the track that is playing.
- **More palettes, all systems.** Eighteen new ones, six of them abrupt like Candy and Zigzag, making 28. Palette drift blends slowly from one palette to the next.
- **Bloom, all systems.** A soft glow round the bright parts of the picture, on by default at a low setting.
- **Starfield, all systems.** Stars behind the picture that twinkle with the treble and move with the 3D camera, with settings for brightness, density and variety of size. They can be flown through without end, at anything from a drift to streaks, and the flight can surge, slow or turn with the bass. Off by default.
- **Album cover background (Windows).** The playing track's cover, blurred and dim, behind the picture.
- **3D surfaces, all systems.** Gloss, metal and glass, with highlights that move as the camera does, and a strength slider.
- **Controller.** The marker buttons turn lyrics on and off and nudge the sync offset.
## 0.3.0 (2026-10-09)

- **macOS (experimental).** The app builds for macOS 14.6 or later as a universal app in a disk image. It draws with Metal and captures system audio with a Core Audio tap. Windows behaviour is unchanged.
- **Android (experimental).** The app builds as an APK for Android 10 or later. It draws with Vulkan, takes its sound from other apps (where they allow it), the microphone or an audio file, is worked by touch, and picks up a USB MIDI controller. Windows behaviour is unchanged.
- **Slope no longer blacks out the picture.** It now tilts about the middle of the spectrum over a range of -3 to 3 dB per octave, and faint hiss can no longer take over auto-gain.
- **HDR output on Windows.** On an HDR display the picture can use brightness above ordinary white, with base and peak brightness sliders and a test pattern. Off by default; tick "HDR output" or start with `--hdr`.

## 0.2.0 (2026-10-09)

The first release.

- **Views.** Cross (frequency against frequency, mirrored into four quadrants, with flips) and circle (frequency as rings, with an optional angular pattern).
- **Audio.** Captures the default Windows output, one or more chosen output devices added together, or an input device. Only the front left and right channels are used.
- **Analysis.** Variable-Q spectrum, 36 bins per octave over nine octaves, with bass note sharpening, whole-spectrum note sharpening, and a speed versus pitch detail control.
- **Bass.** A fast bass envelope drives a pulse from the centre or a fill of the dark areas, with an optional whole-picture flare and a choice of colour.
- **Stereo.** Sounds lean towards the side they are panned to, and out-of-phase sound takes a surround colour.
- **3D (experimental).** Tilt, height, orbit, a camera that flies around or into the picture, and a storm of raindrops.
- **Colour.** Ten palettes, reversible, with adjustable banding.
- **Controller.** Korg nanoKONTROL2 support with MIDI learn, soft pickup, and an on-screen picture of the controller (F4) showing what every control does.
- **Panel.** Folding sections, descriptions on hover, default markers on sliders, double-click a slider to return to its default, presets, FPS counter and graph, Vsync option.
- **Installer.** A Windows installer built with Inno Setup.
