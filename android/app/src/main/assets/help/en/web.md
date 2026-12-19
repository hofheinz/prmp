# Web pages

The Web tab. The player opens web pages on the TV in its own browser (Chromium). This is for sites that stream live themselves, such as football matches you have a subscription for. You sign in and choose the video on this device. The video then plays full screen on the TV, with its sound through the player's sound output.

**Note:** the tab is there only when the player's configuration switches web pages on (**[web] enabled = true**, with Chromium and cage installed on the player; see the installation guide). Streams with copy protection (DRM, as on Netflix or Disney+) cannot be played.

## How it works
1. Tap a page in the list. It opens on the TV, and the **Touchpad** opens here.
2. Sign in and find the video: move the pointer on the TV, click, scroll and type with this device (see below). Videos that the page plays by itself, such as previews, are left alone.
3. Start the video you want, or just click it, then tap **Watch on the TV**. You can also press **▶** on the TV remote.
4. The player takes over. It plays the chosen video full screen or, if **Hand the stream to mpv** is set, plays its stream in mpv.

The chosen video is the one you started or clicked last; if there is none, it is the largest one on the page. Leaving full screen returns to step 2, so you can choose another video.

## Pages
Your pages (bookmarks) are stored on the player, so every paired device sees the same list. Tap a page to open it on the TV. Drag the handle to change the order. The menu changes a page, moves it to the top or removes it. **+** adds a page; the link button opens an address once without keeping it.

For each page you choose:
- **Full screen**: what happens when you start watching. **Automatic** presses the site's own full-screen button (found by its name), or else shows the video (or the frame it plays in) full screen. **Video** always shows the video itself full screen, without the site's controls. **Key** presses a key (some sites go full screen with **f**). **Button** clicks the element with the CSS selector you give, for sites where automatic detection finds nothing. **Off** leaves the page as it is.
- **Hand the stream to mpv**: the browser only finds the stream (HLS or DASH) of the chosen video and passes it to mpv, which plays it like a TV channel: more smoothly, and with the video settings for films (display mode, HDR, surround). Use this only where the site permits it. The page closes once mpv plays. Of the stream's qualities, the player takes the best one it can play smoothly: any size for HEVC, which the Pi decodes in hardware, and up to 1080p for other formats, such as H.264 (the player's configuration can set another limit: **[web] stream_limit**). With the video mode **Automatic**, the TV then switches to that quality's resolution and frame rate: a 1080p stream at 60 frames per second plays in 1080p at 60 Hz, and the TV scales it up instead of the player.
- **Start by itself**: the player takes over as soon as any video plays, without **Watch on the TV**. This suits pages that show only the video you want, with no previews.

## The touchpad
The page is shown only on the TV, with a mouse pointer. **Touchpad** (in Now playing, or the mouse button at the top of the tab) turns this device into a touchpad for it:
- **Move one finger** across the pad to move the pointer; faster strokes take it further. The pointer hides after a few seconds and reappears when you touch the pad.
- **Tap** to click where the pointer is (a sign-in button, a match, a field). If the click lands in a text field, the keyboard opens; for a password field the text is hidden.
- **Two fingers** scroll the part of the page under the pointer, up and down or sideways (a row of matches). A flick scrolls on and slows down; touching the pad stops it.
- **Press and hold** until the device vibrates, then move: the button stays pressed, to drag a slider or a seek bar.
- **Type** in the field below the pad. The text goes to the field you clicked on the page, and **Enter** sends the form.
- The buttons below: back, reload, the page's size (**−**, **+**, and the percentage, which returns to the default size), Enter, delete a character, the arrow keys, Tab, Esc, and full screen on or off.
- **The page's size**: on a TV, pages drawn as on a computer screen look small from the sofa, so the player shows them larger to begin with (125 % in 1080p, 250 % in 4K; **[web] zoom** in the configuration sets another default). **+** and **−** change the size like zooming in a desktop browser: the page arranges itself anew, and the browser remembers the size for each site.
- At the top: **Watch** (until the player has taken over) and the link button, which opens another address in the same browser.

Sign-ins and cookies stay in the player's browser, so you usually sign in only once. The browser does not offer to translate pages or to save passwords and addresses, and sites cannot ask to show notifications: such questions would appear outside the page, where the pointer cannot reach them.

## While a page is open
[Now playing](now-playing) shows the page's name and its state. While you are choosing, it offers **Watch on the TV** and the **Touchpad**. Once the player has taken over, it offers the **Touchpad** and:
- **Play/Pause** of the video, **Stop** (closes the page) and the volume.
- **Full screen** on or off.

The TV remote also works (HDMI-CEC). The **arrows** and **OK** move through the page and press what is selected. **Back** or **Exit** leaves full screen (or goes back a page). **▶** starts watching while you are choosing; otherwise **play**, **pause** and **stop** work as usual. **CH+**/**CH−** scroll by a screen.

As with a film, opening a page ends what is playing: music pauses, and a film, TV channel or radio station stops. When the TV is switched off (or shows another input), the page closes. When it comes back on, the player opens the page again if **When the TV comes back on** is set to *What was on* (or to live TV while the player has no live TV; see [Settings](settings)).
