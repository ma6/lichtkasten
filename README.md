# Lichtkasten

![](src-tauri/icons/128x128.png)

View, sort and lightly edit the photos in any folder, right where they are.

Lichtkasten is a fast image viewer for the photos you keep in folders. Open
any folder and browse it as a grid of thumbnails or one photo at a time, rate
photos with stars, add tags, collect them in virtual albums, make simple
edits, export copies and show a slideshow. It is made for people who take
and collect photos as a hobby, not as a professional tool: sensible defaults,
one click for the usual things and no jargon.

Your files stay where they are. There is no library: Lichtkasten never
copies or moves photos into a folder of its own, and it never changes an
original. If you like, it sorts new photos from a memory card into a folder
you choose, by date (see [Sort in photos](#sort-in-photos)). Ratings, tags and edits are kept in small files
next to your photos, so they come along when you move or copy the folder.

Lichtkasten deliberately has no cloud, sync or account and does not upload
anything; it hands photos to other apps through the clipboard and the share
menu of macOS. The one exception is your own Nextcloud, if you want share
links from it. It is not a RAW developer for professionals and does not open
the Apple Photos library.

## Status

Version 0.7.0 is out. What comes next is in the
[issues](https://github.com/ma6/lichtkasten/issues).

## Requirements

- A Mac with Apple Silicon (M1 or newer)
- macOS 13 Ventura or newer

Windows, Linux and Intel Macs are planned.

## Install

**With [Homebrew](https://brew.sh):**

```sh
brew install --cask ma6/tap/lichtkasten
```

Lichtkasten updates itself (see [Updates](#updates)), so `brew upgrade` leaves
it alone; `brew upgrade --cask --greedy lichtkasten` updates it through Homebrew
instead. `brew uninstall --zap --cask lichtkasten` also removes its settings and
data.

Lichtkasten is not notarised by Apple. So that macOS does not block it after
every install and update, the cask removes the quarantine flag from
`Lichtkasten.app`, and Lichtkasten opens without asking. Homebrew shows this note
when installing.

**Or by hand:**

1. Download `Lichtkasten_<version>_aarch64.dmg` from
   [Releases](https://github.com/ma6/lichtkasten/releases/latest), or
   [build it yourself](#build-from-source).
2. Open the `.dmg` and drag Lichtkasten into your Applications folder.

**First start without Homebrew:** Lichtkasten is not notarised by Apple, so
macOS blocks it the first time you open it, also after an update. Click
**Done** in the warning, then open **System Settings → Privacy & Security**,
scroll down and click **Open Anyway** next to Lichtkasten. Confirm with your
password.

### Updates

Lichtkasten checks GitHub for a new version at launch, downloads it in the
background, checks its signature and installs it when you quit. A note at the
bottom of the sidebar says so; **Restart Now** installs it right away.
**What’s New** opens the release notes.

**Settings → Updates** has a switch for installing automatically, one for the
check at launch, and **Check Now**. With automatic installing off, the note
offers **Install** instead.
While Lichtkasten keeps sorting in with the window closed, it installs a
downloaded version shortly after you close the window.
Lichtkasten must be in a folder you may write to, such as Applications; if it
runs straight from the `.dmg`, drag it to Applications first.

## Getting started

### Open a folder

Choose **File → Open Folder…** (⌘O) or click **Open Folder…** on the start
screen, and pick any folder: on your Mac, an external disk, a memory card or
a network drive. Lichtkasten shows the photos and videos in it right where
they are. Opening a folder never imports, copies or moves anything.

You can also open a folder, photo or video from the Finder: right-click it
and choose **Open With → Lichtkasten**, or drag it onto the Lichtkasten
window or its icon in the Dock. A single photo opens its folder with the photo highlighted.
Photos dropped on the tray or on an album in the sidebar go in there
instead of being opened.
The Finder has no **Open With** for folders; right-click a folder and choose
**Quick Actions → Open in Lichtkasten** (or **Services → Open in
Lichtkasten**, depending on your macOS version) instead.
Lichtkasten never makes itself the default app for photos or folders.

**From the terminal:**

```sh
lichtkasten ~/Pictures/Holiday    # a folder
lichtkasten .                     # the current folder
lichtkasten IMG_0042.heic         # a photo in its folder
```

Homebrew installs the `lichtkasten` command. Without Homebrew, add it once
(asks for your password):

```sh
sudo ln -s /Applications/Lichtkasten.app/Contents/Resources/bin/lichtkasten /usr/local/bin/lichtkasten
```

`open -a Lichtkasten <folder>` works too.

The sidebar lists your **Saved Folders** and the folders you opened
recently (**Recent**), each with its subfolders as a folder tree. Click a
folder, or move with ↑ and ↓, to see its photos; → and ← expand and
collapse it. Next to each folder is the number of photos and videos in it.
Hidden folders, app packages and libraries such as a Photos library are left
out.

To keep a folder in the sidebar for good, choose **File → Save Folder**, or
right-click it in the sidebar (or press ⇧F10) and choose **Save Folder**.
Drag saved folders into the order you like, or use **Move Up** and **Move
Down** in the same menu. A saved folder on a disk that is not plugged in
stays in the list as “not available” until the disk is back. **Show in
Finder** is in that menu too.

Lichtkasten keeps up with the Finder: photos you copy into a folder,
rename or delete there appear and disappear in the grid and the sidebar
within a second, and an edited photo gets a fresh thumbnail. It watches
your photo folders and saved folders (with their subfolders) and the folder
you are looking at; nothing else.

A recent folder on a disk that is not plugged in is hidden until the disk is
back; the Trash is never listed. Recent folders are also under **File → Open Recent**. **Clear Menu** empties the list, **Remove from List** in the
sidebar removes one folder; the folders themselves stay untouched.

The first time you open a folder on your desktop, in Documents, Downloads or
Pictures (Pictures also when Lichtkasten first reads your photo folders),
on an external disk or on a network drive, macOS asks whether Lichtkasten may
access it. If you declined, Lichtkasten says so and opens **System Settings
→ Privacy & Security → Files and Folders**, where you can allow it.

Lichtkasten reads JPEG, PNG, HEIC, TIFF, GIF, WebP and BMP, the RAW formats
macOS knows, and MOV, MP4 and M4V videos.

### Browse the photos

The photos and videos of a folder appear as a grid of thumbnails, sorted by
name (IMG_2 before IMG_10) unless you choose another order. The slider above the grid (or ⌘+ and ⌘−) makes them larger or
smaller; Lichtkasten remembers the size. Click a photo to select it, or move
with the arrow keys, Page Up, Page Down, Home and End. Videos have a small
play sign.

To select several photos, ⌘-click to add or remove one, ⇧-click to select
everything from the last photo you clicked to this one, or hold ⇧ while
moving with the arrow keys. **Edit → Select All** (⌘A) selects the whole
folder; clicking an empty spot in the grid clears the selection.

To get rid of photos, select them and choose **File → Move to Trash** (⌘⌫).
They go to the Trash together with their sidecar files, never straight into
oblivion; **Edit → Undo** (⌘Z) or **Undo** in the notice brings them all
back at once.
Network drives without a Trash keep their photos: delete them in the Finder
if you really want them gone.

### Rename and move

**File → Rename…** (also in the right-click menu) puts the name of the
selected photo in a field under its thumbnail. Type the new name and press
Return; Esc keeps the old one. The extension stays as it is.

**File → Move To…** asks for a folder and moves the selected photos there.
You can also drag photos from the grid onto a folder in the sidebar; hold
⌥ (Option) while you let go to copy them there instead, stars and tags
included. The label at the pointer says what will happen. Hold the photos
over a closed folder for a moment and it opens; near the top or bottom
edge the sidebar scrolls. Esc cancels the drag. Lichtkasten never overwrites a file: if the name is taken, the photo
stays where it is and you are told why. Sidecar files go along in both cases, and
**Edit → Undo** (⌘Z) or **Undo** in the notice puts everything back; for
a copy, it moves the copy to the Trash.

### Sort in photos

**File → Sort In → Sort In Folder…** copies the photos and videos from a folder, such
as a memory card or your Downloads, into a target folder of your choice and
sorts them by date taken: `2026/12/IMG_20261213-095620.jpg`, videos
`VID_…`. Subfolders of the source (like `DCIM/100CANON`) are included. Before
anything happens, Lichtkasten tells you how many photos and videos go where.

Choose the target folder, an own folder for videos, the subfolders (year and
month, year and day, year, none) and the file name (date taken or the
camera's name) under **Settings → Sort In**. The date comes from the photo's
EXIF data (the details the camera stores in the file) or the video's own
record, else from when the file was last changed.

**File → Sort In → Sort In Folder To…** asks for the target folder as well, for a
one-off run, say an old memory card into an archive folder. Photos and
videos both go there; subfolders, file names and what happens to the
originals follow your settings. The settings themselves stay as they are.

**File → Sort In → Sort In This Folder…** sorts in the folder you have open, without
asking for it: open the memory card, look through the photos, then sort
them in. It is also in the grid’s context menu and behind the **…** button.

- Nothing is overwritten. If a name is taken, a number is added:
  `IMG_20261213-095620-1.jpg`.
- With names by date the extension is tidied: `.jpeg` becomes `.jpg`,
  `.tiff` becomes `.tif`.
- A file that is in the target already, byte for byte, is not copied again,
  even under another name. A photo that is twice in the source (downloaded
  twice, say) is copied once.
- A photo you deleted from the target after it was sorted in does not come
  back, whatever its name or date in the source. Lichtkasten keeps a
  fingerprint of every photo and video it sorted in, in a hidden file
  `.lichtkasten-einsortiert` in the target folder, and leaves such photos
  alone; their originals are never moved to the Trash. The summary says how
  many were skipped, and **Sort In Anyway** brings them back. **Forget…**
  under **Settings → Sort In** moves that file to the Trash.
- A photo and its RAW file (same name, other extension), a Live Photo's
  photo and video and their sidecar files keep one name together.
- Every copy is checked against the original before it gets its name.
- **Originals afterwards** is **Keep** unless you choose otherwise. With
  **Move to Trash**, each original goes to the Trash once its copy is checked;
  nothing is deleted for good. On a disk without a Trash the originals stay.
  If you kept them, **Move Originals to Trash** in the summary or notice
  does it afterwards, for originals that have not changed since.

To have this happen on its own, switch on **Sort in new photos
automatically** under **Settings → Sort In** and add the folders to watch,
for example your memory card or Downloads. While Lichtkasten is running, new
photos and videos there are sorted in a few seconds after they arrive, once
they are completely written; a memory card is sorted in when you plug it
in. A notice says how many files went where and stays until you close it.

Switch on **Sort in with the window closed** below it to have this go on
after you close the window (off unless you choose it). Lichtkasten then
leaves the Dock and shows an icon in the menu bar at the top of the screen;
it also starts with your Mac, without a window.
Notifications tell you about new photos (a click opens their folder) and
about problems, such as a target disk that is not connected; macOS asks once
whether to allow them. The icon's menu says what was sorted in last or what
is in the way, opens Lichtkasten or its settings, and switches this off
again. Starting Lichtkasten once more, from Spotlight, the Dock or the
Finder, opens the window as usual.

With this on, ⌘Q asks whether Lichtkasten should keep running in the
background or quit completely. Press ⌘Q a second time to quit completely.
Tick **Always keep running in the background** and it no longer asks; the
switch **Always keep running after ⌘Q** in the settings takes that back.
**Quit Lichtkasten** in the icon's menu always quits completely, as do
quitting from the Dock and logging out. New photos then wait until you open
Lichtkasten again or restart your Mac. macOS lists Lichtkasten
under **System Settings → General → Login Items**; if you switch it off
there, the settings say so. Without a window nothing else runs: people and
contents are recognised the next time you open it.

### Collect photos in the tray

The tray is a bar at the bottom of the window for photos from any folder,
for example the best ones of a trip spread over several folders. Press A to
add the selected photos, choose **Add to Tray** in the right-click menu, or
drag photos onto the bar. While you drag, the tray shows up even when it is
empty or folded. Click a photo in the tray to show it in its
folder; the small ✕ takes it out, and **Clear Tray** empties it. The photos
stay where they are: the tray only remembers where they are, also after you
quit. A photo moved or deleted in the Finder shows as “not found”.

Photos in the tray can be dragged as well: onto a folder or album in the
sidebar, or out of the window, for example all at once onto a USB stick.
⌘-click or ⇧-click chooses several; drag the title **Tray** to take all of
them. In the single view you can drag the photo itself, unless you have
zoomed in.

### Albums

An album gathers photos from any folders without copying them. Click **+**
next to **Albums** in the sidebar and type a name. To fill it, select photos
and choose **Add to Album** in the right-click menu, drag them onto the
album in the sidebar (also straight from the Finder), or use **Add to
Album** in the tray. Click the album
to see its photos, grouped by the folder they are in; **Remove from Album**
in the right-click menu takes a photo out again. Right-click an album to
rename or dissolve it: dissolving only removes the album, never a photo.

Which albums a photo is in is written into its sidecar file, so albums
survive moving or copying the folders. Lichtkasten finds the photos of an
album only in folders it knows: the saved and recently opened ones and
their subfolders. Open or save a folder once, and its photos show up in
their albums.

### Photo folders

The timeline, the map and people show every photo in your **photo
folders** and their subfolders. At first that is your Pictures folder (the
Apple Photos library in it stays out). Add the folder your photos really
are in, for example a Nextcloud or Dropbox folder, under **Settings → Photo
Folders**, with **Add Folder…** in an empty overview, or by right-clicking a
folder in the sidebar and choosing **Add to Photo Folders**. The photos stay
where they are; Lichtkasten reads them in the background. The first time
this takes a while for many photos; after that only what changed is read.
Saved folders are just bookmarks for the sidebar and have nothing to do
with this.

### Timeline

Lichtkasten opens with the timeline, unless you open it with a folder.
**Timeline** at the top of the sidebar (or **View → Timeline**) shows the
photos and videos of all your photo folders and their subfolders in one
grid, newest first, with a heading for each month. The month you are in
stays at the top while you scroll. The years at the right
edge jump to a year; drag along them to scroll through the years. A photo
without a capture date counts with the date it was last changed. Right-click
a photo and choose **Show in Folder** to open the folder it is in.

### On This Day

**On This Day** at the top of the sidebar (or **View → On This Day**) shows
what you photographed on today’s date in earlier years in your photo
folders, under a heading for each year (“3 years ago · 2023”). At midnight
it moves on to the new day. Only photos with a capture date from the camera
count. The switch at the top right adds the days around it: **Exact** shows
only today’s date, **± 3 Days** also the three days before and after.
Lichtkasten remembers your choice.

The calendar button beside it shows any other day of the year, a birthday for
example: pick a month and a day, and the photos of all years appear. If the
day is already over this year, this year’s photos are included. **Today** in
the calendar takes you back.

### Map

**Map** at the top of the sidebar (or **View → Map**) shows the photos of
your photo folders that know where they were taken, as circles with the
number of photos. Click a circle to zoom in. With the map come the photos
in the part of it you see, newest first. The switch at the top chooses how:

- **Grid**, to begin with: all of the photos in a grid, with a smaller map
  beside it (above it in a narrow window). Move the map to choose the area.
- **Strip**: a large map with the newest 200 photos in a row below it.

Search and order work here, too: while you search, the map shows only the
photos found. The size of the thumbnails is the map’s own.

Point at a photo, or move to it with the keyboard, and a mark with the name
of the place shows where it was taken, also inside a circle. Apart from
that, the photos work as in the timeline: click to select, with ⌘ or ⇧ for
several, then give stars, drag them to a folder or an album, or right-click
for more. Double-click a photo to see it large; **Back** takes you back to
where you were on the map. When you move the map, photos that leave it are
no longer selected. Phones usually save the place with a photo; many
cameras don’t.

For photos with a place, Lichtkasten also knows the name of the town,
region and country, without the internet: they come from a list of about
170,000 places inside the app (from [GeoNames](https://www.geonames.org),
CC BY 4.0, every place with at least 1,000 inhabitants). A part of a city
comes with its city, “Warnemünde, Rostock”, and the search finds it by
either name. The name shows in
the info panel above the coordinates, at the top of the map for the photos
in view and as the tooltip of a circle, and the search field finds photos by
it, in English and German (“Lisbon” and “Lissabon”). Photos taken more
than 30 km from any such place get only the region and country, and at sea
none.

The map tiles come from [OpenFreeMap](https://openfreemap.org) over the
internet, map data © OpenStreetMap contributors. Nothing is loaded before
you choose **Load Map** the first time; turn it off again under
**Settings → Privacy**. If the map can’t be reached, your photos still
show.

### People

**People** at the top of the sidebar (or **View → People**) groups the
faces in your photo folders. It is off until you choose **Recognise
Faces**; then Lichtkasten looks at the photos in the background, only on
your Mac. A click on a face shows that person’s photos. Choose **Add
Name…** to name a person; drag a person onto another to merge them. In a
person’s photos, **Not This Person** in the right-click menu takes a photo
out. The details beside a photo name everyone in it, the names you set and
the people Lichtkasten recognised; click a name to see that person’s
photos. The search field finds photos by the names you set.

A face changes over the years, so one person often shows up as several
groups. ⌘-click to pick several people, then choose **Merge … People** in
the right-click menu. While naming, the field suggests the names you
already gave; picking one merges the group into that person. A named
person shows **… suggestions** below it when other groups look alike;
**Is This Also …?** in its right-click menu does the same. Answer **Yes**
or **No** for each; a No is not asked again (until the cache is deleted).
Lichtkasten compares a new face with the nearest part of a person, say
you as a child or as a grown-up, not with an average over all the years:
the more ages you name, the more faces find you by themselves.

You can also name people right where you see them: select one photo or
many (say, all photos of a party) and choose **Name People…** in the
right-click menu, in the grid or the single view. Lichtkasten shows their
faces, alike ones together in a row, and you give each row a name. A row
that looks like someone you named elsewhere has that name filled in
already; if it only looks somewhat like them, **Is this …?** below the
field offers the name with one click. Click a
face to take it out of its row if it does not belong there. Photos not
looked at yet are looked at right then.

To clear up **People**, right-click a person (or several, picked with
⌘-click) and choose **Hide**. Hidden people stay out of the overview and
of **Is This Also …?**, also with new photos of them; their photos and
names stay as they are. **Show … hidden people** below the others lists
them again, and **Show** in the right-click menu brings one back.

Apple’s Vision framework finds the faces and their eyes, nose and mouth;
each face is then set straight and compared with SFace, a small face
recognition model that comes with the app (from the OpenCV model zoo,
Apache-2.0) and runs on your Mac. It is good, not perfect: names and **Not
This Person** correct it. Updating from a version before this looks at all
photos once more; names stay, answers to **Is This Also …?** start again. Names are written into
the sidecar files in the standard way (`mwg-rs:Regions`), so Lightroom,
digiKam and other programs see them, and names they set show up in
Lichtkasten. Turn face recognition off under **Settings → Privacy**; that
deletes the faces found, but keeps the names.

Once you have named a person, Lichtkasten writes their name into the
sidecar of every photo it recognises them in for sure, in the background,
so the names are with your photos and not only in the cache. It never
replaces a name that is already there, and **Not This Person** takes such a
name out again. These names carry a mark of their own
(`lichtkasten:recognised`) that other programs pass over: Lichtkasten
compares new faces only with the faces you named yourself, so a person
cannot drift from one look-alike to the next. Naming a recognised face
yourself takes the mark away. One limit: a **Not This Person** is kept in
the cache; after deleting the cache, Lichtkasten may recognise and write
that name again.

### Sort and search

The menu next to the search field (or **View → Sort By**) sorts by name, by the date
the photo was taken, or by size, either way round. Photos without a date
taken count by the date the file was last changed. The order is remembered
for each folder in a small hidden file named `.lichtkasten` next to the
photos, so it travels with the folder; in a read-only folder it lasts until
you quit. Dates come from the photos themselves; for a large folder they
arrive within a few seconds after the thumbnails, and later opens are
instant.

The search field above the grid (**Edit → Find**, ⌘F) narrows the grid while you
type: it finds part of a file name, a tag, a person’s name, a word of the
caption, a place, what is in the photo (“dog”, “beach”, “snow”, in English
or German), or a date such as `2019`,
`2019-07` or `2019-07-14`. Several words must all match; case and accents
don’t matter. Esc clears the search.

Finding photos by what is in them needs no tags: in the background,
Lichtkasten lets the image recognition built into macOS (Apple’s Vision
framework) look at every photo it knows, the open folder first. It knows
about 1,300 things, from “accordion” to “zucchini”, and names each one in
English and German. A photo it has not looked at yet is not found this way;
the first time, a large collection takes a while (on an Apple Silicon Mac
about 25 photos a second, so 10,000 photos take about seven minutes). Turn
it off under **Settings → Privacy**.

Choose **Include Subfolders** in the **…** menu above the grid to see the photos of all folders inside the open
one as well, grouped under a heading for each folder. Lichtkasten never
follows aliases or links into other folders and skips packages such as a
Photos library. The choice is remembered in `.lichtkasten` too.

Pointing at the title above the grid shows the folder’s full path.

The **…** button at the top right holds the main actions for what
you are looking at: slideshow, Tidy Up, export and print for the selected
photos, the details panel and, for a folder, Include Subfolders, Sort In This Folder, Save
Folder, Add to Photo Folders and Show in Finder. Most of them are
in the menu bar too, with the same shortcuts.

### Go back

When you jump from one screen into another, the arrow at the top left (or
**View → Back**, ⌘[) takes you back: from a person to the photo you started
at, from a photo to the map or the grid, from **Show in Folder** to the
album. Go back as many steps as you came; each screen comes back as you left
it, with the same photos selected, the same search and the same place in the
grid or on the map. Hold the pointer over the arrow to see where it leads.
Choosing something in the sidebar or opening a folder starts afresh, without
a way back.

### Look at one photo

Double-click a photo, or press Return or Space, to see it large in the
window. The left and right arrow keys (or the arrows at the sides) show the
previous and next photo in the folder; Esc, Space or **Back** return to
where you opened it from: the grid, with that photo selected, or the map.
On videos and Live Photos Space plays and stops instead.

To look closer, use **View → Zoom In** (⌘+) and **Zoom Out** (⌘−), pinch on
the trackpad, or double-click the photo to switch between the whole photo
and 100 % (one pixel of the photo on one pixel of the screen). **Actual
Size** (⌘0) and **Zoom to Fit** (⌘9) work as in Preview. Drag a zoomed photo,
or swipe with two fingers, to move around in it. In the grid, ⌘+ and ⌘−
make the thumbnails larger and smaller.

Videos (MOV, MP4, M4V) play in the same place: Space or a click plays and
pauses them, the bar at the bottom shows the time and lets you jump to
another point, Esc goes back. If a video uses a format the Mac
cannot play there, **Open with Default App** hands it to the app your Mac
uses for it.

To keep only part of a video, click the scissors in the bar or choose
**Image → Trim Video…** (⌘T). Drag the two handles (or use the arrow keys,
with ⇧ for whole seconds) to the new start and end; the video jumps to the
handle you move, and **Preview** plays just that part. **Save as Copy…**
proposes “clip (trimmed).mov” next to the original. The copy keeps the
format and the quality, since the video is not encoded again, so it is
ready in a moment; its start may lie a fraction of a second earlier than
the handle. The original stays as it is, and an existing file is never
replaced.

### Live Photos and Motion Photos

Photos that move are shown as one photo with a rings symbol in the corner
of the thumbnail:

- **Live Photos** from an iPhone are two files with the same name, a photo
  (`IMG_0042.HEIC` or `.JPG`) and a short video (`IMG_0042.MOV`). The video
  is not shown on its own; it goes with its photo when you rename, move,
  copy (⌥-drag), sort in or move it to the Trash, and ⌘Z brings both back.
- **Motion Photos** from a Pixel and many other Android phones are a single
  JPEG with the video inside (often named `PXL_….MP.jpg`). Lichtkasten
  recognises them by what the file says, not by the name, and only reads
  them. When you sort them in with names by date, the new name keeps the
  `.MP` mark (`IMG_20261213-095620.MP.jpg`), which some apps look for. Older
  Samsung phones that don’t say so in the file are not recognised.

Rest the pointer on such a thumbnail, or select it with a click or the arrow
keys, and its motion plays there once, without sound. If **Reduce Motion** is
on in macOS, selecting starts nothing. In the single view a photo only moves
when you ask: click **Live Photo ▶** in the top left corner of the photo, or
press Space or L. The motion repeats until you do so again, or go to
another photo; Esc returns to the grid. It is silent at first; the speaker button beside it turns the
sound on. Export and dragging out give only the photo, as Apple Photos does.

**View → Show Info** (⌘I) shows the details of the photo beside it, in
the grid for the photo you selected last: when and
with which camera and lens it was taken, its dimensions, file size and,
if the camera saved one, the location as coordinates and on a small map.
Click the small map to see the place on the big map. **Details** below
fold out aperture, exposure time, ISO and focal length. All of this comes
from the EXIF data, the details a camera writes into each photo;
Lichtkasten only reads it.

If a file says it was made or edited with AI, the info shows that on top
with a small sparkle symbol, and names the app if the file does (ChatGPT,
Firefly, Google AI, Stable Diffusion …). Lichtkasten looks for the labels
generators write: the IPTC "digital source type" in the photo's metadata
or sidecar, C2PA Content Credentials and the settings Stable Diffusion
leaves in PNG files. It does not check signatures, and the labels are often
lost when an image is saved again or sent through a messenger: an image
without the note may still have been made with AI.

### Edit a photo

**Image → Edit Photo** (⌘E), **Edit** in the single view or **Edit Photo**
in the right-click menu opens the photo with the tools beside it. Nothing
in the photo file changes: what you do is saved as a recipe in its sidecar
file and applied whenever Lichtkasten shows the photo, in the grid (with a
small pencil in the corner), large, and later when you export it. **Done**
saves, **Cancel** leaves everything as it was.

- **Crop and rotate:** **Left** and **Right** turn the photo a quarter turn.
  **Crop** shows a frame with handles; drag them or the frame, and pick a
  format with one click: freeform, original, square, 4:3, 3:2 or 16:9
  (landscape or portrait), the usual sizes for Instagram and similar
  services (**Portrait** 4:5, **Landscape** 1.91:1 and **Story** 9:16 under
  **Social Networks**)
  or **Cinemascope** 2.39:1. **Straighten** tilts the photo up to 45° and zooms in just
  enough that no empty corner shows.
- **Light and colour:** **Auto Enhance** lets macOS improve brightness,
  contrast and colour in one click. The sliders **Brightness**,
  **Highlights** (the bright parts), **Shadows** (the dark parts),
  **Contrast**, **Saturation** (how strong the colours are) and **Warmth**
  (yellower or bluer) fine-tune it; double-click a slider to reset it.
- **Effects:** **Black and white**, a **Sepia** tone as strong as you like,
  and **Sharpen** for crisper details.
- **Red eye:** **Fix automatically** finds faces and fixes red eyes from
  the flash. If it misses one, **Fix by Hand** and click the eye; click a
  circle again to take it away.
- **Revert to Original** takes every change back.

In the edit view ⌘Z and ⇧⌘Z undo and redo each step. Afterwards ⌘Z takes
back the whole edit in one go. **Rotate Clockwise** (⌘R) and **Rotate
Anticlockwise** (⌥⌘R) also work in the grid, for all selected photos at once.
In a folder you may not write to, editing is not possible.

**File → Save as Copy…** (⇧⌘S) writes an edited photo as a new file. The
save dialog starts next to the original with a name like
`IMG_0042 (edited).jpg` (a number is added if that name is taken); you can
change the name and the folder. Nothing is ever overwritten: if you pick a
name that exists, Lichtkasten says so and saves nothing. It keeps the format and the
EXIF details of the original; RAW photos become JPEG.

### Export

**File → Export…** (⇧⌘E), **Export…** in the right-click menu or in the
tray makes new files of the selected photos in a folder you choose, for
example to send them to someone. Choose the size (original, or the long
edge in pixels), the format (JPEG, HEIC or PNG), the quality and whether
to **Remove location** (the GPS coordinates). Edits are applied; the
originals stay as they are. A name that is taken in the destination folder
gets a number, so nothing is overwritten. The notice at the bottom shows
the progress and lets you cancel. Lichtkasten remembers your choice for
the next export.

### Print

**File → Print…** (⌘P), **Print…** in the right-click menu or in the tray
prints the photo shown or the selected photos. Choose a layout (a full page,
2 or 4 per page, or a contact sheet with 20 small photos and their file
names), portrait or landscape (chosen to suit most of the photos) and
whether the page gets a white margin; the preview shows each page.
**Print…** then opens the system print dialog, where you choose the
printer, the paper and the number of copies, or **Save as PDF**. Set the
orientation in Lichtkasten, not in the print dialog: the pages are laid
out for it. Edits are printed as you see them; the page is always white, also
in dark mode.

### Copy photos

Press ⌘C, or choose **Copy** in the right-click menu, and paste the photo
into a mail, a message, a note or a folder in the Finder; several selected
photos go together. What you paste is a copy: an edited photo as you see it,
as a JPEG, any other as it is. In a text field ⌘C copies the text. Pasting
with ⌥⌘V in the Finder moves instead of copying. On your Mac’s own disk that
moves only the copy; for photos on another disk or a network drive it would
move the original, so use ⌘V there.

### Share photos

Click the share button above the grid or the photo, or choose **Share…** in
the right-click menu, to open the share menu of macOS: AirDrop, Messages,
Mail and whatever else is set up there, for one photo or several. As with
copying, a copy is handed over, edited photos as you see them. Lichtkasten
itself sends nothing; the app you choose does.

### Share links from your Nextcloud

If a folder is kept in sync by the Nextcloud app, right-click a photo in it,
or a folder in the sidebar, and choose **Copy Share Link**. The link goes to
the clipboard; anyone who has it can view the photo or the whole folder, but
change nothing. A link that is there already and only shows the photo is used
again.

The first time, you sign in to your Nextcloud in the browser; Lichtkasten
asks the server for the link, because the Nextcloud app does not let other
apps do so. The link always shows the original, not your edits. It is only
made if the server has the photo in the same size, so wait until everything
is synced. If your Nextcloud wants a password for every link, create it there.

### Drag photos to other apps

Drag photos out of the window, from the grid, the tray or the single view,
onto a folder in the Finder, into a mail or onto an upload field in your
browser. The Finder always gets a copy, also on the same disk: the photo in Lichtkasten stays where it is.
An edited photo goes out as you see it, as a JPEG with the same name; the
original is not changed. Drag back into the window, and the folders, albums
and the tray take the photos as usual.

### Post on Instagram

Right-click a photo and choose **Post on Instagram…**. Lichtkasten opens
instagram.com in your browser; start a new post there and drag the photo from
Lichtkasten onto it, with your edits if there are any. Pasting does not work
there. You sign in and post on the website; Lichtkasten has no access to
your account and uploads nothing. An unedited RAW file can’t be posted this
way; export it as a JPEG first.

### Collage

Select 2 to 9 photos and choose **Collage…** in the right-click menu, or
**Collage** in the tray. Pick a layout, a format (square, 4:3, 3:2, 16:9 or
portrait 4:5), the spacing, the background colour and the size; the
preview shows the result. Drag a photo onto another to swap them (or press
⌥ with an arrow key). Each photo fills its place and is cut in the middle,
with its edits applied. **Save…** asks where to put the new JPEG,
proposing “Collage” with today’s date next to the first photo. An existing
file is never replaced, and the collage carries no metadata of the photos,
so no place either.

### Slideshow

**View → Slideshow** (⌥⌘P) shows the photos one after another in full
screen, fading from one to the next: the selected photos, or else the
whole folder or album as the grid shows it (sorted and searched), from the
current photo on. **Slideshow** in the tray shows the tray. The left and
right arrow keys leaf, Space pauses, Esc ends. Move the pointer to see the
controls, where you can also choose 3, 5 or 10 seconds per photo. Videos
play to their end. Edits show, and so do captions; **Captions** in the
controls hides or shows them. Your Mac neither dims the screen nor
starts the screen saver while the slideshow runs.

### Tidy up

**View → Tidy Up…** (or **Tidy Up…** when you right-click a folder in the
sidebar) helps you clear out a folder. Lichtkasten checks the photos the
grid shows and lists two things:

- **Similar Shots:** several photos of the same subject taken shortly after
  each other. One of each group is suggested to keep, with the reason
  (sharpest, best exposed, faces caught best, most stars …); the others are
  marked to delete.
- **Blurry or Failed:** photos that are blurry or far too dark or bright.
  Documents and screenshots are left out.

Click a photo to switch between keep and delete; double-click or press
Space to see it large. Photos with stars, tags, an album or an edit are
never marked on their own. Nothing is deleted until you click **Move …
Photos to Trash**, and ⌘Z brings them all back. The first check of a large
folder takes a moment; the results are kept in the cache, so the next time
is quick.

### Give stars

Press 1 to 5 to give the selected photos that many stars, and 0 to take
them away. In the grid, point at a photo and click one of the five stars
that appear; clicking the star that is already set takes it away. In the
single view the stars are in the bar at the top. **Edit → Undo** (⌘Z)
takes back the last change, as it does for the Trash.

If you may not write to a folder (a locked memory card, a read-only network
share), you can still look at the photos in it. Lichtkasten tells you that
it cannot save stars or tags there. If saving fails for another reason (the
card was pulled out), the photo keeps a warning sign and the notice offers
**Try Again** and **Discard**.

### Add tags

Tags are keywords such as “Beach” or “Grandma” that you can search for
later. They are in the info panel (⌘I) below the details: type a tag and
press Return (or a comma), and click the small ✕ on a tag to remove it.
While you type, Lichtkasten suggests tags you already use in the folders it
knows. With several photos selected, the panel shows the tags they all
share, and what you add or remove applies to all of them. **Tags…** in the
right-click menu jumps to the field, and ⌘Z takes back the last change. Tags
differ only in case count as one (“beach” and “Beach”).

### Add a caption

A caption is a short text about a photo, such as “Grandma’s 80th birthday
at the lake”. Type it into **Caption** in the info panel (⌘I) and press
Return or click elsewhere; Esc puts back what was there. The caption shows
under the photo in the single view (click it to change it), in the
slideshow, and the search field finds photos by its words. Delete the text
to remove the caption. ⌘Z takes back the last change.

### Right-click

Right-click (or Control-click, or press ⇧F10) for what you can do right
there. On photos: open, show the info, give stars, add tags, rotate, export,
move to the Trash and more. **File** in that menu shows the photo in the Finder,
opens it with the app your Mac uses for that type (usually Preview) or copies
its path. A right-click on a photo outside the selection selects
that photo first, as in the Finder. Beside the photos: select all, larger
or smaller thumbnails, save the folder. In the single view also the zoom
steps and the way back, and in the sidebar open, expand, copy the path and
the order of saved folders. What is not possible right now, such as stars
in a read-only folder, is greyed out.

### Sidecar files

Lichtkasten never writes into your photos. Stars, tags, captions and albums go into a
small sidecar file next to the photo, named after it with `.xmp` added:

```
Urlaub/
  IMG_0042.jpg
  IMG_0042.jpg.xmp
```

The file is XMP, the format Lightroom, darktable, digiKam and many other
programs use, so they see the same stars (`xmp:Rating`), tags
(`dc:subject`, called keywords there) and captions (`dc:description`,
called caption or description there), and what they set shows up in
Lichtkasten, as do the names of people (`mwg-rs:Regions`, the format of the
Metadata Working Group; names Lichtkasten recognised by itself are marked
`lichtkasten:recognised`). Albums and edits are Lichtkasten’s own (`lichtkasten:albums`,
and `lichtkasten:edit` with the recipe as JSON); other programs leave them alone. When Lichtkasten changes a sidecar, it changes only what you
changed and leaves everything else in it untouched. If another program
left a sidecar named `IMG_0042.xmp`, Lichtkasten reads it; when you change
the stars, it copies its content into `IMG_0042.jpg.xmp` and leaves the
other file alone. A photo without stars, tags, captions, albums or edits gets no sidecar. Sidecars travel
with their photo when you move it to the Trash, and you can copy or move
them together with the photos in the Finder.

## Privacy

- Your data stays on your Mac. Lichtkasten has no server, no account and no
  telemetry.
- Share links are the only thing you can sign in for, and only to your own
  Nextcloud. Lichtkasten then sends it the path of the photo or folder and
  names from the synced folder to find it there; no photos. Your password
  stays in the browser. The access made for Lichtkasten is in the keychain,
  the address and your user name in `state.json` (below). **Settings →
  Privacy → Sign Out** deletes both and tells the server; links you already
  sent stay valid until you delete them in Nextcloud.
- At launch, it asks GitHub whether there is a new version
  (`latest.json` of the newest release) and downloads it. Nothing about you is
  sent. Turn it off under **Settings → Updates**. Updates are signed; Lichtkasten installs only
  what its built-in key accepts.
- The map loads its tiles from OpenFreeMap, but only after you chose
  **Load Map** once, for the big map and the small one in the details. The
  service sees your IP address and the part of the map you look at; for
  the small map that is the area where the photo was taken. No photos and
  no coordinates are sent. Turn
  it off under **Settings → Privacy**.
- Place names are worked out on your Mac from a list inside the app; no
  coordinates leave it. They are not written anywhere, not into your files
  and not even into the cache.
- Face recognition is off until you turn it on. It runs only on your Mac
  with Apple’s Vision framework and the SFace model inside the app; the
  faces found (where they are and a
  fingerprint of each, to compare them) stay in the cache below, the names
  you give in the sidecar files. Turning it off deletes the faces found.
- Recognising what is in your photos (for the search) is on from the start.
  It uses the image recognition built into macOS and runs only on your Mac;
  nothing is downloaded or sent. The results (words such as “dog” or
  “beach” for each photo) stay in the cache below, never in your files.
  Turn it off under **Settings → Privacy**; that deletes them.
- Thumbnails and a search index (capture dates, places, tags and albums of
  the folders you open or save and of your photo folders, and what **Tidy Up** measured: sharpness,
  brightness and a fingerprint of each photo for finding similar ones,
  worked out on your Mac with Apple’s Vision framework) are kept in
  `~/Library/Caches/com.martin-gude.lichtkasten`, never next to your photos.
  You can delete that folder at any time; Lichtkasten builds it again when it
  needs it. Everything you set lives in the sidecar files, so nothing is lost.
  Your photos are only read, never changed. It also remembers which
  originals were sorted in already and stayed where they were, so they are
  not checked again each time. What was sorted in for good is remembered in
  the target folder itself, in `.lichtkasten-einsortiert` (fingerprints of
  the files, nothing else). Edited photos you drag out of the window are
  rendered there too, and photos you copy get a duplicate there that takes
  no extra space; both are deleted the next time Lichtkasten starts.
- The lists of saved and recent folders, the photos in the tray, new,
  still empty albums, the people you hid under **People** and the
  **Sort In** settings (the folders and choices, no photos) are kept in
  `~/Library/Application Support/com.martin-gude.lichtkasten/state.json`.
  A hidden person is kept by name, or, without a name, as a list of numbers
  describing how their face looks, so they stay hidden in new photos too.
  Nothing else about your photos is stored there.

## Good to know

**Which languages?** Lichtkasten is in English and German. It follows your
system language and light or dark mode, unless you choose otherwise under
**Settings → Appearance**.

## Build from source

You need the Xcode Command Line Tools, Rust (stable) and Node.js 22 or
newer. Then:

```sh
npm install
scripts/dev.sh                # starts the app as "Lichtkasten (dev)"
```

`npm run tauri build` creates `Lichtkasten.app` and a `.dmg` in
`src-tauri/target/release/bundle/`; details in [docs/build.md](docs/build.md)
(in German). Tests and the code structure are in
[docs/entwicklung.md](docs/entwicklung.md) (in German).

## Contributing

Please don't, and use it freely anyway: there is no support and pull
requests are not accepted. Why, and what to know when you fork it, is in
[CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

[MIT](LICENSE). Licences of all included software:
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and in the app under
**Lichtkasten → About Lichtkasten**.
