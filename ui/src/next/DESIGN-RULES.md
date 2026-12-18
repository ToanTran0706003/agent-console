# Desktop design rules

Use the scoped token sheet in every pane and portal. Update the contract, tokens and designRules.test.ts together before introducing a scale step.

## Geometry in CSS pixels

Use a 4 px grid. Normal spacing is 0, 4, 8, 12 or 16. Rows are 32 high, flush square tabs and toolbars 36, icon buttons 28, small and normal buttons 28 and 32, dialog fields 36, icons 12, 14 or 16, footer 24 and rails 264 left and 256 right. The destination rail uses 15 px icons. Window controls are 46 wide (184 total), close targets 20 and tabs at most 200. Use the named radii: control 8, card 11, pane 13, window 16. Pane insets and gaps are 6 px. Use 1 px decorative dividers and outer seams, expanding the seam target 4 each side. Align labels and values on the baseline, center icons optically, use one left edge per column and the same 16 px inset in every pane.

Use one thin scrollbar theme in tokens.css for every scroll area, including portals. In WebView2 use an 8 px transparent track without arrow buttons. The thumb uses mute, soft on hover and ink while pressed, with the control radius. Keep the horizontal tab strip scrollable with its scrollbar hidden.

### D1 — optical samples

The reference used 2 for grouped controls, 6 for icon gaps, 10 for list insets, 14 for detail insets, 18 for title and footer alignment and 22 for the section break. Round those offsets to the nearest grid step within the closed scale. Keep heights separate from spacing. Use the named radii for new work. The sample 5 px close radius, 7 px padding, fractional text and 15 px dialog heading fall outside the scales. Use the control radius, grid padding, code and medium body styles respectively. Keep the final 36 px strip throughout.

### Look v2 tab strip

The approved look v2 strip uses a 36 px strip with 2 px gaps and padding 0 4 px 0 6 px. Pills are 26 px high, 96–200 px wide, with 8 px radius, padding 0 4 px 0 8 px and a 6 px gap between the mark, label and state dot. The state dot is 6 px. The close or pin slot is 16 × 16 px with a 5 px radius, and the new-tab and pane-actions buttons are 26 × 26 px. These values apply only to the tab strip.

The hover fill is 6% white. Active pills use `--active-tab` (8.5% white) in the focused pane with a 5% white inset hairline, and 5% white in the unfocused pane. The status dot uses the existing semantic tokens.

## Type

Use Geist, Segoe UI Variable Text, Segoe UI, sans-serif, with the user override. Fonts load locally; the Geist bundle is a follow-up, so the default currently uses installed Geist or the fallbacks. Body 13/20 regular 400 or medium 500. Never shrink body copy. Secondary metadata and footer use 12/16 at 400. Terminal text, branches, paths, commands and code use JetBrains Mono, Cascadia Mono, Consolas, monospace 13/20 at 400. Dialog headings use 16/24 at 500. Only integer font sizes are allowed. Use tabular lining figures in tables. Truncate long names with ellipsis and a full tooltip. Wrap essential instructions.

## Colour and motion

| Role | sRGB |
| --- | --- |
| Frame, base, pane, pop | #0e0e14, #0a0a0f, #14141c, #17171f |
| Panel, bar, raised | frame, frame, #16161e |
| Ink, soft, mute, faint | #ecebf2, #b3b1c0, #a09db0, #918ea2 |
| Rule, strong rule | white at 7%, 11% |
| Running, attention, done, error | #7ba8ff, #e8b45a, #5fd39a, #f07a7a |
| Added, removed, modified | #81b88b, #e07a6a, #e2c08d |
| Claude and Codex marks | #e07a4f, #b4a4f5 |

One colour, one meaning. Pair status with text or symbols. Agent colours identify the agent; use status colours for state and diff colours for changes. Text contrast must reach 4.5:1 including selected surfaces, and status graphics, controls, handles and focus 3:1. Use ink on primary backgrounds with frame text. Hover and fields mix 5% ink over the surface. Selection uses 7% white with an 11% white ring. Focus-visible uses a 2 px ink outline offset 1 px; the focused pane has its own running-blue glow. Use the named glows for active agent panes and waiting cards. Motion takes 150 or 200 ms with cubic-bezier(.22,1,.36,1); the seam delay is 120 ms. Reduced motion sets durations and delay to zero and disables transitions, animation, the running-dot pulse and smooth scrolling.

Use named layers only. Base 0, content 1, seam 2, chrome 5, floating 6, drop 19, insertion 20, drag 21, menu 30, overlay 40 and top notice 999. Only computed layout dimensions may be inline.

## Interaction and review

One action registry supplies name, icon, location, shortcut and command palette entry. Follow reading order with the keyboard. Protect terminal input and IME composition. Keep primary actions bottom right in dialogs. Confirm destructive actions in red with a safe default. Give every action hover, focus-visible, active, disabled and busy feedback. Disable repeat submission while busy. Every screen and list offers a next step for empty, loading, error and offline states, including retry after failure.

Run the guard and compare each screen with its reference at 100% and 150% in Vietnamese and English with sparse and long content. Capture all eight states. Check keyboard and palette coverage, truncation and tooltips, alignment, status, contrast, feedback and reduced motion.

Machines uses a fixed 80vh dialog within the existing overlay limit. The machine list and detail columns scroll independently. Machine actions are content-width, 32 high, with removal below a divider. The connection tabs are adjacent and 36 high.

### Chat reading lane and composer

The approved chat lane uses a 560 px comfortable width, 18 px gutters, 26 px top inset and 14 px turn spacing. User bubbles and the composer have 14 px radii; inline code has a 5 px radius. Tool rows use 26 px minimum height, 6 px side padding and matching negative margins. The composer details row has 22 px height, 11 px faint text, 6 px item radii and 10 px dividers. These geometry exceptions apply only to the listed chat selectors in the design guard. The composer placeholder and details text use the next palette's faint token.
