# Design

How Keela looks. Follow these rules for any design work in this repository, whether by a
person or an agent. Keela has its own brand, separate from Krabb's, because it belongs to no
single agent.

The character is precise and calm: few colors, plain shapes on a grid, and room around them.

## Table Of Contents

- [Logo](#logo)
- [Colors](#colors)
- [Contrast](#contrast)
- [Type](#type)
- [Shape](#shape)
- [Plans And Status](#plans-and-status)
- [Terminal](#terminal)
- [Assets](#assets)
- [Don't](#dont)
- [Known Gaps](#known-gaps)

## Logo

- The mark, Arc, is a K made of a straight stem and two quarter circles that open from one
  point. Both arcs share one radius, and the stem and the arms have the same thickness.
- The wordmark is `keela` in Albert Sans SemiBold, lowercase, with letter-spacing `-0.03em`.
  Its tallest letters reach the mark's top edge, and both sit on the same baseline. The SVGs
  hold it as outlines, so no font is needed to render them.
- Keep clear space around the logo at least equal to the stem's width.
- Use the mark alone from 16 pixels up, and the full logo from 20 pixels of height.

## Colors

| Name | Hex | Use |
| --- | --- | --- |
| Deep Sea | `#0A5C55` | Brand color: the logo, links, and main actions on light grounds, and large fills. |
| Mint | `#6AD3C4` | The same roles on dark grounds. Never on light ones. |
| Middle | `#2C9186` | Charts, borders, and large shapes. Never small text on light grounds. |
| Tint | `#E3F0EE` | Quiet fills on light grounds, such as labels. |
| Abyss | `#0C1A19` | Dark ground, instead of pure black. |
| Ink | `#17201F` | Text on light grounds. |
| Slate | `#56615F` | Secondary text on light grounds. |
| Mist | `#A9B6B4` | Secondary text on dark grounds. |
| Foam | `#F2F6F5` | Text on dark grounds. |
| Paper | `#F7F9F9` | Light ground, with white for raised surfaces. |

One accent is enough. Interfaces follow the system's light or dark setting.

## Contrast

Text must reach 4.5:1 against its background, and large text and meaningful shapes 3:1.
Ratios are rounded down.

| Pair | Ratio | Verdict |
| --- | --- | --- |
| Deep Sea on white | 7.8:1 | Text allowed. |
| Deep Sea on Paper | 7.4:1 | Text allowed. |
| Deep Sea on Tint | 6.7:1 | Text allowed. |
| White on Deep Sea | 7.8:1 | Text allowed. |
| Mint on Abyss | 9.9:1 | Text allowed. |
| Ink on Paper | 15.7:1 | Text allowed. |
| Slate on Paper | 6.0:1 | Text allowed. |
| Foam on Abyss | 16.3:1 | Text allowed. |
| Mist on Abyss | 8.5:1 | Text allowed. |
| Middle on white | 3.8:1 | Large text and shapes only. |
| Mint on white | 1.7:1 | Never. |

## Type

- **Albert Sans** for headings and text: SemiBold for headings, Regular for text, and Medium
  for controls and labels.
- **DM Mono** for code, commands, and file names.
- Headings use letter-spacing `-0.03em` and a line height near 1.05. Text uses 1.5 or more.

Both fonts are under the SIL Open Font License. Serve them from Keela's own site, never from a
third party.

## Shape

- Corners are 12 pixels on cards, code, and controls. Small labels are fully rounded.
- Separate surfaces with a one-pixel line or a change of ground, not with shadows.
- Controls are at least 44 pixels tall.

## Plans And Status

A plan's colors carry meaning, so they stay apart from the brand color:

| Meaning | Mark | On Dark |
| --- | --- | --- |
| Added | `+` | `#86DC8C` |
| Changed | `~` | `#F3CC6B` |
| Removed | `-` | `#FF9F94` |

- Always show the mark and the word with the color. Deep Sea and the green for added are close,
  so color alone never tells them apart.
- In a terminal, use its own green, yellow, and red, and write every line so it reads without
  color.

## Terminal

[COPYWRITING.md](COPYWRITING.md#terminal-text) says how the text is laid out. The code is in
`keela/src/look.rs`, and every command takes its titles and trees from there. The questions are in
`keela/src/agree.rs`.

| What | Look |
| --- | --- |
| Titles, with their `▌` | Bold Middle, `#2C9186` |
| The banner, `✓`, `›`, and commands in a next step | Bold Middle |
| The lines of a tree, checksums, places in a source, and `[y/N]` | Dim |
| Names of things in a list, and what is wrong | Bold |
| `+ add`, `~ change`, `- remove` | The terminal's own green, yellow, and red |
| `! drift` | The terminal's own magenta |
| The code of a mistake, the mark below it, and `✗` | The terminal's own red |
| `Warning` | The terminal's own yellow |

- Middle is readable on dark and on light grounds, so nothing asks a terminal for its theme. It is
  bold there, and always comes with a sign of its own, because its contrast on white is below that for
  small text.
- A terminal gets that exact color only when `COLORTERM` says that it knows all colors, or on Windows.
  Every other one gets the nearest of the 256 standard colors, number 30 (`#008787`), because an older
  terminal may misread the exact one.
- Other text keeps the color of the terminal. Never set it to white, black, or a gray.
- The banner is the name in the letters of ANSI Shadow. It stands above the help of `keela` alone,
  and only in a terminal with at least 40 columns.
- Colors go away in a pipe, with `NO_COLOR`, and with `TERM=dumb`. Titles, trees, and marks stay.

## Assets

Brand files live in `keela-assets/brand/`. SVGs in `svg/` are the sources, and PNGs in `png/`
are exports for places that need raster images. Each PNG has the SVG's name plus its size.

| Asset | File | Use |
| --- | --- | --- |
| Logo, light | `keela-logo-on-light` | White, Paper, and other light grounds. |
| Logo, dark | `keela-logo-on-dark` | Abyss and other dark grounds. |
| Mark, green | `keela-mark-green` | The default mark alone, on light grounds. |
| Mark, mint | `keela-mark-mint` | The mark alone on dark grounds. |
| Mark, ink | `keela-mark-ink` | Single color on light grounds. |
| Mark, white | `keela-mark-white` | Single color on Deep Sea, dark grounds, or photos. |
| App icon | `keela-app-icon` | White mark on a rounded Deep Sea square. |
| Avatar | `keela-avatar` | The same without rounded corners, for sites that crop it. |
| Social preview, light | `keela-social-preview-light` | Repository preview and README cover. |
| Social preview, dark | `keela-social-preview-dark` | Alternative for dark contexts. |

## Don't

- Don't use Krabb's coral, its hooked K, or Pinch for Keela.
- Don't stretch, outline, rotate, or add effects to the mark, or close the gap beside the stem.
- Don't use gradients, glows, or emoji.
- Don't show a vendor's logo as if Keela belonged to it.

## Known Gaps

- The status colors for light grounds are not chosen yet.
- There is no small mark redrawn for 16 pixels. The current one stays readable there.
- The site and the editor themes have no design yet.
