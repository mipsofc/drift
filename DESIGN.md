# Drift design guide

Drift is a quiet, dark desktop browser. Use Helium, Firefox, and Linear as references for density and hierarchy. Apply Apple design principles for typography, spacing, feedback, and motion in a way that feels right on Windows. Preserve Drift’s own artwork and behavior. Use the reference apps for ideas, not as templates.

## Visual foundations

- Use the system typography already in Drift. On Windows, prefer Segoe UI Variable or Segoe UI. Keep body text compact and readable and use weight and spacing to establish hierarchy.
- Use neutral charcoal surfaces. Current anchors are frame `#202225`, canvas `#17191b`, control `#282b2f`, and raised `#303338`. Text is `#eff0f2`, with `#aaafb6` for secondary text. Use white for primary actions and control accents, with neutral fills for everyday selection and focus.
- Use shared radii. Controls and input fields use `--radius-control` (8 px). Dialogs and the content viewport use `--radius-panel` (13 px). Icon cells can be tighter. Reserve circular shapes for avatars, swatches, and other controls whose function calls for them.
- Use changes in surface color for separation and keyboard focus. Avoid visible outlines, rings, and box borders on controls or dialogs. Use quiet dividers where a list benefits from them. Avoid gradients, glass, decoration, and gratuitous shadows.
- Use Drift’s custom controls and in-app dialogs with semantic buttons, labels, and accessible names. File selection may use the operating system’s picker when required.

## Browser chrome and icons

- Keep the tab strip dense, with restrained active and hover states. Support side and top tabs. A new tab uses Drift’s app icon. Website tabs use real favicons, with a letter as a fallback. Cache loaded favicons and page titles locally.
- Keep Back, Forward, Reload, Search, and Home on a common 20 px icon grid and align their hit areas. Home belongs beside the tabs and returns the current tab to Drift’s new-tab page.
- Standard mode keeps its dedicated toolbar. In compact minimal mode, reveal the address field in the tab strip for top tabs and in the rail’s toolbar row for side tabs. Keep the top inset tight. The address and search fields must stay editable and selectable.
- Use rounded caps, joins, and consistent optical weight for interface glyphs. Appearance offers Outline and Filled. Use a visibly heavier rounded stroke in Filled mode for glyphs without a solid shape, such as arrows, plus signs, and close icons. Check that neither mode hides the glyph. Brand artwork and favicons retain their original shapes.
- A loaded website uses the same rounded viewport as the new-tab page. Apply that radius to the native webview and its split panes as well as the frontend. Restore the clip after exiting fullscreen and preserve the space for Settings and menus.

## New tab and shortcuts

- Place the local date and time above a short greeting, centered over the search field and shortcuts. Appearance lets users switch the greeting to the Drift wordmark and blur the wallpaper independently of the controls. Keep secondary controls quiet. The search glyph should be clearly legible. Prevent selection of interface labels without blocking text editing or selection on sites.
- Shortcuts and the icon-only add control are 36 px tall. Use a 21 px favicon slot and a centered 18 px plus. Give plus-only buttons a tooltip and an accessible name. Show actual favicons directly on the shortcut surface, with no separate tile behind the image.
- After a brief hover, crossfade the favicon into the remove control in the same slot. Also reveal removal on keyboard focus. Do not reserve space for a trailing delete control. Confirm removals in an in-app dialog before applying them.
- In Add shortcut, ask for the website address first. Try the page title and favicon automatically. Mark the name optional, leave the name field editable, and allow custom artwork. Prefer an explicit name and custom icon if supplied. Fall back to a readable hostname and a letter if metadata is unavailable. Keep the dialog and its fields borderless.

## First-run setup

- Let users start browsing with the defaults or choose their tab position, search engine, new-tab background, greeting, and history preference in one screen. Reflect appearance and search changes in the new-tab preview. Keep bookmark import available from setup.

## Settings, history, and feedback

- Use a two-pane settings layout with a clearly selected section, a dark inset content pane, and a visible close action. Use wallpaper thumbnails, 30 px sidebar rows with 2 px gaps, compact content rows, and custom segmented controls where the choices fit.
- History lists dated sites and searches, allows reopening them, and prompts before clearing the list. Use a clear empty state.
- Add a short fade or an appropriate transition when controls or panels appear. Keep motion smooth and interruptible. Favor roughly 120–160 ms for small state changes and around 200 ms for panels. Respect reduced motion. Hover timing that prevents accidental actions should still work when animations are disabled.
- Keep visible keyboard focus through filled states, preserve familiar keyboard shortcuts, and check narrow windows. Verify icon variants, hover and focus behavior, native viewport clipping, and the production build when changing those surfaces.
