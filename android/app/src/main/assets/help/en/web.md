# Web pages

The Web tab. The player opens web pages full screen on the TV, in its own browser (Chromium): for sites that stream live themselves, such as football matches you have a subscription for. You sign in and choose with this device; the page plays on the TV, with its sound through the player's sound output.

**Note:** the tab is there only when the player's configuration switches web pages on (**[web] enabled = true**, with Chromium and cage installed on the player; see the installation guide). Streams with copy protection (DRM, as on Netflix or Disney+) do not play.

## Pages
Your pages (bookmarks), stored on the player, so every paired device sees the same list. Tap a page to open it on the TV. Drag the handle to change the order; the menu changes a page, moves it to the top or removes it. **+** adds a page, the link button opens an address once without keeping it.

For each page you choose:
- **Full screen**: what happens once the video plays. **Automatic** presses the site's own full-screen button (found by its name), or else shows the video (or the frame it plays in) full screen. **Video** always shows the video itself full screen, without the site's controls. **Key** presses a key (some sites go full screen with **f**). **Button** clicks the element with the CSS selector you give, for sites where the automatic way finds nothing. **Off** leaves the page as it is.
- **Hand the stream to mpv**: the browser only finds the page's stream (HLS or DASH) and passes it to mpv, which plays it like a TV channel: smoother, with the video settings of films (display mode, HDR, surround). Use this only where the site allows it; the page closes once mpv plays.

## The page on this device
**Page on this device** (in Now playing, or the hand button at the top of the tab) shows the page as it looks on the TV, refreshed a few times a second:
- **Tap** the picture to click there (a sign-in button, a match, a field).
- **Swipe** up or down to scroll.
- **Type** in the field below: the text goes to the field you tapped on the page; **Enter** sends the form.
- The buttons below: back, reload, Enter, delete a character, the arrow keys, Tab, Esc, and full screen on or off.
- The link button at the top opens another address in the same browser.

Sign-ins and cookies stay in the player's browser, so you usually sign in only once.

## While a page is open
[Now playing](now-playing) shows the page's name and what it shows, with:
- **Play/Pause** of the page's video, **Stop** (closes the page) and the volume.
- **Full screen** on or off.

The TV remote works too (HDMI-CEC): the **arrows** and **OK** move through the page and press what is selected, **Back** or **Exit** leaves full screen (or goes back a page), **play**, **pause** and **stop** work as usual, **CH+**/**CH−** scroll by a page.

Like a film, a page ends what plays: music pauses, a film, TV channel or the radio ends. When the TV is switched off (or shows another input), the page closes; when it comes back on, the player opens the page again if **When the TV comes back on** is set to *What was on* (or to live TV while the player has no live TV; see [Settings](settings)).
