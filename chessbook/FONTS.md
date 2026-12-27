# Chess fonts

How ChessBook Studio uses chess fonts, what it knows about them, and what it
does not.

---

## How a chess font makes a board

A diagram font maps ordinary characters to board squares. Type
`tMvWlVmT` in Chess Merida and you get the eighth rank of the opening
position. Each family chooses its own mapping, so a character map that is right
for one font renders another as gibberish.

The mapping is not guessed here. `chessbook/tools/derive_font_profile.py` reads
the font file, renders every character, and works out what each one is:

* **empty squares** — a character that renders nothing is the light square; one
  that fills its cell with even shading is the dark square;
* **frame characters** — a glyph whose ink lies along one edge is that edge; one
  whose ink sits in a corner is that corner. Corners are then paired with edges
  by *seam continuity*: the top-left corner is whichever candidate's ink lines
  up with the top edge's. Ranking by ink weight alone pairs a thin edge with a
  medium corner and the frame comes out with a step in it;
* **pieces** — checked against the four properties the shared convention
  guarantees, rather than matched against a reference font. Cross-font glyph
  correlation was tried first and does not work: an outline white piece and a
  filled black one share almost no ink, so a rook fails to match a rook.

Run it against any font:

```bash
python chessbook/tools/derive_font_profile.py "MyChessFont.ttf" --write
python chessbook/tools/derive_font_profile.py --all      # everything installed
```

## The symbol cmap trap

Older chess fonts — Merida, Motif, Kingdom and most of the Marroquín family —
map their glyphs at U+F020 rather than U+0020. Two things follow:

1. Loading such a font normally renders **nothing at all**, silently. FreeType
   needs `encoding="symb"`. Profiles record this as `symbol_encoded`.
2. Subsetting must translate the character set into the font's own address
   space, and the subset must then be given a plain Unicode cmap — otherwise CSS
   addressing it with ordinary characters finds no glyph and the reader
   substitutes a text font, which is exactly the failure the font mode exists to
   avoid. `render/fontembed.py` rebuilds the cmap after subsetting for this
   reason.
3. A cmap is decompiled as a unit, so **one** malformed subtable costs the whole
   character map. Chess Millennia-D and -L each carry a broken Windows subtable
   beside a sound Macintosh one; both are read subtable by subtable and the
   broken one skipped, which is the difference between those fonts working and
   the book build stopping.

## What subsetting saves

Measured by `chessbook/tools/font_benchmark.py` over the seventeen profiles,
weighing both fonts as the EPUB delivers them — deflated inside the container,
which is the only size a reader ever downloads:

| | Saving |
|---|---|
| Shipped configuration (42 characters) | **32-67%**, 52% typical |
| Absolute floor (26 squares, no frame) | 39-69%, 54% typical |

**The 70-90% quoted for subsetting text fonts does not apply and cannot be
reached.** A text font keeps sixty glyphs out of three thousand; a chess font
keeps forty out of a hundred, and the forty kept are the board glyphs that
carry nearly all the outline weight while the ones discarded are ASCII letters,
which are cheap. The floor row above is what proves it: even subsetting below
what any real diagram can use tops out at 69%.

WOFF was measured and rejected. It is a zlib-compressed sfnt, so inside the
EPUB's own zip it has nothing left to give and still pays for its wrapper —
**3% worse** than letting the container compress the plain font itself.

TrueType hinting is dropped. It tunes stem alignment on a pixel grid at text
sizes; a diagram glyph is set at roughly 2em and e-readers grey-scale
antialias rather than following instructions. Outlines are byte-identical
before and after, which a test checks for every character of every profile.

## Figurines in a chess font

Setting `figurine_font` gives the Informator look: the piece at the head of a
move is drawn by the chess font rather than by the Unicode symbol.

**The letter stays in the text and the font moves instead.** The character that
draws a knight in Chess Merida is a lowercase `n`, so putting it in the markup
would leave the document reading `nf3` — searching the book for the move finds
nothing, copying a line out pastes gibberish, and a screen reader says "en eff
three". So the book prints `Nf3` and embeds a second, six-glyph subset (about
3.5 KB) whose cmap is re-addressed to reach the knight from `N`.

That subset is built **per notation language**, because the letters collide:
`R` is a rook in English and a rei in Portuguese. Russian and Dutch each drop
one piece — Russian writes the king `Кр`, which is two characters and cannot be
a cmap entry, and Dutch has no letter for the pawn — and those pieces simply
stay as letters.

The subset is the same typeface travelling in the same book, so it raises the
same licence question as the diagram font, and the validator asks it.

## What is known about the installed fonts

Derived on 2026-07-31 from 42 chess fonts. **17 follow the Marroquín
convention** and have validated profiles:

Chess 7, Chess Adventurer, Chess Alfonso-X, Chess Cases, Chess Condal,
Chess Harlequin, Chess Kingdom, Chess Leipzig, Chess Line, Chess Lucena,
Chess Magnetic, Chess Maya, Chess Mediaeval, Chess Millennia-D,
Chess Millennia-L, Chess Motif, Chess Merida.

Each carries two frame weights (`thick` and `thin`).

**Chess Alpha** has a map of its own, which `derive_font_profile.py` tries on the
fonts that do not follow the convention, and a profile since 2026-12-26. Its
frame weights are the same two.

**Fonts that need their own map**, confirmed both by the structural test and by
rendering the opening position:

| Font | What it is |
|---|---|
| Fritz, FigurineCB TimeSP | ChessBase's own scheme. Renders as literal text. |
| OpenChessFont | Piece glyphs only — a figurine font, not a diagram font. |
| Chess SSi/SSK/TFB, Seeder Chess, X-prefixed fonts | No shaded dark square, so no diagram. |

## Licensing

The application embeds whatever font a book asks it to. Whether you may
*distribute* a book containing a given font is between you and that font's
licence.

| Font | Status |
|---|---|
| Fritz, FigurineCB TimeSP | ChessBase's. Confirm your licence before distributing. |
| Chess Merida, Chess Cases and the rest of the Marroquín family | Freeware for use; redistribution inside a book is worth confirming with the author. |
| Chess Alpha 2 | Eric Bentzen, freeware. |
| OpenChessFont | Open licence. |

Profiles record a `license` field. It is metadata, not a gate.

Two practical notes. A font is only embedded if it is **installed on the machine
doing the build** — profiles describe an encoding, they do not contain outlines.
And if the font cannot be found or subset, the build does not fail: in
`font-with-svg-fallback` mode it falls back to SVG everywhere and reports why in
`BuildResult.warnings`.

## Choosing a diagram mode

| Mode | Ships | Use when |
|---|---|---|
| `svg` | One SVG per unique position | Default. Renders everywhere, no font needed. |
| `font` | Text plus one embedded font | You control the reader, or the book is font-heavy and size matters. |
| `font-with-svg-fallback` | Both, CSS chooses | Publishing to unknown readers and you want the font look where it works. |

Measured on 200 unique positions: SVG 1000 KB, font 220 KB — **4.5× smaller**.
The font is a fixed cost paid once; each diagram then costs about 150 bytes
instead of 3 KB.

The comparison inverts when a book repeats the same position many times, because
SVG diagrams are deduplicated by content and inline font diagrams are not. An
openings book returning to the same tabiya can be smaller in SVG.

## Adding a font

1. Install the font.
2. `python chessbook/tools/derive_font_profile.py "Your Font.ttf" --write`
3. If it reports `--` rather than `ok`, it does not follow the shared
   convention; the notes say which check failed. Write the `squares` map by hand
   into the generated JSON and re-run to confirm the frame.
4. User profiles live in `~/.chessbook/fontprofiles/` and take precedence over
   the shipped ones, so a shipped profile can be corrected without patching the
   application.
