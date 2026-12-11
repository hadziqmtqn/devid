# Fix: hints drawn in the page instead of native tooltips that stayed on screen

> Date: 2026-12-11 · Branch: `gui-no-native-title`

## The problem

The owner saw small tooltips from Devid's window left on screen, over every app on the Mac.

- **The cause:** the app set about 40 `title` attributes: icon buttons (Details, Log, Back), chips (Isolated, Shared, On demand), long paths, and the reasons on disabled menu items.
- **Native windows:** WKWebView doesn't draw a `title` in the page. It hands it to AppKit, which shows it as a native tooltip: a small window of its own, outside the web view.
- **When it stays:** if a redraw removes the element under the mouse, the tooltip can stay on screen. The status poll redraws every 2 s and commands every second. It can also stay when the window goes to the back while the tooltip shows. Nothing in the page can close that window afterward.

## The fix

- **`h()` in `crates/gui/ui/app.js`** no longer sets `title`:
  - it keeps the text as `data-hint`;
  - it adds the text as `aria-description` unless the `aria-label` already says the same.
  - An `<iframe>` keeps its `title`, which names the frame and shows nothing.
- **The hints block** draws a hint in the page:
  - it appears after 600 ms over the element;
  - it uses the same `.dv-tooltip` box as the (?) tooltips, through the shared `tooltipAt()`;
  - it closes when the mouse moves off or leaves the window, on a click, a key, a scroll, when the window loses focus or is hidden, and when its element leaves the page.
  - Unlike a (?) tooltip, a hint never holds back a redraw.
- **Disabled controls:** WebKit may send a disabled control no mouse events. So `[data-hint]:disabled` gets `pointer-events: none` in `app.css`, and `hintAt()` finds the control by its box inside the element under the mouse. This keeps reasons such as "The main account stays" visible.

## Checked

- `node --check` on `app.js`.
- A test page with `h()` and the hints block, driven in Chrome:
  - no `title` attribute is left;
  - the hint shows on hover;
  - it is gone right after a redraw under the mouse;
  - a disabled button's reason shows.
- Not checked: WebKit itself. Mouse events sent from a script didn't reach a test WKWebView, so the owner's try in Devid.app is the WebKit check.
