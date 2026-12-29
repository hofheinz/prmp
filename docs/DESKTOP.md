# prmp Photos: the desktop program

With prmp Photos, everyone in a household keeps their photos on their own computer, in
an ordinary folder. The program copies new ones from memory cards, sorts them into
folders and albums, and shows them as a slideshow. The player at home gets a copy, by
itself, for the TV and the app.

```
memory card ──► your computer ──► player ──► TV, app
        you copy          by itself, at home
```

It is a KDE program (Qt 6, KDE Frameworks 6), in English and German, made for Plasma
on Arch Linux and CachyOS (x86_64). It runs in other desktops too, without the parts
that belong to Plasma. Player and program should have the same version.

- [How it works](#how-it-works)
- [Installing](#installing)
- [Setting up](#setting-up)
- [Photos from a memory card](#photos-from-a-memory-card)
- [Folders](#folders)
- [Albums](#albums)
- [Slideshows](#slideshows)
- [Passing photos on](#passing-photos-on)
- [The copy on the player](#the-copy-on-the-player)
- [On a trip](#on-a-trip)
- [Photos from a phone](#photos-from-a-phone)
- [A new computer](#a-new-computer)
- [Without a library of your own](#without-a-library-of-your-own)
- [When something does not work](#when-something-does-not-work)
- [Building it](#building-it)

## How it works

- **Your photos live on your computer**, in a folder of your choice, by default the one
  for pictures. What you do with them, you do there: with prmp Photos, with Dolphin, or
  with another photo program. The folder is an ordinary one; prmp Photos puts new
  photos into it and otherwise changes only what you change with it.
- **The player has a copy** of everyone's library. Whenever your computer is at home, it
  is brought up to date: what you add, move or delete is added, moved or deleted there.
  There is nothing to press.
- **The TV and the app show the copies**, also while your computer is switched off or
  away. Everyone paired with the player can see them. A folder can be kept
  [on this computer only](#the-copy-on-the-player).

The program explains this too, with the steps for every day: menu → **How prmp Photos
Works**, or F1. And it has **tutorials**, which show one thing at a time, in the window
itself: finding your way around, photos from a camera, photos from a phone at home and
on a trip, sorting into folders, making an album, turning and cropping, a slideshow.
They are in the menu, under **Tutorials**; one can be left and gone on with later.

## Installing

**With the system's updates.** Each release of prmp is also a repository for pacman.
Add it at the end of `/etc/pacman.conf`:

```ini
[prmp]
SigLevel = Optional TrustAll
Server = https://github.com/hofheinz/prmp/releases/latest/download
```

Then install it; from there on, `sudo pacman -Syu` keeps it up to date:

```bash
sudo pacman -Syu prmp-photos
```

The packages are not signed: `SigLevel` says that pacman takes them from this place
all the same. They come over HTTPS from the project's releases, where CI puts them.

**By hand.** Download `prmp-photos-…-x86_64.pkg.tar.zst` from the
[latest release](https://github.com/hofheinz/prmp/releases/latest), then:

```bash
sudo pacman -U ./prmp-photos-*-x86_64.pkg.tar.zst
```

For previews of HEIC photos that are still on a memory card (those of the library
need nothing more):

```bash
sudo pacman -S --needed kimageformats
```

## Setting up

Start **prmp Photos**. An assistant explains how it works, and then asks for

1. **the folder with your photos.** If there are photos in it, they become your
   library; nothing in it is changed. If it is not there, it is made;
2. **your name**: the others see your photos and albums under it;
3. **the player.** For this you need to be at home. On the player, run `prmpctl pair`
   (with `doas`, if prmpd runs as its own user). It prints an address, a code and a
   link, `prmp://pair?…`. Press **Pair…** and paste the link into the first field, or
   type address and code. With the link, the program knows the player's certificate from
   the start; with a typed address it shows the certificate's fingerprint, and you
   compare it with what `prmpctl pair` prints;
4. **which folders are copied.** Take the tick from those that are for you alone:
   they stay on this computer. Folders for screenshots have none from the
   start.

Pairing can wait: without a player, everything but the TV works.

The copy on the player then begins by itself. With many photos, the first time can
take some hours; you can go on working and close the program. The player needs a
folder it can write the copies to: *Photos* in
[INSTALL.md](../deploy/INSTALL.md#photos).

Folder, name, pairing and the copy can be changed in **Settings**, on the page
**Library**.

## Photos from a memory card

1. **Put the card into the reader**, or plug in the stick or the camera.
2. **Choose Copy Photos with prmp Photos** in Plasma's **Disks & Devices**, the window
   that opens when a device is plugged in; or the card under **Cards and drives** in the
   program's sidebar.
3. **Press Copy.** The program has looked through all folders of the card and hidden
   the photos that are in the library already, whatever they are called there. New ones
   are ticked. A photo that was in the library once, and is not there now, is shown
   without a tick.
4. **Safely Remove** lets the card go. The camera can then empty it: the card is only
   read, and nothing on it is changed or deleted.

Before you press Copy, you can choose

- **where they go**: into a folder for each month, by the date they were taken
  (`2026/2026-07`), or into one with a name of your choice (`Summer trip`);
- **an album**, if you want one: a new one, or one that is there. Its photos are in
  the order in which they were taken;
- whether **films and raw files** are copied too. They are kept beside the photos;
  prmp does not show them.

Folders work like cards: **Copy Photos with prmp Photos** in Dolphin's menu for a
folder or for photos, **Copy Photos from a Folder…** in the program, or drop them on its
window.

If something breaks off, copy again: what has arrived is not copied twice. Copying goes
on while you use the rest of the program, and Plasma shows how far it is.

## Folders

Sorting photos into folders is up to you; months will do. Under **My photos**:

- **Move** photos by dragging them onto a folder. What belongs to a photo and has the
  same name (a raw file, a film, digiKam's `.xmp` file) goes with it. If the folder is
  not in sight, hold the photos near the upper or lower edge of the sidebar: it scrolls,
  the faster the nearer. The photos scroll in the same way.
- A folder's menu (right click) has **New Folder in It…**, **Rename…** and **Move to
  Trash…**. Photos have **Rename…** too; several get a number each.
- **Undo** (Ctrl+Z) takes back the last of these. The trash is that of the desktop.

Albums notice when a photo has moved or has another name, and keep it. The same
goes for changes made with Dolphin or another program.

### Turning and cropping a photo for good

If a photo lies on its side, put it right in its folder: then it is right everywhere, on
this computer, on the player and in every album.

- **Turn** with Ctrl+L and Ctrl+R, or the buttons at the top, several at once if you
  like. Nothing of the picture is lost.
- **Crop**: open the photo with a double click, then **Crop**. What is outside the frame
  goes; the file as it was is in the trash.
- **Undo** (Ctrl+Z) brings back the photo as it was.

This changes the photo's file. prmp Photos explains that before the first time and asks
whether you want it. In **Settings**, on the page **Turning and Cropping**, it can be
switched off and on, separately from turning and cropping in albums. It works in the
folders of your own library, in **New** and in **In no album**, and with JPEG, HEIC, AVIF,
PNG and WebP photos. When it was taken, where and with what camera stays in the file.

If a photo is to look different in one album only, turn and crop it there.

## Albums

An album is a list of photos with an order of its own. A photo can be in several, each
time turned, cropped and labelled differently. The photo itself is not changed by that, and
stays in its folder when it is taken out of an album or the album is deleted.

There are two kinds in the sidebar:

- **My albums** belong to your library. Only you change them: here, also away from
  home, and in the app on [your own devices](#your-albums-in-the-app). The others see them
  in the app and on the TV.
- **Albums on the player** can have photos of several people in them. Everyone can change
  them, here and in the app, but only at home.

What you can do with them:

- **Put photos in**: drag them onto an album in the sidebar, or choose **Add to
  Album**. **In no album** lists the photos that are in none so far. A folder becomes an
  album with **Make an Album of It…** in its menu; what is new in the folder later is
  offered in the album.
- **Arrange** them by dragging, or sort them by date or name.
- **Turn** with Ctrl+L and Ctrl+R, several at once if you like.
- **Crop**: open the photo with a double click, then **Crop**. The frame can have any
  shape, that of the TV, or that of the photo.
- **Caption**: below the open photo, or F2.
- **Undo** (Ctrl+Z) takes back the last change to an album. If someone changed it
  elsewhere meanwhile, nothing happens, and the program says so.

An album is a small file in the folder `Albums` of your library
([PHOTO-ALBUMS.md](PHOTO-ALBUMS.md)): it is in your backups with the photos.

### Your albums in the app

On your phone or tablet you can make, change and delete the albums of your library, too.
The app has to know that the device is yours. There are three ways to say so:

- in the app, choose your name under **Upload from this device** → **Into whose library**;
- in the app, open one of your albums and tap **This is my library**;
- here, in **Settings**, on the page **Library**, tick the device under **Your devices**.
  (It is listed once it has sent photos or chosen a library.)

Such albums can have only photos of your library, and those the device has uploaded for
it. What you change in the app is on the TV at once. This computer takes it over as soon
as it is on and at home, within seconds if prmp Photos is open.

If you changed an album here and in the app before this computer knew of it, for example
on a trip, both versions are kept: yours from here under its title, the other as a new
album with the name of the device behind it, such as "Summer (Anna's phone)". prmp Photos
says so. Delete the one you do not need.

## Slideshows

**Show on the TV** starts an album or a folder on the TV; the bar at the bottom of
the window has the buttons for it, and the frame of the photo on the TV is marked in the
album. If photos of it are not on the player yet, they are copied first, and the show
begins as soon as the first ones are there. If the TV is showing something else, the
program asks first. The show then runs on the player: you can close the computer.

**Slideshow Here** (F11) shows it on this computer, in full screen, also without the
player. The arrow keys go to the photo before and after, Space pauses, Esc ends it. When
you move the pointer, buttons for this appear, also for a random order; on a touchscreen
they come with the first touch.

The time per photo, the fade and the captions are in **Settings**, on the page
**Slideshow**.

## Passing photos on

Choose photos and press Ctrl+C, or take **Copy** from the menu of a right click. Then
paste them with Ctrl+V: into a folder in Dolphin, an e-mail, a chat in the browser. A
single photo can also be pasted as a picture, into a document or a picture editor.

- They are copied in full size: from an album as they are turned and cropped there, from
  a folder as they are. The library's own files do not change by it.
- Photos on the player can be copied too. They are fetched first; with many, a message
  says how far they are.
- The date and the place where a photo was taken go with it, if they are in the file.

The app has this as **Share**, **Copy** and **Save on this device**: see its help.

## The copy on the player

The status bar says how it is doing, and a click on it says more:

- **Copied to the player**: everything is there.
- **Copying to the player: 12 files left**: it goes on by itself, also when you close
  the program.
- **Player away, 12 files wait**: this computer is not at home, or the player is
  switched off. They are copied by themselves later.
- **The copy has a question**: it is at the top of the window.

**Keeping a folder to yourself**: right click on it, **Only on This Computer**. It is then
not copied, and what was already copied of it is deleted on the player, also from its
trash. There is no second copy of it then. Folders for screenshots are left out from
the start.

**Deleted by mistake?** Look into the trash of your desktop first. The player keeps
what goes from the copy for 30 days, in `Libraries/.trash` of its photo library.
If many photos are gone at once, for example because a disk is not mounted, the program
asks before it removes anything from the player, and can bring them back from there.

**It is no backup**: what you delete here goes from the player as well. Keep a backup
on a disk of its own.

A service, `prmp-photosd`, does the copying. It runs while you are logged in; the
program starts it. Its messages:

```bash
journalctl --user -u prmp-photosd
```

## On a trip

Everything but the TV works as at home: copying from cards, folders, albums, the
slideshow on the computer. The status bar says how many photos wait. Back home, they
are copied by themselves.

## Photos from a phone

There are two ways, and a phone can use both: each photo comes only once. They go into
the folder of their month, and **New** in the sidebar has what came in the last 30 days,
from phones and cards. Nothing is deleted on the phone, and a photo you delete in your
library does not come back.

**At home, by themselves.** In the prmp app on the phone, switch on **Upload from this
device** (tab Photos, menu ⋮) and choose your name under **Into whose library**. The phone
sends new photos to the player, the TV can show them at once, and this computer fetches
them as soon as it is on. If no name was chosen, prmp Photos asks whether the photos
that wait on the player are yours. **Settings** has the devices and whose photos theirs
are, to change that later. A device whose photos are yours can also change
[your albums](#your-albums-in-the-app).

**On a trip, straight from the phone.** This needs neither the player nor the internet:

1. **Bring both into the same Wi-Fi**, or connect the computer to the hotspot of the phone.
   In hotels that is often the only way, as devices there cannot reach each other.
2. **From a Phone…** in the sidebar shows a code.
3. **Read it with the phone**: with its camera, or in the prmp app under Settings, tab App,
   **Send to a computer**. The app need not be paired with a player.
4. **Send**, on the phone. If something interrupts it, read the code again: it goes on
   where it was.

*The firewall*: CachyOS has one (ufw) that lets nothing in by itself. The window
notices that and offers **Let Phones In**, which asks for your password once. In a
terminal, the same is

```bash
sudo ufw allow prmp-photos
```

and with firewalld

```bash
sudo firewall-cmd --permanent --add-service=prmp-photos
```

(then `sudo firewall-cmd --reload`). Both let in TCP port 7444.

The door is open only while the window is, the code is good only for that time, and
what comes in through it can only add photos: it can neither read nor change your
library.

## A new computer

Set up prmp Photos there with the same name, and pair it. The program finds the
library of that name on the player and asks whether it is yours. **It Is Mine**
brings all photos and albums to the new computer, and the copy goes on from there.

One computer keeps a library: do not use two with the same name.

## Without a library of your own

The assistant can be left with **Cancel**. After pairing (**Pair…** in the window), the
program then manages what is on the player: the albums there, and photos copied from
cards into its folder for uploads, by your user name and month
(`Uploads/anna/2026-07`). **Set Up Your Library…** in the sidebar begins one later.

## When something does not work

- **"The player does not answer"** at home: is it on, and is this computer in the same
  network? A computer that reaches it through a VPN is refused unless its network is in
  `[network] extra_allowed` of the player's configuration.
- **"The player takes no copies of photo libraries"**: photos are not switched on there,
  or it needs a folder it can write to: *Photos* in
  [INSTALL.md](../deploy/INSTALL.md#photos).
- **The phone says that the computer does not answer**: are both in the same Wi-Fi? Does
  the window with the code say something about the firewall? Networks for guests, as in
  hotels, often keep devices apart: use the hotspot of the phone.
- **"The folder of your photo library is not there"**: if it is on another disk, is that
  mounted? If you moved it, choose its new place in **Settings**.
- **The photo service does not start**: its messages say why (see
  [above](#the-copy-on-the-player)).
- **The entry in Disks & Devices is missing**: it appears for storage with a file
  system. Cameras that connect as cameras (MTP, PTP) rather than as storage have none:
  copy their photos to a folder with Dolphin, or use a card reader.
- **No previews on the card**: Dolphin has none then either; see
  [Installing](#installing) for HEIC.

## Building it

On Arch Linux or CachyOS, as your own user, with `base-devel` installed:

```bash
git clone https://github.com/hofheinz/prmp.git
```

```bash
make -C prmp arch
```

The package is then in `prmp/dist/arch/repo`. `make arch` installs what it needs for
that with pacman, and runs the tests.

On other distributions with Qt 6.8 and KDE Frameworks 6.10 or newer, and Rust 1.88 or
newer for the service:

```bash
cmake -S prmp/desktop -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr
```

```bash
cmake --build build
```

```bash
sudo cmake --install build
```

```bash
cargo build --release --locked --manifest-path prmp/player/Cargo.toml -p prmp-photosd
```

```bash
sudo install -m755 prmp/player/target/release/prmp-photosd /usr/bin/
```

After changing a text, `desktop/messages.sh` brings `desktop/po/de/prmp-photos.po` up
to date.

What the program stores:

| What | Where |
|---|---|
| Its settings and the pairing | `~/.config/prmp-photosrc` |
| The service's: folder, name, what is not copied, the player | `~/.local/share/prmp-photos/library.json` |
| Which photos were copied in | `~/.local/share/prmp-photos/state.db` |
| Index and small pictures; may be deleted | `~/.cache/prmp-photos/` |

The first two hold what lets this computer use the player, and only your user can read
them. **Settings → Unpair…** ends the pairing, and so does removing the computer in the
app (**Settings → Player**).
