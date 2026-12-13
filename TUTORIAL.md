# Tutorial

This guide sets up AutoSplit-rs for your first run. For every setting and file name option, see [MANUAL.md](MANUAL.md).

## How it works

AutoSplit-rs compares your capture with split images: pictures of the screen at each split, like when a boss dies. When the capture matches the current split's image closely enough, it splits your timer. Make Split Images makes the split images for you from a preset for your category, and a profile keeps your setup for next time.

There are two ways to set it up, depending on how your console is captured:

| | [HDMI capture](#hdmi-capture) | [Analog capture](#analog-capture) |
| --- | --- | --- |
| For | A console with an HDMI output, like Ocarina of Time (2026) on Switch 2 | A console over component or composite, like Ocarina of Time on N64 |
| OBS | No filters, the picture as it is | Crop off the black bars and scale |
| Split images | Made from the preset's screenshots, in one click | Recorded from your own capture, with the preset's savestates if it has them |

Everyone does [step 1](#1-install), then follows their path in [step 2](#2-capture-and-split-images), then goes on with step 3.

## 1. Install

Download the zip for your system from the [releases](https://github.com/TorjeAmundsen/AutoSplit-rs/releases), and unzip it somewhere you'll keep it, like your Documents folder. There's no installer.

### On Windows

Start `AutoSplit.exe`. The first time, Windows may say it protected your PC, because the program isn't signed: click More info, then Run anyway.

### On macOS

AutoSplit-rs needs macOS 11 or newer.

1. macOS blocks the first start, because the program isn't notarized. Open Terminal in the unzipped folder and run `xattr -d com.apple.quarantine autosplit`, or try to open `autosplit` and click Open Anyway in System Settings > Privacy & Security.
2. Double-click `autosplit`. It opens in Terminal.
3. Allow the camera when macOS asks, and turn on Terminal under Input Monitoring and Accessibility in System Settings > Privacy & Security. Then quit Terminal and start AutoSplit-rs again. [MANUAL.md](MANUAL.md#macos) explains why Terminal gets them.

The first time you start OBS's Virtual Camera, macOS asks to allow OBS's camera extension. Allow it in System Settings, under Privacy & Security, or General > Login Items & Extensions on newer macOS, then start the Virtual Camera again.

### On Linux

1. Run `./autosplit` in the unzipped folder. Optionally, run `./install-desktop-entry.sh` to add it to your app menu.
2. To use hotkeys, run `sudo usermod -a -G input $USER` and `echo 'KERNEL=="uinput", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/50-uinput.rules`, then restart the computer. You can skip this with LiveSplit One or Molok as your timer and a preset with screenshots. [MANUAL.md](MANUAL.md#linux) has the details.

![AutoSplit with its icon in a Linux desktop's app menu](docs/linux-app-menu.png)

#### Virtual Camera on Linux

OBS's Virtual Camera needs the v4l2loopback kernel module:

- Debian and Ubuntu: `sudo apt install v4l2loopback-dkms`
- Fedora, from RPM Fusion: `sudo dnf install v4l2loopback`
- Arch: `sudo pacman -S v4l2loopback-dkms`

OBS loads it when you start the Virtual Camera, and may ask for your password. After restarting the computer, start the Virtual Camera before opening AutoSplit-rs's settings, or press Refresh there.

## 2. Capture and split images

Follow the path for your capture, then go on to [step 3](#3-check-your-split-images). Click the one that fits your setup:

| [**HDMI capture**](#hdmi-capture) | [**Analog capture**](#analog-capture) |
| --- | --- |
| Like Ocarina of Time (2026) on Switch 2 | Like Ocarina of Time on N64 |

This guide passes your capture on from OBS with its Virtual Camera, so OBS keeps showing it too. OBS's [Virtual Camera guide](https://obsproject.com/kb/virtual-camera-guide) explains it. Without OBS, skip its part and pick your capture card itself as the capture device.

### HDMI capture

The preset's screenshots are the console's own picture, so they only match a capture that leaves that picture as it is.

#### Set up OBS

1. Leave the capture source without Crop/Pad, Scaling/Aspect Ratio or color correction filters. To make it smaller in your layout, resize it in the scene instead, by dragging its corners or with Edit Transform.
2. Click the gear next to Start Virtual Camera, set Output Type to Source and pick your capture source. Then start the Virtual Camera.

![OBS's Virtual Camera settings with Output Type set to Source and the capture source picked](docs/obs-virtual-camera.png)

#### Pick the camera

In AutoSplit-rs, open File > Settings. On Capture Settings, pick OBS Virtual Camera as the capture device and close Settings. The Capture Region now shows your capture live, and already covers the whole picture, so there's nothing else to set.

![The settings window on Capture Settings, with OBS Virtual Camera picked as the capture device and the screenshot checkboxes below it](docs/settings-capture-device.png)

> [!NOTE]
> A 16:9 game looks squashed in the Capture Region and in Make Split Images. That's on purpose: those pictures are 4:3, the shape AutoSplit-rs compares a whole screen at. Your split images keep the game's real shape.

#### Make your split images

![Make Split Images with an Ocarina of Time (2026) preset that comes with screenshots: its splits with their screenshots on the left, 3 splits are off in the strip under the list, Save All highlighted, and the bottom line saying 30 splits have a screenshot](docs/make-split-images-screenshots.png)

1. Open File > Make Split Images. It opens beside the main window.
2. Pick your game and category's preset at the top. The bottom line says how many splits have a screenshot.
3. **Match the preset's splits to your own.** Click Choose Splits under the split list. Turn off the splits you don't split on, and turn on the optional ones you do: presets often have extra splits that start off. Click Done. Every split that's on, apart from dummies, needs a segment in your timer, or AutoSplit-rs splits on the wrong segments.
4. Click the folder button beside Folder and pick an empty folder, like a new folder named after your category.
5. Click Generate Profile..., save the profile, and choose Load It. The profile keeps your settings, the folder and the splits you chose.
6. Click Save All. Every split now says saved.

Close Make Split Images and go on to [step 3](#3-check-your-split-images).

If some splits have no screenshot, the bottom line says how many are left to grab. Make those from your own capture, as in [Record each split](#record-each-split), then click Save All again.

### Analog capture

#### Set up OBS

An analog capture usually has black bars around the game. Crop and scale it so the source is only the game.

![The same game feed twice: uncropped with black bars around it, and cropped and scaled to fill the frame](docs/obs-black-bars.png)

1. Add a Crop/Pad filter on your capture source and crop away the black bars. Use the filter, not Alt-dragging in the preview, which the Virtual Camera ignores.
2. Add a Scaling/Aspect Ratio filter below Crop/Pad, with Area filtering, that scales the game to fill your canvas's height at its own aspect ratio. For a 4:3 game that's 1440x1080 on a 1920x1080 canvas, or 960x720 on 1280x720.
3. Add any color correction now, like a LUT from [AutoLUT](https://torjeamundsen.github.io/AutoLUT/). Changing colors later means making the split images again.
4. Click the gear next to Start Virtual Camera, set Output Type to Source and pick your capture source. Then start the Virtual Camera.

![OBS's filter window for the capture source, with Apply LUT, then Crop/Pad, then Scaling/Aspect Ratio set to 1440x1080 and Area](docs/obs-filters.png)

> [!IMPORTANT]
> Crop/Pad has to be above Scaling/Aspect Ratio. OBS runs filters from the top down, so with Scaling/Aspect Ratio first, the game comes out smaller than the size you set, and can be squashed or stretched.

#### Pick the camera and set the capture region

1. In AutoSplit-rs, open File > Settings. On Capture Settings, pick OBS Virtual Camera as the capture device and close Settings. The Capture Region now shows your capture live.
2. Set the region boxes on the left so the Capture Region shows only the game. For a 4:3 game on a 16:9 canvas, click Crop to 4:3. For anything else, [MANUAL.md](MANUAL.md#capture-region) shows how to work out the boxes.

![The capture region before and after Crop to 4:3: 1920x1080 with black bars on both sides of the game, then 240, 0, 1440x1080 with only the game](docs/capture-region.png)

Split images are made from the capture region, so if you change it later, make them again.

#### Make your split images

![Make Split Images: the game, preset and folder at the top left, the splits below them with Choose Splits under the list, and the capture region and the selected split's Output Preview on the right](docs/make-split-images.png)

1. Open File > Make Split Images. It opens beside the main window.
2. Pick your game and category's preset at the top.
3. **Match the preset's splits to your own.** Click Choose Splits under the split list. Turn off the splits you don't split on, and turn on the optional ones you do: presets often have extra splits that start off. Click Done. Every split that's on, apart from dummies, needs a segment in your timer, or AutoSplit-rs splits on the wrong segments.
4. Click the folder button beside Folder and pick an empty folder, like a new folder named after your category.
5. Click Generate Profile..., save the profile, and choose Load It. The profile keeps your settings, the folder and the splits you chose.
6. Click Save All. It saves the fade splits, which are made from their color.
7. Make the other splits from your capture, as below.

#### Record each split

A split's moment can last a single frame, which is hard to catch with a keypress. So record a few seconds around it and pick the frame afterwards:

1. In File > Settings > Hotkeys, set a Record screenshots hotkey. On Capture Settings, set Comparison FPS Limit to the game's frame rate, like 60.
2. Select the split in Make Split Images, and get to just before its moment, by playing or with a [savestate](#savestates).
3. Press the Record screenshots hotkey right before the moment, and again right after it. It stops by itself after 10 seconds.
4. Click Use Screenshots..., open the new `recording_` folder, like `recording_001`, and pick the frame of the split's moment.
5. Select the next split and do the same.
6. When every split has its frame, click Save All, and close Make Split Images.

To redo a split, select it, pick another frame and click Save All again. For a screen that stays the same for a while, Grab is quicker: get to the screen and click Grab, and it saves the split and selects the next one.

#### Savestates

If Copy Savestates can be clicked, the preset comes with savestates for a practice tool, like gz for Ocarina of Time. Each loads the game on the exact frame its split's image was made for, so you don't have to play through the category.

1. Click Copy Savestates, and paste them where the practice tool loads them from, like its folder on the SD card. They're numbered in the order of the splits.
2. Select the first split without an image, load its savestate, and record it as above. If Savestate Instructions has a card for the split, do what it says first.
3. Do the same for each split, in order.

![Savestate Instructions with the selected split's card highlighted](docs/savestate-instructions.png)

### No preset for your category

Take your own screenshots: click Take Screenshot at each split, rename the files in order, like `01_FirstBoss.png`, and erase what changes from run to run in an image editor. [MANUAL.md](MANUAL.md#split-image-file-names) explains file names and masks, and [Editing presets](MANUAL.md#editing-presets) how to make a preset.

## 3. Check your split images

File > Live Tester compares one split image with the capture, without a run. Check a few before your first run.

![The Live Tester as a split's screen comes up: the similarity climbs past the threshold, Highest gets its green dot, and the frames where it would split appear on the right](docs/live-tester.gif)

1. Open File > Live Tester. Use `<` and `>` beside Open Image... to pick a split.
2. Get to that split's screen in the game.
3. When the bar reaches the black line, the threshold, the image matches, and the frame it matched on appears on the right.

If an image never matches, see [Troubleshooting](#troubleshooting).

## 4. Connect your timer

Pick one. Whichever you use, it needs a segment for each split you chose, apart from dummies, which compare without splitting.

### LiveSplit (Windows)

LiveSplit starts AutoSplit-rs itself and tells it about every start, split and reset.

1. Download `LiveSplit.AutoSplitIntegration.dll` from the [AutoSplit Integration releases](https://github.com/Toufool/LiveSplit.AutoSplitIntegration/releases/latest).
2. Close LiveSplit, put the file in LiveSplit's `Components` folder, and start LiveSplit again.
3. Right-click LiveSplit, choose Edit Layout..., click +, and add AutoSplit Integration from the Control category.
4. Open Layout Settings, and on the AutoSplit Integration tab, choose `AutoSplit.exe` and your profile.

![LiveSplit's Layout Settings with the AutoSplit Integration component, AutoSplit.exe and a profile picked](docs/livesplit-integration.png)

From now on, LiveSplit opens AutoSplit-rs with your layout. Close the AutoSplit-rs you started yourself.

#### A layout for each category

The layout decides which profile AutoSplit-rs uses. If you run more than one category, save a layout for each with Save Layout As..., each with its category's profile picked. Then open each category's splits, choose Edit Splits..., turn on Use Layout and pick the category's layout. Opening a category's splits then switches the split images too.

### LiveSplit One

Works on Windows, macOS and Linux, with no hotkeys or permissions.

1. In AutoSplit-rs, open File > Settings > Other and choose LiveSplit One (WebSocket) as the timer.
2. In [LiveSplit One](https://one.livesplit.org), choose Connect to Server from its menu and enter `ws://localhost:16835`.

![LiveSplit One's Connect to Server dialog with ws://localhost:16835 entered](docs/livesplit-one-connect.png)

Connect again each time you start AutoSplit-rs, since LiveSplit One doesn't reconnect by itself.

### Another timer

Set the same split, reset, undo, skip and pause keys in File > Settings > Hotkeys as in your timer, and turn on global hotkeys in the timer. On Linux, [Molok](MANUAL.md#molok-linux) can be controlled directly.

## 5. Do a run

1. Save your profile with File > Save Profile, if you changed anything since Generate Profile.
2. Click Start Auto Splitter, or start your timer. With LiveSplit or LiveSplit One, starting the timer starts AutoSplit-rs too.
3. Play. Current Image shows the split image being compared, and the similarity viewer how close the capture is to it.

![The main window during a run, with the live capture on the left and the current split image on the right](docs/main-window.png)

Next time, start the Virtual Camera in OBS, start AutoSplit-rs (or LiveSplit), and run. If there's exactly one profile next to the program, it's loaded at start, otherwise use File > Load Profile.

## Troubleshooting

Help > View Log says what AutoSplit-rs did and why, like why it didn't split. Start there.

**The Capture Region is gray, or says OBS Virtual Camera isn't started.** Start the Virtual Camera in OBS.

**OBS Virtual Camera isn't in the device list.** Start the Virtual Camera, then press Refresh in Settings. On Linux, install v4l2loopback, see [Virtual Camera on Linux](#virtual-camera-on-linux). On macOS, allow the camera for Terminal.

**The game is smaller than the size set in Scaling/Aspect Ratio.** Scaling/Aspect Ratio is above Crop/Pad in the source's filters. Drag it below Crop/Pad.

**A split made from a preset's screenshot never matches.** Your capture's picture differs from the console's. Remove any crop, scaling or color correction filters from the capture source in OBS, and check that the capture region covers the whole picture. If it still doesn't match, make that split from your own capture, as in [Record each split](#record-each-split).

**It never splits.** Watch the similarity viewer at the split: Live has to reach Threshold.
- Far below: the capture changed since the image was made, like the capture region, OBS's filters or the capture card's settings. Make the image again.
- Just below: lower that split's threshold a little. For a preset's split, turn on Advanced Make Split Images in File > Settings > Other, change it with the pencil button next to the preset, save the preset and save the image again. Otherwise, change it in the image's file name, like `(0.88)`.

**It splits too early.** Another screen looks similar enough. Raise that split's threshold the same way, or give the split before it a longer pause. [MANUAL.md](MANUAL.md#split-image-file-names) lists every file name option.

**A preset's split misses at its threshold, and splits too early when lowered.** The split's cue isn't distinct enough on your setup. For the bundled presets, open an issue on [GitHub](https://github.com/TorjeAmundsen/AutoSplit-rs/issues) or message `torje` on Discord. Say which preset and split, and what Highest reaches in the Live Tester on the split's screen and on the screen it splits too early on.

**The timer doesn't react, but AutoSplit-rs moves on.** With hotkeys, the keys in Settings > Hotkeys must be the timer's, with the timer's global hotkeys on. On Linux and macOS, check the [permissions](MANUAL.md#permissions). Or use LiveSplit One, which needs no hotkeys.

**It splits twice on one screen.** Give that split a pause, so it stops comparing for a while after splitting.

## Getting help

Stuck anywhere, or something here doesn't work for you? Message `torje` on Discord, or open an issue on [GitHub](https://github.com/TorjeAmundsen/AutoSplit-rs/issues). Help > View Log shows what AutoSplit-rs did, which helps to send along.
