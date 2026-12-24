# Fix: the Databases page's icons have their color

> Date: 2026-12-24 · Branch: `app-inline-styles`

## Problem

On the Databases page, the icon beside each server had no color behind it. In the light theme, the white symbol was invisible on the white card. Phase 19's X2 saw it on the Ubuntu VM; macOS and Windows use the same page, so it has been there since 0.21.0.

## Cause

`h()` in `crates/gui/ui/app.js` wrote `style` as an attribute. The page's policy (`style-src 'self'` in `tauri.conf.json`) ignores those. Styles set through the element's style object are allowed.

## Fix

`h()` now sets `style` through `el.style.cssText`. The policy stays as strict as it was.

## Checked

The app's page was served with the policy from `tauri.conf.json`, before and after the fix:

- **macOS's WebKit:** the three engines' icons were transparent and now have their colors, also while an engine downloads.
- **Chromium, light and dark:** the same. The policy blocked 17 styles on the way to the New project sheet and through its templates, and now blocks none.
- **The New project sheet** has the only other inline style (`min-width`), which works now too. Its header has the same size as before for all 15 templates.

Not checked: the built app itself, on any system.
