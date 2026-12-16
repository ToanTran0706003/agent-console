# Desktop design rules

Use the scoped token sheet in every pane and portal. Update the contract, tokens and designRules.test.ts together before introducing a scale step.

## Geometry in CSS pixels

Use a 4 px grid. Normal spacing is 0, 4, 8, 12 or 16. Rows are 32 high, flush square tabs and toolbars 36, icon buttons 28, small and normal buttons 28 and 32, dialog fields 36, icons 12, 14 or 16, footer 28 and rails 264 left and 256 right. Window controls are 40 wide, close targets 20 and tabs at most 200. Use the small control radius 4 and large container radius 8. Dialog corners are 8. Use 1 px decorative dividers and seams, expanding the seam target 4 each side. Align labels and values on the baseline, center icons optically, use one left edge per column and the same 16 px inset in every pane.

Use one thin scrollbar theme in tokens.css for every scroll area, including portals. In WebView2 use an 8 px transparent track without arrow buttons. The thumb uses mute, soft on hover and ink while pressed, with the control radius. Keep the horizontal tab strip scrollable with its scrollbar hidden.

### D1 — optical samples

The reference used 2 for grouped controls, 6 for icon gaps, 10 for list insets, 14 for detail insets, 18 for title and footer alignment and 22 for the section break. Round those offsets to the nearest grid step within the closed scale. Keep heights separate from spacing. Replace the sample 7 and 12 px radii with 4 and 8. The sample 5 px close radius, 7 px padding, fractional text and 15 px dialog heading fall outside the scales. Use the control radius, grid padding, code and medium body styles respectively. Keep the final 36 px strip throughout.

## Type

Use installed fonts only. Never download fonts. Local Hanken Grotesk, Segoe UI Variable Text, Segoe UI, sans-serif. Body 13/20 regular 400 or medium 500. Never shrink body copy. Secondary metadata and footer use 12/16 at 400. Code uses Cascadia Mono, Consolas, monospace 13/20 at 400. Dialog headings use 16/24 at 500. Only integer font sizes are allowed. Use tabular lining figures in tables. Truncate long names with ellipsis and a full tooltip. Wrap essential instructions.

## Colour and motion

| Role | sRGB |
| --- | --- |
| Frame, pane, selected tab | #0c0e11 |
| Panel, bar, popover, raised | #13161a, #191c21, #1b1e24, #2c313a |
| Ink, soft, mute, decorative rule | #dce0e5, #b2b8c2, #8b929d, #252930 |
| Attention, running, success or added, danger or removed | #dec184, #8fae7c, #a1c181, #dc868b |
| Claude and Codex marks | #d97757, #e6e8ec |

Pair status with text or symbols. Reserve these colors for meaning. Text contrast must reach 4.5:1 and controls, handles and focus 3:1. Use soft on raised and selected surfaces. Use ink on primary backgrounds with frame text. Hover and fields mix 5% ink over the surface, pressed and selected 9%. Focus-visible uses a 2 px ink outline offset 1 px. Chevron and drop preview take 140 ms, drop uses cubic-bezier(.22,1,.36,1), seam takes 160 ms after 120 ms. Reduced motion disables transitions, animation and smooth scrolling.

Use named layers only. Base 0, content 1, seam 2, chrome 5, floating 6, drop 19, insertion 20, drag 21, menu 30, overlay 40 and top notice 999. Only computed layout dimensions may be inline.

## Interaction and review

One action registry supplies name, icon, location, shortcut and command palette entry. Follow reading order with the keyboard. Protect terminal input and IME composition. Keep primary actions bottom right in dialogs. Confirm destructive actions in red with a safe default. Give every action hover, focus-visible, active, disabled and busy feedback. Disable repeat submission while busy. Every screen and list offers a next step for empty, loading, error and offline states, including retry after failure.

Run the guard and compare each screen with its reference at 100% and 150% in Vietnamese and English with sparse and long content. Capture all eight states. Check keyboard and palette coverage, truncation and tooltips, alignment, status, contrast, feedback and reduced motion.

Machines uses a fixed 80vh dialog within the existing overlay limit. The machine list and detail columns scroll independently. Machine actions are content-width, 32 high, with removal below a divider. The connection tabs are adjacent and 36 high.
