# mirt-core visual identity

> 🇬🇧 **English** · 🇫🇷 [Français](../branding.md)

![mirt-core visual identity board](../assets/branding/mirt-brand-board.svg)

## Core idea

The “Canopy” identity combines the precision of a Rust library with a living
structure that grows. The symbol shows two independent roots sharing a
descendant before branching again: this merge is not a diamond because the
roots are incomparable. It is a direct representation of a multitree.

**The Gorgone**, inspired by [*Paramuricea clavata*](https://fr.wikipedia.org/wiki/Paramuricea_clavata),
is a smiling Mediterranean guardian. Her ochre fan, branches without
anastomoses and pink eight-tentacled polyps evoke marine trees and multitrees.
Her motto is **“Branches, not diamonds”**. She also raises awareness of this
vulnerable species without ever hiding information.

## Delivered files

| Asset | File | Use |
|---|---|---|
| Primary logo | [`mirt-logo.svg`](../assets/branding/mirt-logo.svg) | README, documentation and light backgrounds |
| Reverse logo | [`mirt-logo-reverse.svg`](../assets/branding/mirt-logo-reverse.svg) | Night backgrounds and dark photography |
| Standalone symbol | [`mirt-mark.svg`](../assets/branding/mirt-mark.svg) | Favicon, avatar, compact interfaces |
| Mascot | [`gorgone-mascot.svg`](../assets/branding/gorgone-mascot.svg) | Guides, tutorials and community communication |
| Vector board | [`mirt-brand-board.svg`](../assets/branding/mirt-brand-board.svg) | Editable identity presentation |
| Social card PNG | [`mirt-social-card.png`](../assets/branding/mirt-social-card.png) | GitHub social preview, 1280 × 640 px |
| CSS tokens | [`mirt-palette.css`](../assets/branding/mirt-palette.css) | Reusing brand colors in interfaces |

Every SVG is self-contained: no scripts, linked images or external fonts. The
logo lettering and board text are outlined as vectors. Internal
`<use href="#polyp">` references stay within the same file.

## Palette

| Name | Hex | CSS token | Role |
|---|---|---|---|
| Night blue | `#16324F` | `--mirt-night` | Primary text, outlines, dark backgrounds |
| Canopy green | `#0F766E` | `--mirt-canopy` | Primary color, links and actions |
| Mint | `#DDF4EC` | `--mirt-mint` | Soft surfaces and highlights |
| Sap amber | `#F2B134` | `--mirt-sap` | Accent, roots and positive attention |
| Coral | `#C24838` | `--mirt-coral` | Alerts or secondary accent |
| Cloud white | `#F7FAF9` | `--mirt-cloud` | Main background and text on dark backgrounds |
| Slate | `#52677A` | `--mirt-slate` | Secondary text and captions |

### Accents reserved for the Gorgone

| Name | Hex | CSS token | Role |
|---|---|---|---|
| Gorgone ochre | `#D98E32` | `--mirt-gorgone` | Trunk and branches, from the reference photo |
| Polyp pink | `#F4A7B9` | `--mirt-polyp` | Polyps, corallites and cheeks |

These two accents belong to the mascot and do not replace the seven functional
colors.

After including `mirt-palette.css`:

```css
.card {
  color: var(--mirt-night);
  background: var(--mirt-cloud);
  border-color: var(--mirt-mint);
}

.card a {
  color: var(--mirt-canopy);
}
```

### Contrast and accessibility

| Text / background | Ratio | WCAG level |
|---|---:|---|
| Night / Cloud | 12.47:1 | AAA |
| Cloud / Night | 12.47:1 | AAA |
| Night / Mint | 11.37:1 | AAA |
| Canopy / Cloud | 5.21:1 | AA |
| Cloud / Canopy | 5.21:1 | AA |
| Night / Sap | 6.93:1 | AA |
| Coral / Cloud | 4.67:1 | AA |
| Slate / Cloud | 5.59:1 | AA |

These pairs are suitable for normal text. Do not use Sap, Mint or Cloud for
normal text on a Cloud background. Never communicate an error through color
alone: always add an icon or a label.

## Logo

- Keep clear space around the logo equal to the diameter of one root node.
- Minimum widths: 140 px for the full logo, 24 px for the symbol.
- Use `mirt-logo-reverse.svg` on Night; do not invert the colors yourself.
- Do not stretch, rotate, rearrange, add shadows or recolor the logo.
- For a very small favicon, use only `mirt-mark.svg`.

## The Gorgone

- Reserve the Gorgone for guides, examples, release notes, community spaces and
  Mediterranean awareness materials.
- Recommended minimum width: 96 px; preserve the transparent SVG.
- Do not place her in error messages, benchmarks or technical diagrams.
- Do not change her expression, colors or eight tentacles per polyp.
- Do not add loops or diamonds between branches.

## Typography

Use **Inter** for editorial materials, with `system-ui` and sans-serif as
fallbacks. Reserve a monospace font for code. The delivered SVGs require no
font installation.

## GitHub social preview

In **Settings → General → Social preview**, upload
[`mirt-social-card.png`](../assets/branding/mirt-social-card.png). The PNG is
exported at 1280 × 640 px from the vector board.

## License and references

The original illustrations and lettering are provided under the project’s MIT
license. The mascot is an original vector creation inspired by the
[*Paramuricea clavata* reference](https://fr.wikipedia.org/wiki/Paramuricea_clavata)
and a photograph supplied for the project; the photograph is not redistributed.
The board uses outlines from Inter (SIL OFL); no font file is redistributed.
