# prmp Photos: the desktop program

prmp Photos manages the player's photo library from a computer: it copies photos
from memory cards into it, puts photos together in albums, and shows them on the
TV. It does what the app's **Photos** tab does, with a large screen, a mouse and a
keyboard, and it uses the same albums: a change in one is seen in the other at once.

It is a KDE program (Qt 6, KDE Frameworks 6), in English and German, made for Plasma
on Arch Linux and CachyOS (x86_64). It runs in other desktops too, without the parts
that belong to Plasma. Player and program should have the same version.

- [Installing](#installing)
- [Pairing](#pairing)
- [Photos from a memory card](#photos-from-a-memory-card)
- [Albums](#albums)
- [On the TV](#on-the-tv)
- [When something does not work](#when-something-does-not-work)
- [Building it](#building-it)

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
come from the player, and need nothing):

```bash
sudo pacman -S --needed kimageformats libheif
```

## Pairing

The computer is paired like a phone. On the player, run `prmpctl pair` (with `doas`,
if prmpd runs as its own user). It prints an address, a code and a link,
`prmp://pair?…`. Start **prmp Photos** and paste the link into the first field, or type
address and code. With the link, the program knows the player's certificate from the start;
with a typed address it shows the certificate's fingerprint, and you compare it with
what `prmpctl pair` prints.

The computer must be in the same network as the player. The pairing is in
`~/.config/prmp-photosrc`, which only your user can read; whoever has that file can
use the player as you can. **Settings → Unpair…** ends it, and so does removing the
computer in the app (**Settings → Player**).

## Photos from a memory card

Put the card into the reader, or plug in the stick or the camera. Then either

- choose **Copy Photos into prmp's Library** in Plasma's **Disks & Devices**, the
  window that opens when a device is plugged in; or
- choose the card under **Cards and drives** in the program's sidebar.

Folders work too: **Copy Photos into prmp's Library** in Dolphin's menu for a folder
or for photos, **Copy Photos from a Folder…** in the program, or drop them on its
window.

The program looks through all folders of the card. It shows the photos it found and
hides those that are in the library already, whatever they are called there. New ones
are ticked. A photo that was in the library once, and is not there now, is shown
without a tick. Then choose

- **where they go**: into a folder with your user name and one for each month there, by
  the date they were taken (`Uploads/anna/2026-07`), or into one with a name of your
  choice (`Uploads/Summer trip`). The usual folder, and whether it has one for each
  month, can be changed in the program's **Settings**;
- **an album**, if you want one: a new one, or one that is there. Its photos are in
  the order in which they were taken;
- whether **films and raw files** are copied too. They are kept beside the photos;
  prmp does not show them.

The card is only read: nothing on it is changed or deleted. When all is copied,
**Safely Remove** lets the card go. The camera can then empty it.

The player compares each file's checksum before it takes it in. If the connection
breaks off, copy again: what has arrived is not sent twice. Copying goes on while you
use the rest of the program, and Plasma shows how far it is.

Photos can also reach the library without the program, for example over a network
share. The player notices them there.

## Albums

An album is a list of photos with an order of its own. A photo can be in several, each
time turned, cut and labelled differently. The photo itself is never changed, and stays
in the library when it is taken out of an album or the album is deleted.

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

## On the TV

**Show on the TV** starts an album or a folder as a slideshow; the bar at the bottom of
the window has the buttons for it, and the frame of the photo on the TV is marked in the
album. The time per photo, the fade and the captions are in **Settings**, and hold for
every device. If the TV is showing something else, the program asks first.

## When something does not work

- **"The player does not answer"**: is it on, and in the same network? A computer that
  reaches it through a VPN is refused unless its network is in `[network]
  extra_allowed` of the player's configuration.
- **No upload folder**: the player needs one it can write to: *Uploading from a phone*
  in [INSTALL.md](../deploy/INSTALL.md#photos). The same folder is used here.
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

On other distributions with Qt 6.8 and KDE Frameworks 6.10 or newer:

```bash
cmake -S prmp/desktop -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr
```

```bash
cmake --build build
```

```bash
sudo cmake --install build
```

After changing a text, `desktop/messages.sh` brings `desktop/po/de/prmp-photos.po` up
to date.
