# Web pages

The Web tab. The player opens web pages on the TV, in its own browser (Chromium). This is for sites that stream live by themselves, such as football matches you have a subscription for. You sign in and choose the video on this device. The video then plays full screen on the TV, with its sound through the player's sound output.

**Note:** the tab is there only when web pages are switched on in the player's configuration (**[web] enabled = true**, with Chromium and cage installed on the player; see the installation guide). Streams with copy protection (DRM, as on Netflix or Disney+) cannot be played.

## How it works
- Tap a page in the list. It opens on the TV, and the **Touchpad** opens here.
- Sign in and find the video: move the pointer on the TV, click, scroll and type with this device (see below). Videos that the page plays by itself, such as previews, are left alone.
- Start the video you want, or click it, then tap **Watch on the TV**. You can also press **▶** on the TV remote.
- The player takes over. It plays the chosen video full screen or, if **Play outside the browser** is set for the page, plays it like a TV channel.

The broadcasters' Mediatheken (ARD, ZDF and others) work as pages too. Searching them is quicker in [Online videos](online) → **Mediatheken**, which plays their programmes straight away.

The chosen video is the one you started or clicked last. If there is none, it is the largest one on the page. Leaving full screen takes you back to choosing, so you can choose another video.

## Pages
Your pages are stored on the player, so every paired device sees the same list.
- Tap a page to open it on the TV.
- Drag the handle to change the order. A page's menu has **Edit**, **Move to the top**, **Move to the end** and **Delete**.
- **+** adds a page. The link button (**Open an address**) opens an address once, without keeping it.
- The magnifier at the top filters the list by name and address. While the list is filtered, the order cannot be changed.

For each page you choose:
- **Full screen**: what happens when you start watching. *Automatic* presses the site's own full-screen button (found by its name), or else shows the video (or the frame it plays in) full screen. *Video* always shows the video itself full screen, without the site's controls. *Key* presses a key (some sites go full screen with **f**). *Button* clicks the element with the CSS selector you give, for sites where automatic detection finds nothing. *Off* leaves the page as it is.
- **Play outside the browser**: the browser only finds the stream (HLS or DASH) of the chosen video, and the player plays it like a TV channel: more smoothly, and with the video settings for films (display mode, HDR, surround). Use this only where the site permits it. The page closes once the stream plays.
- **Start by itself**: the player takes over as soon as any video plays, without **Watch on the TV**. This suits pages that show only the video you want, with no previews.

When it plays a video outside the browser, the player takes the best of the stream's qualities that it can play smoothly: any size for HEVC, which the Pi decodes in hardware, and up to 1080p for other formats, such as H.264. The player's configuration can set another limit (**[web] stream_limit**). With **Display mode** set to *Auto* ([Settings](settings) → TV & video), the TV then switches to that quality's resolution and frame rate. For example, a 1080p stream at 60 frames per second plays in 1080p at 60 Hz, and the TV scales it up instead of the player.

## The touchpad
The page is shown only on the TV, with a mouse pointer. **Touchpad** (in Now playing, or the mouse button at the top of the tab) turns this device into a touchpad for it:
- **Move one finger** across the pad to move the pointer. Faster strokes take it further. The pointer hides after a few seconds and reappears when you touch the pad.
- **Tap** to click where the pointer is (a sign-in button, a match, a field). If the click lands in a text field, the keyboard opens. In a password field the text is hidden.
- **Two fingers** scroll the part of the page under the pointer, up and down or sideways (a row of matches). A flick keeps scrolling and slows down; touching the pad stops it.
- **Press and hold** until the device vibrates, then move: the button stays pressed, to drag a slider or a seek bar.
- **Type** in the field below the pad. The text goes to the field you clicked on the page, and **Enter** sends the form.
- The buttons below the pad: back, forward, reload, the page's size (**−**, **+**, and the percentage, which returns to the default size), Enter, delete a character, the arrow keys, Tab, Esc, and full screen on or off.
- At the top: **Watch** (until the player has taken over) and the link button, which opens another address in the same browser.
- Below the title: the address of the page shown. Tap it to change it and open the result, or copy it with the button next to it.
- **Back** goes to the previous page, but not past the first page opened; after that, a window the site opened closes. **Forward** returns to where you went back from.

Sign-ins and cookies stay in the player's browser, so you usually sign in only once. Every paired device then uses these sign-ins too, so pair only devices whose users may use your accounts. The browser does not offer to translate pages or to save passwords and addresses, and sites cannot ask to show notifications, use a camera or microphone, or download files. Such questions would appear outside the page, where the pointer cannot reach them.

## The page's size
On a TV, pages drawn as on a computer screen look small from the sofa. So the player shows them larger to begin with: 125 % in 1080p, 250 % in 4K. **[web] zoom** in the player's configuration sets another default. **+** and **−** change the size like zooming in a desktop browser: the page arranges itself anew, and the browser remembers the size for each site.

## While a page is open
[Now playing](now-playing) shows the page's name and its state. While you are choosing, it offers **Watch on the TV** and the **Touchpad**. Once the player has taken over, it offers the **Touchpad** and:
- **Play/pause** for the video, **Stop** (closes the page), **TV off** and the volume,
- **Full screen** on or off.

The TV remote also works (HDMI-CEC):
- The **arrows** and **OK** move through the page and press what is selected.
- **Back** or **Exit** leaves full screen, or goes back a page.
- **▶** starts watching while you are choosing. Otherwise **play**, **pause** and **stop** work as usual.
- **CH+** and **CH−** scroll by a screen.

As with a film, opening a page ends what is playing: music pauses, and a film, TV channel or radio station stops. When the TV is switched off (or shows another input), the page closes. When it comes back on, the player opens the page again if [Settings](settings) → TV & video → **When the TV comes back on** is set to *What was on*. It does the same with *Live TV on the last channel* while the player has no live TV.
