# Manual

Everything AutoSplit-rs does, to look things up. For setting it up the first time, follow [TUTORIAL.md](TUTORIAL.md) instead.

- [The main window](#the-main-window)
- [Make Split Images](#make-split-images)
- [Editing presets](#editing-presets)
- [Sharing presets](#sharing-presets)
- [Live Tester](#live-tester)
- [Settings](#settings)
- [Split image file names](#split-image-file-names)
- [Fade images](#fade-images)
- [Profiles](#profiles)
- [Timers](#timers)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Permissions](#permissions)
- [Linux](#linux)
- [Command line](#command-line)

## The main window

![The main window with its parts marked: the split image folder, the region boxes, the Capture Region shown live, the current image, the similarity viewer and the buttons](docs/main-window-annotated.png)

### Split image folder

The folder with your split images, picked with Browse.... Only PNG images are used, in file name order, so number them: `01_FirstSplit.png`, `02_NextSplit.png` and so on. The file name also sets how each image is used, see [Split image file names](#split-image-file-names).

### Capture region

The part of the capture device's picture that split images are compared with, usually the whole game screen. The Capture Region picture shows it live. The region boxes set it: X and Y are where it starts, in pixels of the device's frames, and Width and Height its size. The arrow keys change a box's number by 1.

The Capture Region picture, and the pictures in Make Split Images and the Live Tester, are 4:3, the shape a split image of the whole screen is compared at (320x240). A game of another shape, like a 16:9 one, looks squashed in them. That's on purpose. The split images keep the game's own shape.

- For a 4:3 game on a 16:9 canvas, Crop to 4:3 sets the region to the 4:3 picture in the middle of the capture: X 240, Y 0, Width 1440 and Height 1080 on 1920x1080.
- A game that fills the whole capture needs the whole frame, which is what OBS Virtual Camera starts with.
- For a game of another shape, scaled to the capture's height: X = (capture width - game width) / 2, Y 0, Width = game width, Height = capture height.
- A new profile starts at 640x480 in the top left, like Toufool's AutoSplit. With OBS Virtual Camera, that region becomes the whole frame once frames arrive. A region you set yourself is never changed.

Take Screenshot saves the capture region as the next free `NNN_SplitImage.png` in the screenshot folder, or in the split image folder when none is set. Its file name shows under the button for a few seconds.

Record saves every frame of the capture region at the FPS limit, as numbered PNG files in a new folder like `recording_001` in the same folder. Use it to pick the exact frame for a split image in a game that can't advance one frame at a time. Press it again, or the Record Screenshots hotkey, to stop. While Make Split Images is open, the main window hides the button, so use the hotkey there. It stops by itself after 10 seconds. While it records, the button reads Stop Recording with a red note under it, and Make Split Images says Recording screenshots in red. When the frames are written, the bottom line of Make Split Images says how many. If saving falls behind, some frames are skipped, and it says how many.

### Current image

The split image being compared, with its file name above it. `<` and `>` move to the previous and next image without telling the timer.

The similarity viewer under the Capture Region shows, for the current image and the reset image:

| Column | What it is |
| --- | --- |
| Live | How similar the capture is to the image now, from 0 to 1 |
| Highest | The highest it got for this image |
| Threshold | What it has to reach to split |

Image Loop shows which loop of a looping image this is, and Start Image Status whether the start image is being looked for.

### Buttons

| Button | What it does |
| --- | --- |
| Start Auto Splitter | Starts comparing the split images. It doesn't start the timer: start that yourself, or press the split hotkey, which the timer hears too. With a start image, AutoSplit-rs looks for it as soon as the folder loads, and Start Auto Splitter skips it. |
| Reset | Stops comparing, without resetting the timer. |
| Undo and Skip | Move to the previous or next split, and press the undo or skip hotkey so the timer moves too. |
| Reload Split Images | Reads the split image folder again. Changes to the folder are only picked up by this button, a run start, or changing the folder or profile. |

Help > View Log lists everything AutoSplit-rs did and why, like why it didn't split. The same log is in `autosplit.log` next to the program, or in the temp folder when that folder is read-only (`~/.cache/autosplit` on Linux).

## Make Split Images

File > Make Split Images makes split images from a preset: a category's splits, each with a mask that keeps only the part of the screen that tells the split apart, and the threshold, pause, delay and flags it needs. AutoSplit-rs comes with presets for some categories, and you can make your own, see [Editing presets](#editing-presets).

![Make Split Images: the game, preset and folder at the top left, the splits below them with Choose Splits under the list, and the capture region and the selected split's Output Preview on the right](docs/make-split-images.png)

It opens beside the main window, but not during a run. While it's open, the main window only has the Help menu and Settings, so set the capture region first. Like with the [Live Tester](#live-tester), nothing is compared and a start from the timer is ignored until it closes. The split images are saved into the profile's split image folder, which the folder button beside Folder changes.

The list shows each split's name and picture, with saved once its split image is in the folder.

With [Advanced Make Split Images](#other) on, the window shows more, for checking file names and editing presets:

- The list shows each split's file name under its name, colored by what each part of the name does, and what its image is made from. The file names use the profile's defaults for what the preset leaves out, and are numbered from 0, like Toufool's AutoSplit reads them.
- The folder is at the top right, with Browse....
- Edit, New, Export, Test and Save Selected are there, see below.

![Make Split Images with Advanced Make Split Images on: the splits with their colored file names and whether each is grabbed and saved on the left, the preset's edit, new, import and export buttons at the top, and the split image folder above the capture region on the right](docs/make-split-images-advanced.png)

### Choosing splits

Runners don't all split in the same places, so you can turn a preset's splits on or off for yourself. A preset can also have splits that start off, for things only some runners split on. A split that's off gets no split image, so AutoSplit-rs doesn't split there.

For a preset with splits to choose, a strip at the bottom of the split list says how many are off, and the list only shows the splits that are on.

- Choose Splits shows every split, with the ones that are off dimmed. Each split you can turn on or off has a checkbox on the right, and Space turns the selected split on or off. Done shows only the splits that are on again.
- Splits compared together, like two images for one split, share one checkbox between them. A dummy goes with the split after it. Hovering a checkbox tints every split it turns on or off, so you see which dummies go with it before you click.
- The start and reset images and the final split are always on, and say so.

![Make Split Images while choosing splits: a checkbox on the right of each split that can be turned off, Scrubs turned off and dimmed, the pointer over its checkbox tinting its two dummies above it, and Done in the strip under the list](docs/make-split-images-choose-splits.png)
- What you choose goes into the profile, for each preset, so save the profile to keep it. A split you didn't change follows the preset if the preset changes later.
- Split images keep their number when other splits are turned on or off, so the numbers in the folder can have gaps, like `03_` and then `05_`. Nothing is renamed, so a split turned back on only needs to be grabbed again.
- Turning off a split whose image is in the split image folder asks whether to delete that image, since AutoSplit-rs would still compare it. Keep Images is the default. A split that's off but still has its image says still compared while choosing, and the strip counts it in amber, like 1 split is off, 1 still compared. To delete its image later, turn it on and off again.

Your timer needs a segment for each split that's on, apart from dummies. After turning a split on or off, add or remove its segment in LiveSplit too, or the run splits on the wrong segments. The bottom line reminds you after each change.

### Making the images

- Grab saves the capture region for the selected split, with its mask, and selects the next split, skipping splits made from the preset's screenshot and splits that are off. The screenshot hotkey does the same while the window is open, so you can play through the category and press it at each split.
- On a [fade split](#fade-images), the button reads Grab* and saves the split image from the split's color instead of the capture, then selects the next split. It works without a capture device. The Capture Region is replaced by a note that the split needs no savestate or screen.
- Use Screenshots... uses screenshot files instead, like the ones Take Screenshot or [Record](#capture-region) saves. Pick one for the selected split, or several for the splits in order, skipping fade splits and splits that are off. Then press Save All, or with Advanced Make Split Images on, Save Selected for only the selected split. It's off while a fade split is selected. For a moment that lasts only a frame or two, record it with the Record screenshots hotkey and pick the right frame from the `recording_` folder, which is easier than timing a grab.
- With Advanced Make Split Images on, Test opens the selected split's saved image in the [Live Tester](#live-tester).
- Some presets come with screenshots for their splits, for consoles whose picture is the same for everyone, like ones with only a digital output. Those screenshots are of the console's own picture, so they only match a capture without color correction or cropping. When you pick one, and again when you pick the split image folder, the bottom line says how many splits have a screenshot and how many are left to grab. Save All writes the split images of the ones that do, and Save All is highlighted instead of Grab while one of them is selected. If a split image doesn't match your capture, select its split and grab it yourself, or use a screenshot of your own with Use Screenshots.... Yours is used instead of the preset's screenshot, and Use Preset's, beside Output Preview, goes back to the preset's. A screenshot that can't be read says so when its split is selected or saved. Grab that split instead.

Saving asks before replacing split images. The files it's about are in a list that Show N files, under the message, opens. AutoSplit reads every image in the split image folder as a split, so saving also asks about old images that would break your runs, and says so. Saving a single split, with Save Selected or a grab, asks about older images of the same split under other names, like after a threshold changed. Delete Old Images removes those, Keep Old Images keeps them. Save All asks about every PNG in the split image folder that isn't one of the preset's split images or a screenshot, like ones left from an older version of the preset that had other splits. Back Up, the default, moves them into a folder in the split image folder named for the date and time in UTC, like `backup_2026-11-26_143005_UTC`, where they aren't read as split images. Keep keeps them, and Delete removes them for good. If the preset has no reset or start image, the message names your own, since backing up or deleting them turns off resetting or starting by itself. Older images of a split that isn't saved, because it has no screenshot yet or its image couldn't be saved, stay where they are. Each split saved flashes green, with a check mark on its picture. The Output Preview shows the check mark too when the selected split is one of them. Screenshots that were in the split image folder move into its `base` folder, where they aren't read as split images.

The main window reads the split image folder again when Make Split Images closes. What you grabbed or picked is kept until AutoSplit-rs closes, so Save All can save it again into another folder.

### Output Preview

Until a split has an image, the Output Preview shows the capture with the split's mask, as Grab would save it. Click it, or the checkerboard button above it, to show what the mask removes as a checkerboard. A fade split shows its color where its mask keeps the screen, or everywhere without a mask.

![Make Split Images with a fade split selected: its color swatch in the split list, Grab* below the list, the Fade Split note in place of the Capture Region, and the Output Preview showing the color in the mask's shape](docs/make-split-images-fade.png)

### Generate Profile

Generate Profile... saves the current settings as a new profile named after the game and preset, like `tlozoot_no_wrong_warp.toml`, with the split image folder in it. Then it asks whether to load it. For a preset that compares several images for one split, the profile has [Compare images with the same number for one split](#several-images-for-one-split) turned on, which the folder needs. Until that setting is on, the bottom line says so, with a Turn It On button.

### Savestates

Some presets come with savestates for a practice tool on the console, like gz for Ocarina of Time (`.gzs` files). Each one loads the game on the exact frame its split's mask was made for. Load them in the order of the splits, grabbing each split after loading its savestate.

- Copy Savestates puts them on the clipboard, numbered like the split images, to paste where the practice tool loads them from, like its folder on the SD card. On Linux, AutoSplit-rs holds them on the clipboard itself, so paste them before closing it.
- Savestate Instructions shows what to do with savestates that need more than loading, in large text. The card of the split selected in Make Split Images is highlighted, so it follows along as you grab, and clicking a card selects its split.

![Savestate Instructions with the selected split's card highlighted](docs/savestate-instructions.png)

A preset with something that needs fixing shows what in the bottom line, with the split's name in red. Grab, saving and the other buttons wait until it's fixed. Fix It opens the preset in the editor.

## Editing presets

With [Advanced Make Split Images](#other) on, the pencil button next to the preset edits it, and the page button starts a new preset for the same game. With it off, Fix It is the only way in, when a preset has something to fix, and the window shows everything while editing. The window title shows which preset is being edited, with a `*` in front while it has unsaved changes.

![Make Split Images while editing a preset: the split list, the selected split's fields with Edges picked beside Type, its mask and screenshot, and the Exclusion image and Starts off checkboxes, and the Output Preview with its Mask, Live and grid buttons](docs/make-split-images-editing.png)

- The game is picked from a list of the games with presets, or typed after New game....
- The buttons below the list change the splits: + adds one, the two pages duplicate the selected one, - removes it, and the arrows move it. Adding puts the cursor in the new split's name.
- Library opens the split library: the ready-made splits for the preset's game.
  - The list on the left has their names. The search field above it narrows them by name and description. Down or Enter in the search field goes to the list.
  - The one you pick shows on the right: a screenshot its mask fits, its settings, what it's for, and the file name its split image gets, with `XX` for the number that comes from where you put it.
  - Insert Above and Insert Below put it around the selected split. While the pointer is over them, a line in the split list shows where. Enter in the list does the same as Insert Below. Insert Below selects the new split and Insert Above keeps the selected one, so either way the next one goes after the last one inserted.
  - You can also drag a split by the dots at the start of its row into the split list. The line follows the pointer, and the list scrolls when you drag near or past its top or bottom. Under Wayland, where windows don't know their place on the screen, only the buttons and keys work.
  - Splits compared together are never split up: a split goes before or after them.
  - Some ready-made splits take several images in a row, like a dummy for a boss's intro text and then its death. They're inserted together, a split for each image.
  - If the preset already has a split with the same name, its row shows where: that split's number, colored like in the split list's file names, or `reset` or `start` for a reset or start image.
  - A grayed-out name can't be inserted, like a fifth reset image. When you pick it, a red line above the buttons says why.
  - The window stays open. Saving the preset copies the masks of inserted splits into it, and shares their savestates and screenshots with the game's other presets.

  ![Split Library: the search field above the ready-made splits on the left, and EnterDeku picked on the right, its two images, DekuCSDummy and EnterDeku, each with a picture, settings and file name, above Insert Above and Insert Below](docs/split-library.png)

- Grabs and screenshots stay with their splits while you change them. Grab itself is hidden while editing, since a split's file name and mask aren't settled until the preset is saved.

Each split has:

| Field | What it is |
| --- | --- |
| Type | Split, Start Image or Reset Image. Start and reset images are named `start_auto_splitter` and `reset`, so their name can't be changed. A preset can have up to 4 of each. |
| Compare | L2 Norm, Histograms, pHash, SSIM and Edges compare the screen with a grab or screenshot, see Default Comparison Method in [Image Settings](#image-settings). A method other than L2 Norm goes in the file name as `^1^`, `^2^`, `^3^` or `^4^`. Fade waits for the screen to fade to a color, see [Fade images](#fade-images). |
| Name | The part of the file name after the number. It can't contain `reset` or `start_auto_splitter`, or the characters `#@{}()[]^~`, which file names use for settings. |
| Color, Fade ms | For a fade split: the color the screen fades to, as a hex code like `#000000`, and about how long the fade takes in milliseconds. |
| Mask | A PNG that's opaque where the screen is compared. A fade split doesn't need one, and Clear removes it. |
| Screenshot | A PNG of the split's screen, without transparent parts, that its split image is made from, so runners don't have to grab it. Only for consoles whose picture is the same for everyone. Without one, the split is grabbed. A fade split doesn't have one. |
| Threshold, Delay, Pause | Unticked, they use the profile's default and stay out of the file name. Changing a value ticks it. |
| Dummy, Split below threshold | The `{d}` and `{b}` flags. |
| Exclusion image | The `{x}` flag: it never splits, and while it matches, the splits compared together with it can't split. See [Exclusion images](#exclusion-images). Dummy, Split below threshold and Delay are grayed out for it. A fade split can't be one, so it's grayed out for fade splits. |
| Same split as the one above | Compares the split for the same split as the one above it, so either one matching splits. Up to 4 splits can be together. See [Several images for one split](#several-images-for-one-split). |
| Starts off | Off until a runner turns it on with Choose Splits, for a split only some runners split on, see [Choosing splits](#choosing-splits). Start and reset images and the final split are always on, and dummies and splits compared with the one above go with their split, so it's grayed out for them. |
| Savestate and instructions | For Copy Savestates and Savestate Instructions. A fade split doesn't have them, since its image comes from its color. |

Switching Compare to Fade ticks Threshold and sets it to 0.995, and switching back to a method gives the split its old threshold, color and fade time again.

![Make Split Images while editing a fade split: Fade picked beside Type, the Color field with its swatch and Fade ms, no mask so the whole screen is compared, the threshold at 0.999, Exclusion image grayed out, and the Output Preview, all black](docs/make-split-images-fade-editing.png)

While editing a fade split, the Output Preview shows the part of the live capture that the fade is compared against, so you can see what the mask removes. The capture isn't used as the split's image, like a grab is for other splits. A fade split's image is always made from its color.

The Output Preview has two more buttons while editing:

| Mask | Live | Shows |
| --- | --- | --- |
| On | On | The live capture with the mask |
| Off | On | The live capture as it is |
| On | Off | The split's grab or screenshot with the mask, or the mask itself when it has neither |
| Off | Off | The split's grab or screenshot as it is |

A split without a mask yet shows the live capture as it is, so you can see the screen while making one.

### Problems and saving

Splits with something to fix have a red name. The bottom line shows the first problem and how many more there are. Click it, or press F8, to go to the next split with a problem. Hover over it, or the red `!` beside it, to see them all.

- Save saves the preset and ends editing. Masks picked from elsewhere are copied into the preset. Savestates and screenshots are kept once for all of the game's presets and its split library: one that's the same as one they have already is used instead of a copy. Files nothing uses anymore are deleted. A preset from an older version that kept its own savestates and screenshots can be saved without changes, which shares them.
- Save as New saves the changes as another preset and leaves the old one as it was. If the game already has a preset with that name, the new one is called `Name (2)`.
- Cancel, closing the window or quitting asks before throwing changes away.
- Delete Preset asks, then deletes the preset with its masks, and its savestates and screenshots unless another preset or the split library uses them, and ends editing. The split images you made with it stay in your split image folder. A preset that was never saved has nothing to delete yet.

## Sharing presets

The buttons next to the preset share presets as `.zip` files.

- Export (the arrow up), with [Advanced Make Split Images](#other) on, saves the shown preset as a `.zip` file, named like `tlozoot_no_wrong_warp.zip`, with its masks, savestates and screenshots. Send that file to share the preset.
- Import (the arrow down) adds the preset in a `.zip` file someone sent and shows it. If the game already has a preset with the same name, Import asks whether to replace that preset or keep both. Keeping both names the new one `Name (2)`.

Import checks the file before it adds anything. It refuses a file whose preset uses a mask, savestate or screenshot that isn't in it, a mask or screenshot that isn't a PNG image, a screenshot with transparent parts, or a setting it doesn't know, which a preset from a newer version of AutoSplit-rs can have.

## Live Tester

File > Live Tester compares a split image with the capture region, without starting a run, to check an image before you rely on it. It can also compare the images of a [grouped split](#several-images-for-one-split) together, see [Testing a group](#testing-a-group).

![The Live Tester as a split's screen comes up: the similarity climbs past the threshold, Highest gets its green dot, and the frames where it would split appear on the right](docs/live-tester.gif)

- It opens the split image folder's first image. Open Image... picks another one from any folder, and `<` and `>` beside it open the previous and next image in that folder.
- The image reloads by itself when its file changes, like when Make Split Images saves it again. Reload does it by hand.
- The file name is colored by what each part does. Hover over a part to see what it does. Ignored values are orange and listed below.
- The main window can't be used while the tester is open, apart from Settings and Help. The tester can't open during a run, and while it's open the main window compares nothing and a start from the timer is ignored. When it closes, the main window looks for the start image again.

Live, Highest and Threshold work like in the similarity viewer. The bar under Live fills up to the similarity, and its green end is the threshold. A match is often a single frame, so an orange mark shows the highest similarity, and Highest keeps a green dot once it reached the threshold, until you press Start Over.

The right side keeps the frames that would have made the image act in a run:

- A plain image keeps the first frame that reaches the threshold.
- With a delay, it also keeps the frame when the delay is over, which is when the split happens.
- With `{b}`, it keeps the frame that reached the threshold, the frame that dropped back below it, and the frame after the delay if there is one.
- A dummy image (`{d}`) acts right away, without its delay.
- A reset image keeps the frame that reached the threshold.
- A [fade image](#fade-images) keeps the frame where the fade reached the threshold. The line next to Start Over says when the screen reached the threshold without fading there, like after a cut, so you can tell a cut from a missed fade. Under Highest and Threshold, it shows the noise it left out of the live frame, see [Fade images](#fade-images).

`<` and `>` above the frames go through them. Start Over clears them and Highest.

### Testing a group

Test Its Group, beside the file name, compares the image together with the other images of its split, like a run does with [Compare images with the same number for one split](#several-images-for-one-split) on. Its group is the images in its folder with its number, like `01_boss_left.png` and `01_boss_right.png`, or all start images or all reset images. It's off for an image without others, or with more than 4, which a run couldn't compare. Turning it on or off starts over, like Start Over, so the kept frames and Highest are cleared.

- The split image becomes a 2x2 grid of the group's images, and Live, Highest and Threshold become a row for each, like the main window's similarity viewer. They're numbered in the order they're compared.
- Like in a run, the first image that matches acts, and the others stop with it. So when the wrong image matches early, you see it act instead of the right one. Start Over waits for a match again.
- The kept frames say which image they're of, like Image 2, Split: 0.962. A `{b}` image that reached its threshold keeps its frame, and another image can still act before it drops back below.
- An [exclusion image](#exclusion-images) never acts, and its row is named Exclusion. When an image matches while an exclusion image is at its threshold, the line next to Start Over says which one blocked it. Opened alone, an exclusion image says whether it would block on the live frame.
- When another image of the group can't be loaded, like a fully transparent one, nothing is tested and the message names that image. Turn off Test Its Group to test the opened image alone.
- It stays on for the next image that has a group. The images reload when any of their files changes, or when an image joins or leaves the group, like when Make Split Images saves one under a new name.
- The cards above the pictures are about the opened image, and the one for what it does says its number, like image 2. Values ignored in any of the images' names are listed, each after its file name.
- The meter and a fade image's noise aren't shown for a group. Turn Test Its Group off to see them for the opened image.

## Settings

File > Settings has four tabs.

### Capture Settings

| Setting | What it does |
| --- | --- |
| Comparison FPS Limit | How often the capture is compared, 20 to 240 times a second. Set it near the game's frame rate. More only costs CPU. |
| Live Capture Region | Shows the Capture Region live. Turn it off once the region is right to save a little CPU. |
| Show Pause Timer | Shows the seconds left of a pause or a split delay next to Current Image. |
| Capture device | The device to capture from, found by name, so it keeps working when other devices come and go. Refresh lists the devices again. A profile without one gets OBS Virtual Camera when it's there. |
| Screenshots folder | Where Take Screenshot and the Screenshot on options save. Open screenshots on capture, off by default, opens each one. |
| Screenshot on Start, Split, Reset, Skip, Undo, Pause | Takes a screenshot when that happens, to check later what split. |
| Screenshot on Dummy, {b} threshold, Delay timing | Not in AutoSplit. Takes a screenshot when a dummy image acts, when a `{b}` image reaches its threshold, or when an image matches and its delay starts. They apply to start and split images, and with a recorded run played into the capture device they save every frame that mattered. |

### Image Settings

The defaults for split images whose file names don't set their own.

![The Image Settings tab with the default comparison method, threshold, delay and pause, the Fade Color Tolerance, the fade noise checkbox, the checkboxes below them, and the Manual button](docs/settings-image.png)

| Setting | What it does |
| --- | --- |
| Default Comparison Method | L2 Norm compares every pixel, fast and fine for most images. Histograms compares the colors wherever they are, for a moving or rotating target, and is good for masked images. pHash compares the overall shape. With masked images, the transparent part is black in both images, so other screens score higher too. Check the threshold against them. SSIM compares the pattern of light and dark around each pixel, in gray. With masked images, it only uses the visible pixels. A matching screen scores lower than with L2 Norm, so set the threshold lower, and check it against the screens around it with the [Live Tester](#live-tester). Edges compares where the edges are and which way they face, in gray, and not how bright or what color they are. A feed whose black level, contrast, gamma or colors are off still matches, and so can one image for a place whose lighting changes with the time of day. Matching screens usually score above 0.95 and other screens near 0. An image or capture without edges, like a flat color, scores 0, so mask a mostly flat screen down to what's drawn on it. |
| Default Similarity Threshold | The similarity an image has to reach to split. |
| Default Delay Time | How long to wait after a match before splitting, in milliseconds. |
| Default Pause Time | How long to stop comparing after a split, in seconds. It keeps two similar images in a row from splitting at once. |
| Fade Color Tolerance | How far off, in levels out of 255, each color channel of the screen can be from a [fade image](#fade-images)'s color and still count as that color. 15 by default. Raise it if a capture shows the color a little off. |
| Leave capture noise out of fade images | [Fade images](#fade-images) tell the capture's noise apart from the scene and leave it out of their similarity, so a noisy capture still reaches the threshold. On by default. Turn it off if a fade splits a frame early. |
| Loop Last Split Image to First Split Image | After the last image splits, start over with the first. |
| Start also Resets | When the start image matches, reset the timer first, then start it. |
| Enable auto reset image | Use the reset image. The toggle auto reset image hotkey turns it on and off. |
| Compare images with the same number for one split | See [Several images for one split](#several-images-for-one-split). |
| Show a split's images in a 2x2 grid | Shows a split's images side by side in the current image area. |

### Hotkeys

The split, reset, undo, skip and pause hotkeys must match your timer's, with global hotkeys turned on in the timer. AutoSplit-rs presses them and also listens for them, so pressing the split hotkey yourself starts a run and reset stops it. The pause hotkey is only pressed for images with the `{p}` flag. The screenshot hotkey takes a screenshot, or grabs the selected split while Make Split Images is open. The toggle auto reset image hotkey turns the reset image on and off. The record screenshots hotkey starts and stops [recording screenshots](#capture-region), also while Make Split Images is open.

![The Hotkeys tab with a row for each hotkey, from Start / Split to Record screenshots, each with its Set Hotkey button](docs/settings-hotkey.png)

- Click Set Hotkey and press the key, with any modifiers. Escape clears it, and clicking Set Hotkey again cancels.
- Or type a name in the field and press Enter, like `num 1`, `ctrl+shift+f5`, `page up` or `plus`.
- A key can only be used once. Setting it for one action clears it from another.
- Keypad keys are `num 0` to `num 9`, `decimal`, `plus`, `-`, `*` and `/`, whether Num Lock is on or not. Shift+1 is `shift+1`.
- On Linux and macOS, names follow a US keyboard, so with another layout a key can show under its US name, like `y` for the key labelled Z on a German keyboard. It still listens for the key you pressed.
- On macOS, the menu bar is empty while Set Hotkey waits for a key, so keys with Cmd, like Cmd+Q, can be set.

With LiveSplit or LiveSplit One controlling the timer, only the screenshot, toggle auto reset image and record screenshots hotkeys are used.

### Other

| Setting | What it does |
| --- | --- |
| Timer | Any timer (hotkeys), LiveSplit One (WebSocket), or Molok (POSIX signals, Linux only). See [Timers](#timers). |
| LiveSplit One port | The port LiveSplit One connects to, 16835 by default. A typed port is used once you press Enter or leave the box. |
| Advanced Make Split Images | Off by default. Shows the split image file names, what each image is made from, and the Edit, New, Export, Test and Save Selected buttons in [Make Split Images](#make-split-images). Off, it shows only what making split images needs. |

![The Other tab with the timer connection, the LiveSplit One port and Advanced Make Split Images](docs/settings-other.png)

## Split image file names

A split image's file name can set its own values, which override the defaults from Image Settings.

| Setting | Written as | Example |
| --- | --- | --- |
| Similarity threshold | between parentheses | `(0.95)` |
| Pause after the split, in seconds | between square brackets | `[10]` |
| Delay before splitting, in milliseconds | between hash signs | `#3500#` |
| Times to split on this image in a row | between at signs | `@3@` |
| Comparison method: 0 L2 Norm, 1 Histograms, 2 pHash, 3 SSIM, 4 Edges | between carets | `^1^` |
| Flags | between curly brackets | `{db}` |
| Fade time, in milliseconds, for a fade image | between tildes | `~1000~` |

Flags, several of which can go in one pair of brackets:

- `{d}`: dummy split. When it matches, AutoSplit-rs moves on to the next image without splitting.
- `{b}`: split when the similarity drops below the threshold, after it went above it.
- `{p}`: press the pause hotkey instead of the split hotkey.
- `{f}`: a [fade image](#fade-images), which splits when the screen fades to its color.
- `{x}`: an [exclusion image](#exclusion-images), which never acts, and keeps the other images of its split from acting while it matches. Other flags with it are ignored.

Examples:

- `01_Boss_(0.9)_[10].png`: threshold 0.9, then stop comparing for 10 seconds.
- `02_Boss_(0.9)_[10]_{d}.png`: the same, as a dummy split.
- `03_Door_(0.85)_[20]_#3500#.png`: threshold 0.85, splits 3.5 seconds after matching, then pauses 20 seconds.
- `04_Text_(0.9)_[10]_#3500#_@3@_{b}.png`: also splits 3 times in a row, each time when the similarity drops below 0.9.
- `05_Credits_(0.995)_~1000~_{f}.png`: splits when the screen fades to the image's color over about a second.

Values need their closing character, so `(0.9` sets nothing.

### Start image

An image with `start_auto_splitter` in its name, as a whole word, starts the timer when it matches, before the run. Its pause time is the wait before comparing the first split image, and its delay is the wait before starting the timer. After changing it, press Reload Split Images.

### Reset image

An image with `reset` in its name, as a whole word, resets the timer when it matches during the run. `preset_menu.png` is a normal split image. Its pause time is how long after the start it waits before looking, like `reset_(0.95)_[10].png`.

### Masked images

When only part of the screen is always the same, like text over a changing background, make the rest transparent. Only the parts that aren't transparent are compared. Make Split Images does this with a preset's masks. By hand, take a screenshot and erase the rest in an editor like paint.net or GIMP. L2 Norm, Histograms, SSIM and Edges work best for these. Edges only compares a pixel when the 8 pixels around it are visible too, so leave a pixel or two around what the mask shows. pHash works too, but the transparent part is black in both images, so other screens score higher. Check its threshold against them.

![A screenshot before and after masking: the full picture, then only the small part that tells the split apart, with the rest transparent](docs/masked-image.png)

### Several images for one split

Some splits look different from run to run, like a boss that dies in one of two rooms. With Compare images with the same number for one split turned on, up to 4 images with the same number are compared for one split, and the first that matches splits:

- `01_boss_left.png` and `01_boss_right_(0.85).png`: split 1 matches either room.
- `02_door.png`: split 2.

- Every split image needs a number at the start, or the folder won't load. `1_a.png` and `01_b.png` are the same split.
- Each image keeps its own threshold, comparison method and `{b}` flag. The image that matched decides the delay, pause and `{d}` or `{p}` flag.
- The images of a split need the same loop count.
- A folder can also have up to 4 start images and up to 4 reset images, like `reset.png` and `reset_2.png`. Without the setting, a folder with more than one is refused.
- The similarity viewer gets a row for each image. With Show a split's images in a 2x2 grid, the current image area shows them all.

### Exclusion images

An exclusion image keeps a split from happening while it matches. Use one when the split's screen looks like other screens except for one part, like a map where an icon shows everywhere but at the split. Give it the `{x}` flag and the number of the split it's for:

- `03_map_(0.9)_^4^.png`: split 3, on the map.
- `03_icon_(0.45)_^4^_{x}.png`: no split while the icon is on the map.

- It needs Compare images with the same number for one split turned on, and an image of its split without `{x}`, or the folder won't load. It counts toward the split's 4 images.
- On each frame, the split's images only act when no exclusion image is at its threshold. A `{b}` image that drops below on a blocked frame splits on the next frame that isn't blocked, if it's still below. A fade image only catches a fade once, so a blocked fade is missed. Only the frame an image matches on counts: once its delay has started, an exclusion image can't stop the split.
- It never splits, so its delay, loops and other flags don't matter.
- Start and reset images can have them too, like `reset_2_{x}.png`. All start images are compared together, and so are all reset images, so an exclusion one blocks the others of its kind. Like on a split, it needs grouping turned on and at least one image of its kind without `{x}`. A reset exclusion image isn't compared during its pause time, so it doesn't block then.
- Its row in the similarity viewer is named Exclusion.

## Fade images

A fade image splits when the screen fades to a color, like the fade to black or white when you enter a loading zone. It splits on the frame the fade ends, and it doesn't split when the screen cuts to the color at once, like on a console reset, or when a scene is just dark.

Make Split Images makes them from a preset's fade splits, with Grab*. By hand, give the image the `{f}` flag:

- The image is one color wherever it isn't transparent, like a 1x1 PNG of the color. A screenshot of the faded screen rarely is, since captures are a little noisy, so it won't load.
- Make the parts that don't fade transparent, like a [masked image](#masked-images). Only the rest has to reach the color.
- `~ms~` says about how long the fade takes, 1000 ms without it. It can be 150 to 10000 ms, and fades up to twice as long still count. Time the fade from when the screen starts to change until it's fully the color.
- Use the game's own color, not what your capture shows. Fade Color Tolerance in [Image Settings](#image-settings) lets each of red, green and blue be up to 15 levels off by default, for captures whose colors are a little off.
- Fade images always compare by color, so `^N^` and the comparison method are ignored for them.
- At least 3 comparisons have to fall within the fade, so a short fade with a low Comparison FPS Limit warns when the folder loads.

The similarity is how close the screen is to the color, counting how even it is, so a dark scene with something lit in it stays below the threshold. Use a high threshold, 0.995 is a good start, so it splits on the first frame that's fully the color and not the one before. Noise from the capture, like an analog one's or a black with gray specks, doesn't count against the similarity, so the faded screen still reaches the threshold without lowering it. Each frame's noise is told apart from what's left of the scene by how it differs between nearby pixels, so there's nothing to set up. A game's film grain or dithering counts as noise too. If a fade splits a frame early, try turning off Leave capture noise out of fade images in [Image Settings](#image-settings): fine detail still showing just before the fade ends can count as noise. The [Live Tester](#live-tester) shows how many levels of noise each frame left out of red, green and blue, under the highest similarity and the threshold. During a scene it shows 2+, the most it leaves out, since a scene has more than noise. On the faded screen it drops to the capture's noise, about 0 to 2. If a channel still shows 2+ on the frame just before the fade ends, fine detail is being left out as noise, and that frame can split early.

If something stays on screen through the fade, like an area name or a lighter part at the top, mask it out.

With `{b}`, a fade image splits when the color goes away after the fade, like when the next area shows. A fade image also works as a start or reset image.

![The Live Tester with a fade image: the method cell shows the color, fade time and tolerance, and the frame where the fade reached the threshold is kept on the right](docs/live-tester-fade.gif)

## Profiles

A profile (`.toml`) holds all the settings, including the capture region. File > Save Profile, Save Profile As and Load Profile save and open them. If there's exactly one `.toml` file next to the program, it's loaded at start. Profiles from Toufool's AutoSplit load as they are, and profiles saved here load there. Closing with unsaved changes asks whether to save them.

### Making a profile by hand

Keys you leave out get the settings window's defaults.

```toml
split_hotkey = "num 1"
reset_hotkey = "num 3"
undo_split_hotkey = "num 8"
skip_split_hotkey = "num 2"
capture_method = "VIDEO_CAPTURE_DEVICE"
capture_device_name = "OBS Virtual Camera"  # as `autosplit devices` shows it
split_image_directory = "/Users/me/Splits/OoT Any%"  # on Windows, use / or 'single quotes'
default_similarity_threshold = 0.95
timer_connection = "livesplit_one"  # optional, see Timers
group_split_images = true  # optional, see Several images for one split
split_image_grid = true  # optional, shows those images in a 2x2 grid
fade_color_tolerance = 20  # optional, see Fade images
fade_ignore_noise = false  # optional, on when left out, see Fade images

[capture_region]  # in pixels of the device's frames; `autosplit grab` shows their size
x = 0
y = 0
width = 1920
height = 1080
```

Keys after `[capture_region]` belong to it, so put new ones above it. The four hotkeys aren't needed with `timer_connection = "livesplit_one"` or `"molok"`. Relative folders are read from the profile's folder.

### Moving a profile to another computer

A profile works on another computer with the same capture hardware and console.

- Change the split image folder to where the images are now.
- Device names can differ between systems, so pick the device again in Settings.
- If the device's frames have another size there, change the capture region to match.

## Timers

### LiveSplit (Windows)

LiveSplit controls AutoSplit-rs through its AutoSplit Integration component, like it does Toufool's AutoSplit. Get `LiveSplit.AutoSplitIntegration.dll` from the component's [releases](https://github.com/Toufool/LiveSplit.AutoSplitIntegration/releases/latest) and put it in LiveSplit's `Components` folder. Then add AutoSplit Integration to your layout, and in its settings choose `AutoSplit.exe` and your profile.

![LiveSplit's Layout Settings with the AutoSplit Integration component, AutoSplit.exe and a profile picked](docs/livesplit-integration.png)

LiveSplit starts AutoSplit-rs with your layout and tells it when the timer starts, splits, skips, undoes and resets. The window title says "(externally controlled)". If the component already runs Toufool's AutoSplit, point it at `AutoSplit.exe` instead and keep your profile.

### LiveSplit One

AutoSplit-rs controls LiveSplit One, the web version or the desktop app, without hotkeys. Choose LiveSplit One (WebSocket) in Settings > Other. Then choose Connect to Server in LiveSplit One's menu and enter `ws://localhost:16835`, or the port you set.

![LiveSplit One's Connect to Server dialog with ws://localhost:16835 entered](docs/livesplit-one-connect.png)

- AutoSplit-rs sends starts, splits, resets and pauses. Resets save the attempt without asking.
- Starting, splitting, skipping, undoing and resetting in LiveSplit One moves AutoSplit-rs along too.
- Start AutoSplit-rs first. LiveSplit One doesn't reconnect by itself, so after restarting AutoSplit-rs or changing the port, choose Connect to Server again.
- LiveSplit One must run on the same computer, and only one can be connected.
- If the browser refuses to connect, use Chrome, Edge or Firefox, or the desktop app. Chrome and Edge may ask whether one.livesplit.org may access devices on your network: allow it.

Toufool's AutoSplit ignores these settings, so the profile keeps working there.

### Molok (Linux)

Molok is a Linux timer controlled with signals. Choose Molok (POSIX signals) in Settings > Other, and AutoSplit-rs signals every running process named `molok`:

| Command | Signal |
| --- | --- |
| Start and split | `SIGRTMIN+0` |
| Skip split | `SIGRTMIN+1` |
| Undo split | `SIGRTMIN+2` |
| Reset | `SIGRTMIN+3` |
| Pause (images with the `{p}` flag) | `SIGRTMIN+4` |

- Molok doesn't report back. When you split, reset or undo in Molok, AutoSplit-rs only follows if you used the same keys as its hotkeys.
- Start the run with the start image, Start Auto Splitter or the split hotkey. Start Auto Splitter alone doesn't start Molok.
- Molok must run as your user.
- With Start also Resets, the start signal comes 5 milliseconds after the reset, so Molok handles them in that order.

### Any other timer

AutoSplit-rs presses the profile's hotkeys, and the timer listens for them as global hotkeys. Set the same keys in both, see [Hotkeys](#hotkeys).

## Keyboard shortcuts

On macOS, use Cmd where this says Ctrl, and Option for Alt.

| Shortcut | Where | What it does |
| --- | --- | --- |
| Ctrl+, | Main window, Settings, Live Tester, Make Split Images | Settings |
| Ctrl+T | Main window, Settings | Live Tester |
| Ctrl+M (Cmd+Shift+M on macOS) | Main window, Settings | Make Split Images |
| Ctrl+S, Ctrl+Shift+S | Main window, Settings | Save Profile, Save Profile As |
| Ctrl+O | Main window, Settings | Load Profile |
| F1 (Cmd+? on macOS) | Main window, Settings, Live Tester, Make Split Images | View Help |
| Escape | Settings, tool windows, small windows | Close the window, or cancel editing a preset |
| Arrow keys | Region boxes | Change the number by 1 |
| Space | Choose Splits | Turn the selected split on or off |
| Ctrl+S | Editing a preset | Save, or list what to fix first |
| F8 | Editing a preset | Go to the next split with a problem |
| Alt+Up, Alt+Down | Editing a preset | Move the selected split |
| Ctrl+Z | Editing a preset | Bring back removed splits, until something else changes |
| Cmd+M, Cmd+W | Every window, macOS | Minimize, close |

On macOS, Help > About is called Licenses and Links, since the app menu has its own About.

## Permissions

### Linux

- Listening for hotkeys needs to read the keyboards: `sudo usermod -a -G input $USER`, then log out and back in. Any program you run can then read your keystrokes.
- Pressing hotkeys needs `/dev/uinput`: `echo 'KERNEL=="uinput", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/50-uinput.rules`, then restart. If `/dev/uinput` doesn't exist, load it with `sudo modprobe uinput`, and keep it after restarts with `echo uinput | sudo tee /etc/modules-load.d/uinput.conf`. Under WSL, key presses can't be sent.
- Capture devices need the `video` group, which desktop users usually have.
- Without these, AutoSplit-rs still runs and says what's missing. LiveSplit One and Molok need neither hotkey permission, apart from the `input` group for a screenshot or toggle auto reset image hotkey.

### macOS

AutoSplit-rs is a plain program, not an app, so macOS gives permissions to the app that starts it: Terminal when you double-click it, or the terminal app you start it from, like iTerm. AutoSplit-rs itself can't be added to these lists.

- Camera, for capture devices: macOS asks the first time. Click Allow.
- Input Monitoring, for listening to hotkeys, and Accessibility, for pressing them: in System Settings > Privacy & Security, turn on Terminal under both. If it isn't listed, add it with the + button from Applications > Utilities. With LiveSplit One, only a screenshot, toggle auto reset image or record screenshots hotkey needs a permission, and only Input Monitoring.
- Then quit Terminal and start AutoSplit-rs again. Permissions only apply after a restart.
- Every program you start from that terminal app gets the same permissions.

## Linux

- The window works under X11 and Wayland. Wayland doesn't let a program place its windows or keep them on top, so tool windows open where the desktop puts them, and message boxes are drawn inside the windows they block. For X11's behavior, start it through XWayland with `WAYLAND_DISPLAY= ./autosplit`.
- The window needs fontconfig and xkbcommon, and under X11 libxkbcommon-x11 (`libxkbcommon-x11-0` on Debian and Ubuntu). Most desktops have them.
- File pickers use xdg-desktop-portal, which desktops usually have, or zenity. Without either, Browse... says so. When AutoSplit-rs can't start, it says why in the terminal, or otherwise in a zenity box.
- OBS Virtual Camera needs the v4l2loopback kernel module, see [TUTORIAL.md](TUTORIAL.md#virtual-camera-on-linux). Once OBS has loaded it, OBS Virtual Camera is listed even while it's stopped, until you restart the computer. After a restart, start the Virtual Camera before opening Settings, or press Refresh after starting it.
- `./install-desktop-entry.sh` in the unzipped folder adds AutoSplit-rs to the desktop's app menu, with its icon. Run it again after moving the folder, and `./install-desktop-entry.sh --remove` takes it out.

## Command line

Everything also works without the window. Type `.\autosplit` on Windows and `./autosplit` on macOS and Linux, and put paths with spaces in "quotes".

```sh
# List capture devices
autosplit devices

# Save a frame from a capture device, or with --profile only the part that gets compared
autosplit grab --device "OBS Virtual Camera" frame.png [--profile settings.toml]

# Split
autosplit run settings.toml [--split-dir folder]

# Check a profile's split image folder and show how each image is read
autosplit check settings.toml [--split-dir folder]

# Similarity of a split image against a captured frame, with every method
autosplit compare "split_(0.95).png" frame.png [--profile settings.toml]

# The same for each frame in a folder of PNG frames, as CSV with a column per method,
# and for a fade image a fade column with its similarity to the color
autosplit compare "split_(0.95).png" frames/ --fps 60 [--profile settings.toml] > similarity.csv

# Run the split logic over a recorded run, as fast as it can, timed like the recording.
# A video needs ffmpeg and ffprobe on PATH, plays at its own frame rate and is cropped to the
# profile's capture region. A folder of PNG frames is used whole, at --fps (60 by default).
# --region X,Y,WIDTH,HEIGHT crops either one there instead, and --from starts that many seconds
# in, with times still counted from the recording's start. With --screenshots, save the frames
# the profile's Screenshot on settings would in its screenshots folder, which has to be set,
# named like 0496.970s_frame029818_split.png
autosplit replay settings.toml run.mp4 [--from 200] [--split-dir folder] [--region 0,0,1920,1080] [--auto-controlled] [--screenshots]
autosplit replay settings.toml frames/ --fps 60 [--split-dir folder] [--auto-controlled] [--screenshots]

# Time comparisons
autosplit bench [split images...] --capture 1920x1080
```

`run` prints what happens, with the current split image and its similarity on the last line. Press Ctrl+C to stop. Without a capture device, it shows `NO DEVICE` and looks for the device every 2 seconds.

On Windows, `AutoSplit.exe` is a windowed program, so terminals don't wait for it to finish and the prompt comes back before its output. To make the terminal wait, use `start /wait .\autosplit ...` in Command Prompt, or add `| Out-Host` to the end of the command in PowerShell.
