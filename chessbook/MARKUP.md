# The markup contract

Every book ChessBook Studio produces uses these class names and attributes.
**They are frozen.** Templates restyle them freely; nothing renames them.

Two reasons this matters. A book already published cannot have its CSS updated,
so a renamed class silently breaks the reader's copy. And the `data-*`
attributes are what let the application read a finished book back into a game
model — a book that lost them would be a dead end, editable only as prose.

If you are writing your own stylesheet, this page is the whole API.

---

## Structure

```html
<section class="cb-game" id="game-012" data-eco="C67" data-result="1/2-1/2">
  <header class="cb-game-header">…</header>
  <div class="cb-moves">…</div>
  <p class="cb-result">½-½</p>
</section>
```

| Class | Element | What it is |
|---|---|---|
| `cb-game` | `section` | One complete game. `data-eco`, `data-result`. |
| `cb-game-header` | `header` | The block above the moves. |
| `cb-moves` | `div` | Everything from the first move to the last. |
| `cb-result` | `p` | The result, set on its own line. |

## Header

```html
<header class="cb-game-header">
  <p class="cb-game-number">12</p>
  <p class="cb-player cb-white"><span class="cb-elo">2882</span>
     <span class="cb-name">Magnus Carlsen</span></p>
  <p class="cb-player cb-black"><span class="cb-elo">2820</span>
     <span class="cb-name">Fabiano Caruana</span></p>
  <p class="cb-event">
    <span class="cb-event-name">Sinquefield Cup</span>
    <span class="cb-site">Saint Louis</span>
    <span class="cb-round">(7)</span>
    <time class="cb-date" datetime="2024-08-24">2024.08.24</time>
  </p>
  <p class="cb-opening"><span class="cb-opening-name">Ruy Lopez, Berlin</span>
     <span class="cb-eco">C67</span></p>
  <p class="cb-annotator">Notes by Anish Giri</p>
</header>
```

`cb-elo` comes before `cb-name` in the source because it is floated right;
putting it after would drop it to the following line in readers that ignore
floats. Any of these elements is omitted when the PGN has no value for it — a
missing tag never prints as `?`.

## Moves

```html
<p class="cb-line cb-mainline">
  <span class="cb-movenum">1.</span><span class="cb-move"
    data-uci="e2e4" data-fen="rnbq…/RNBQ… b KQkq - 0 1">e4</span>
  <span class="cb-move" data-uci="e7e5" data-fen="…">e5</span>
  <span class="cb-movenum">2.</span><span class="cb-move" data-uci="g1f3"
    data-fen="…"><span class="cb-piece" data-piece="N">♘</span>f3</span>
  <span class="cb-nag" data-nag="5">⁉</span>
</p>
```

| Class | What it is |
|---|---|
| `cb-line` | A run of moves. Always carries `cb-mainline` or `cb-variation`. |
| `cb-mainline` | Depth 0. Set bold in most templates. |
| `cb-variation` | Any depth below the main line. |
| `cb-depth-N` | Nesting depth, 1 upwards. Templates shrink each level. |
| `cb-movenum` | `12.` or `12…`. `white-space: nowrap`. |
| `cb-move` | One move. `data-uci`, `data-fen`. `white-space: nowrap`. |
| `cb-piece` | The piece at the head of a move. `data-piece` is always the English letter. |
| `cb-nag` | An annotation symbol. `data-nag` is the numeric code. |
| `cb-comment` | Prose between moves, in its own paragraph. |

Moves quoted inside `cb-comment` are set in the book's notation, and in a
figurine book their pieces carry the same `cb-piece` span. They are prose, not
`cb-move` spans, so nothing reads them as moves of the game. A comment already
written in the book's language is left as the author wrote it.

**A move's `data-fen` is the position *after* it.** That is what makes a
published book readable back into a game.

### What is inside `cb-piece`

Two things, depending on how the book sets figurines, and a stylesheet should
not assume either:

* **Unicode figurine** (the default) — the symbol itself, `♘`.
* **Chess font** (the Informator look) — the **letter the book prints**, `N`
  in English and `C` in Portuguese, with a chess font re-addressed so that
  letter draws a knight. The glyph is never substituted into the text, because
  a book is not only its rendering: searching for `Nf3`, copying a line out,
  and having it read aloud all work on the characters, and putting the font's
  own knight character in the markup would make the document read `nf3`.

`data-piece` is the English letter in both cases, so anything reading the
markup can identify the piece without knowing which mode produced it.

A line is broken into a new paragraph whenever prose, a diagram or a variation
interrupts it, and the first move after the break restates its number — so a
reader is never left guessing which move they are looking at.

## Diagrams

```html
<figure class="cb-diagram" data-fen="…" data-stm="b" data-mode="svg">
  <img class="cb-svg" src="../Images/dg_8f2c1e.svg" alt="Chess diagram, …"/>
  <figcaption class="cb-diagram-caption">
    <span class="cb-stm-marker" aria-label="Black to move"></span>
  </figcaption>
</figure>
```

| Attribute | Values |
|---|---|
| `data-fen` | The position. |
| `data-stm` | `w` or `b`. Templates draw the side-to-move marker from this. |
| `data-mode` | `svg`, `font`, or `font-with-svg-fallback`. |

| Class | What it is |
|---|---|
| `cb-diagram` | The figure. `page-break-inside: avoid`. |
| `cb-svg` | The image, in SVG-only mode. |
| `cb-font-board` | The board as text, in font mode. |
| `cb-rank` | One rank inside `cb-font-board`. One element per rank so leading can be pinned exactly. |
| `cb-svg-fallback` | The image in hybrid mode, shown only where the font is unusable. |
| `cb-stm-marker` | The side-to-move square. Filled for Black by convention. |

The hybrid mode's swap is CSS, not markup: both children ship, and the
stylesheet hides one. See `FALLBACK_CSS` in `layout/basic.py`.

## Indexes

```html
<nav class="cb-index cb-index-players" epub:type="index">
  <p class="cb-index-entry">
    <span class="cb-index-name">Carlsen, Magnus</span>
    <span class="cb-index-refs">
      <a class="cb-ref cb-ref-white" href="…#game-012">12</a>
      <a class="cb-ref cb-ref-black" href="…#game-031">31</a>
    </span>
  </p>
</nav>
```

| Class | What it is |
|---|---|
| `cb-index` | Any generated index. |
| `cb-index-players` / `-openings` / `-games` / `-endgames` / `-themes` / `-positions` | Which one. |
| `cb-index-entry` | One line. |
| `cb-index-heading` | A group heading — an ECO volume, a family of endings, a category of themes. Carries a name and no references. |
| `cb-index-name` | The thing being indexed. |
| `cb-ref` | A link to a game, with `cb-ref-white` or `cb-ref-black`. |

Chess books print White's games in roman and Black's in italic. That
distinction lives in `cb-ref-white` / `cb-ref-black`, not in the markup. The
role always means *the colour that player had* — no index reuses it to mean
anything else, such as which side stood better.

### Index entry attributes

Entries carry `data-*` describing what they index, which is what makes a
published book searchable without reparsing its prose:

| Index | Attributes |
|---|---|
| endgames | `data-family` (`rook`, `pawn`, `bishop-knight`, …; `none` on the "no endgame reached" entry), `data-material` (`R+P vs R`) |
| themes | `data-category` on the heading; `data-theme` and `data-origin` on the entry. `data-origin` is `manual`, `nag` or `derived`, comma-joined when a theme arrived by more than one route. |
| positions | `data-fen`, `data-zobrist` (16 hex digits, python-chess polyglot hash), `data-stm` |

The positions index covers **the positions the book puts a diagram on**, not
every position played. It is keyed on the Zobrist hash rather than the FEN, so
the same position reached by two move orders in two different games is one
entry — the cross-reference a reader cannot build by hand.

## Chapters

```html
<section class="cb-chapter" id="chapter-3">
  <h1 class="cb-chapter-title">Sicilian Najdorf</h1>
  <section class="cb-game" …>…</section>
</section>
```

## Anchors

Stable and predictable, because they are linked from indexes and from a
reader's own bookmarks:

| Pattern | What it points at |
|---|---|
| `game-NNN` | A game, numbered from 1 across the whole book. |
| `chapter-N` | A chapter. |
| `dg_<hash>` | A diagram file, named by content so inserting one does not renumber the rest. |

---

## Run-in prose

Some designs run the prose into the paragraph instead of breaking one off for
each note, the way the PGN reads. Those paragraphs carry `cb-run-in`, and
inside them a comment is a **`span`**, not a `p`:

```html
<p class="cb-line cb-mainline cb-run-in">
  <span class="cb-movenum">1.</span><span class="cb-move">e4</span>
  <span class="cb-comment">A note, in the same breath.</span>
  <span class="cb-move">e5</span>
  (<span class="cb-movenum">1…</span><span class="cb-move">c5</span>)
</p>
```

| Class | Element | What it is |
|---|---|---|
| `cb-run-in` | `p` | This paragraph has its prose run in. |

Two consequences for a stylesheet:

- `cb-comment` is a block in most designs and inline in these. Style margins
  through `.cb-run-in .cb-comment` rather than assuming one or the other.
- A **second** variation on the same move still opens its own paragraph. Two
  lines answering the same question, run together, cannot be told apart while
  reading.

A diagram always breaks the paragraph. A figure is a block and no design
changes that.

## Changing this

Adding a class is safe. Renaming or removing one is not, and needs a schema
bump in `project.json` plus a migration. If a template needs a distinction the
contract does not express, add a `data-*` attribute rather than a class variant.
