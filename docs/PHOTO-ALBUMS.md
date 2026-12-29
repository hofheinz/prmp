# Photo albums

A photo album of prmp is a small text file: a list of photos of the photo
library, with the place, rotation, crop and caption of each. This page
describes the file, for other programs that want to read or write one.

- The files are in the album folder (`[photos] albums` in `prmp.toml`; by
  default the folder `albums` in the metadata folder), one for each album,
  with names that end in `.toml`. The name without that ending identifies
  the album.
- The photos themselves stay where they are. An album never changes them,
  and the player never writes to the library's folders, except for the one that
  phones upload to and the one with the copies of people's own libraries.
- Such a library, on somebody's computer or as a copy on the player, has its
  albums in its folder `Albums`. Their paths are within that library; only
  in the copy, a photo that is still on its way there from a phone has its
  path within all of the player's photos (`Uploads/…`).
- One photo can be in many albums, or twice in one, each time with its own
  rotation and crop.

## An example

```toml
format = 1
title = "Summer 2026"
folder = "Phone/2026-07"
left_out = ["Phone/2026-07/IMG_0199.jpg"]

[[photos]]
file = "Phone/2026-07/IMG_0198.jpg"
fingerprint = "4823911-9f86d081884c7d659a2feaa0c55ad015"
size = [4000, 3000]
rotate = 90
crop = [0.1, 0.0, 0.85, 1.0]
caption = "On the way to the beach"

[[photos]]
file = "Phone/2026-07/IMG_0201.heic"
fingerprint = "2210448-60303ae22b998861bce3b28f33eec1be"
size = [3000, 4000]

[[photos]]
file = "Camera/DSC_0815.JPG"
```

## The album

| Key | Meaning |
|-----|---------|
| `format` | Always 1. Without it, the file is not read |
| `title` | What the album is called. Left out: the file's name |
| `folder` | The folder of the library it was made from, if any. The app offers photos that are new there |
| `left_out` | Photos of that folder that were taken out of the album: they are not offered again |
| `photos` | The photos, in the order they are shown |

## A photo

Only `file` is needed: prmp fills in `fingerprint` and `size` itself.

| Key | Meaning |
|-----|---------|
| `file` | Its path within the library, with `/` between the folders |
| `fingerprint` | The size of the file in bytes, a hyphen, and the first 32 digits of the SHA-256 of its first 65,536 bytes (all of a shorter file). By it the photo is found again when it was moved or renamed |
| `size` | Width and height of the photo in pixels, upright (after the rotation its Exif data ask for). `rotate` and `crop` are for a photo of this size |
| `rotate` | Turned clockwise by so many degrees, starting from the upright photo: 0 (or left out), 90, 180 or 270 |
| `crop` | What is shown of the photo once it is turned: left, top, right and bottom edge, from 0 to 1. Left out: all of it |
| `caption` | A text shown with the photo |

The fingerprint of a file, in a shell:

```bash
echo "$(stat -c %s FILE)-$(head -c 65536 FILE | sha256sum | cut -c 1-32)"
```

## When a photo changes

| What happened to the file | What the album does |
|---------------------------|---------------------|
| Moved or renamed | It is found by its fingerprint, and `file` is corrected |
| Changed, the same size in pixels (its colours improved, for example) | The new version is shown, turned and cropped as before; the fingerprint is corrected |
| Changed, another size in pixels (cropped, or turned by 90°) | It is shown as it is, without the album's `rotate` and `crop`; the app marks it. They stay in the file, and count again if a photo of the old `size` comes back |
| Gone | It is left out of the slideshow, but stays in the file in case it comes back |

## Writing albums with another program

- Replace the file as a whole (write another one beside it, then rename it).
  prmp watches the folder and sees the change after a few seconds.
- Keys that prmp does not know stay when it writes the file; comments do
  not.
- A file that cannot be read is left as it is; the app says so.
- An entry for a file of a kind prmp does not show, such as a video, counts as
  gone: it is left out of the slideshow and stays in the album.
