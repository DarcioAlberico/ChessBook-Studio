"""ChessBook Studio — preview harness.

This is not the product. The product is a fork of Sigil, and its interface is
Phase 4 work that has not been done; building it needs Qt6, CMake and a C++
toolchain. What this is instead: a small window that drives the chess core
directly, so the work of Phases 1 to 5 can be seen and handled rather than read
about in a test report.

Three panels, one per thing worth looking at:

Diagram
    Type a position, watch it render. Switches between the vector piece set and
    any installed chess font, and shows what each costs in bytes.
Book
    Point it at a PGN and get an EPUB: chapters, indexes, editorial typography.
Read a diagram
    Point it at a picture of a board and get the position back, with the
    confidence per square and an honest note about which parts of the FEN were
    not in the picture at all.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import os
import subprocess
import sys
import threading
import tkinter as tk
import webbrowser
import zipfile
from pathlib import Path
from tkinter import filedialog, messagebox, ttk

_HERE = Path(__file__).resolve()
_CORE = _HERE.parents[2] / "src" / "Resource_Files" / "python3lib"
if _CORE.is_dir():
    sys.path.insert(0, str(_CORE))

from sigil_chess import __version__  # noqa: E402
from sigil_chess.core.fen import STARTING_FEN, validate_fen  # noqa: E402
from sigil_chess.core.pgn import read_pgn_file  # noqa: E402
from sigil_chess.layout.book import BookSpec, build  # noqa: E402
from sigil_chess.layout.templates import ChapterRule, available_templates  # noqa: E402
from sigil_chess.render.fontdiag import (  # noqa: E402
    FontDiagramOptions,
    render_font_diagram,
)
from sigil_chess.render.fontprofile import available_profiles  # noqa: E402
from sigil_chess.render.svg import RenderOptions, render_svg  # noqa: E402
from sigil_chess.vision import EXTERNAL_SERVICES, detect_fen  # noqa: E402

try:
    import cairosvg
except ImportError:  # pragma: no cover
    cairosvg = None

PAD = 8


class App(tk.Tk):
    def __init__(self) -> None:
        super().__init__()
        self.title(f"ChessBook Studio — preview {__version__}")
        self.geometry("1000x680")
        self.minsize(880, 600)

        notebook = ttk.Notebook(self)
        notebook.pack(fill="both", expand=True, padx=PAD, pady=PAD)
        notebook.add(DiagramPanel(notebook), text="  Diagram  ")
        notebook.add(BookPanel(notebook), text="  Book  ")
        notebook.add(VisionPanel(notebook), text="  Read a diagram  ")

        note = (
            "Preview harness. The application itself is a Sigil fork whose "
            "interface is not built yet — this drives the chess core directly."
        )
        ttk.Label(self, text=note, foreground="#666").pack(
            side="bottom", fill="x", padx=PAD, pady=(0, PAD)
        )


# --------------------------------------------------------------------------


class DiagramPanel(ttk.Frame):
    def __init__(self, parent) -> None:
        super().__init__(parent, padding=PAD)
        self.photo = None

        controls = ttk.Frame(self)
        controls.pack(fill="x")

        ttk.Label(controls, text="FEN").grid(row=0, column=0, sticky="w")
        self.fen = tk.StringVar(value=STARTING_FEN)
        entry = ttk.Entry(controls, textvariable=self.fen, width=70)
        entry.grid(row=0, column=1, columnspan=4, sticky="we", padx=(6, 0))
        entry.bind("<Return>", lambda _e: self.refresh())

        ttk.Label(controls, text="Style").grid(row=1, column=0, sticky="w", pady=(6, 0))
        self.style = tk.StringVar(value="vector (SVG)")
        styles = ["vector (SVG)"] + [f"font: {p}" for p in sorted(available_profiles())]
        box = ttk.Combobox(
            controls, textvariable=self.style, values=styles, state="readonly", width=28
        )
        box.grid(row=1, column=1, sticky="w", padx=(6, 0), pady=(6, 0))
        box.bind("<<ComboboxSelected>>", lambda _e: self.refresh())

        self.coordinates = tk.BooleanVar(value=False)
        ttk.Checkbutton(
            controls, text="Coordinates", variable=self.coordinates,
            command=self.refresh,
        ).grid(row=1, column=2, sticky="w", padx=(12, 0), pady=(6, 0))

        self.flipped = tk.BooleanVar(value=False)
        ttk.Checkbutton(
            controls, text="Black at the bottom", variable=self.flipped,
            command=self.refresh,
        ).grid(row=1, column=3, sticky="w", padx=(12, 0), pady=(6, 0))

        ttk.Button(controls, text="Render", command=self.refresh).grid(
            row=1, column=4, sticky="e", pady=(6, 0)
        )
        controls.columnconfigure(4, weight=1)

        body = ttk.Frame(self)
        body.pack(fill="both", expand=True, pady=(PAD, 0))
        self.canvas = tk.Label(body, background="white", relief="solid", borderwidth=1)
        self.canvas.pack(side="left", padx=(0, PAD))
        self.text = tk.Text(body, width=52, wrap="word", font=("Consolas", 9))
        self.text.pack(side="left", fill="both", expand=True)

        self.after(120, self.refresh)

    def refresh(self) -> None:
        report = validate_fen(self.fen.get())
        lines: list[str] = []
        if report.normalized is None:
            self._say("\n".join(i.message for i in report.errors))
            return
        for issue in report.issues:
            lines.append(f"{issue.severity}: {issue.message}")

        orientation = "black" if self.flipped.get() else "white"
        style = self.style.get()

        if style.startswith("font: "):
            profile = style.split(": ", 1)[1]
            result = render_font_diagram(
                report.normalized,
                FontDiagramOptions(profile=profile, orientation=orientation),
            )
            lines.append(f"font profile   {result.profile.identifier}")
            lines.append(f"family         {result.font_family}")
            lines.append(f"size           {len(result.text.encode()):,} bytes of text")
            lines.append("")
            lines.extend(result.rows)
            lines.append("")
            lines.append(result.alt_text)
            self._say("\n".join(lines))
            self._draw_svg(report.normalized, orientation)  # preview stays vector
            return

        svg = render_svg(
            report.normalized,
            RenderOptions(
                orientation=orientation, coordinates=self.coordinates.get()
            ),
        )
        lines.append(f"size           {svg.byte_size:,} bytes of SVG")
        lines.append(f"cache key      {svg.cache_key}")
        lines.append(f"physical       {svg.width_mm:g} x {svg.height_mm:g} mm")
        lines.append("")
        lines.append(svg.alt_text)
        self._say("\n".join(lines))
        self._draw_svg(report.normalized, orientation)

    def _draw_svg(self, fen: str, orientation: str) -> None:
        if cairosvg is None:
            self.canvas.configure(text="cairosvg is not installed", image="")
            return
        svg = render_svg(
            fen,
            RenderOptions(
                orientation=orientation, coordinates=self.coordinates.get()
            ),
        ).svg
        png = cairosvg.svg2png(
            bytestring=svg.encode("utf-8"), output_width=420,
            background_color="white",
        )
        self.photo = tk.PhotoImage(data=png)
        self.canvas.configure(image=self.photo, text="")

    def _say(self, message: str) -> None:
        self.text.delete("1.0", "end")
        self.text.insert("1.0", message)


# --------------------------------------------------------------------------


class BookPanel(ttk.Frame):
    def __init__(self, parent) -> None:
        super().__init__(parent, padding=PAD)
        self.pgn_path: Path | None = None
        self.built: Path | None = None

        controls = ttk.Frame(self)
        controls.pack(fill="x")

        ttk.Button(controls, text="Choose a PGN…", command=self.pick).grid(
            row=0, column=0, sticky="w"
        )
        self.chosen = ttk.Label(controls, text="no file chosen", foreground="#666")
        self.chosen.grid(row=0, column=1, columnspan=3, sticky="w", padx=(8, 0))

        ttk.Label(controls, text="Template").grid(row=1, column=0, sticky="w", pady=(8, 0))
        self.template = tk.StringVar(value="nic-classic")
        ttk.Combobox(
            controls, textvariable=self.template, values=available_templates(),
            state="readonly", width=18,
        ).grid(row=1, column=1, sticky="w", padx=(8, 0), pady=(8, 0))

        ttk.Label(controls, text="Notation").grid(row=1, column=2, sticky="e", pady=(8, 0))
        self.language = tk.StringVar(value="en")
        ttk.Combobox(
            controls, textvariable=self.language,
            values=["en", "pt", "es", "de", "fr", "it", "nl", "ru"],
            state="readonly", width=6,
        ).grid(row=1, column=3, sticky="w", padx=(8, 0), pady=(8, 0))

        ttk.Label(controls, text="Diagrams").grid(row=2, column=0, sticky="w", pady=(8, 0))
        self.mode = tk.StringVar(value="svg")
        ttk.Combobox(
            controls, textvariable=self.mode,
            values=["svg", "font", "font-with-svg-fallback"],
            state="readonly", width=24,
        ).grid(row=2, column=1, sticky="w", padx=(8, 0), pady=(8, 0))

        ttk.Label(controls, text="every N plies").grid(row=2, column=2, sticky="e", pady=(8, 0))
        self.spacing = tk.StringVar(value="8")
        ttk.Spinbox(
            controls, from_=0, to=40, textvariable=self.spacing, width=5
        ).grid(row=2, column=3, sticky="w", padx=(8, 0), pady=(8, 0))

        self.figurine = tk.BooleanVar(value=True)
        ttk.Checkbutton(controls, text="Figurine notation", variable=self.figurine).grid(
            row=3, column=0, columnspan=2, sticky="w", pady=(8, 0)
        )

        actions = ttk.Frame(self)
        actions.pack(fill="x", pady=(PAD, 0))
        self.build_button = ttk.Button(actions, text="Build the book", command=self.build)
        self.build_button.pack(side="left")
        self.open_button = ttk.Button(
            actions, text="Show the file", command=self.reveal, state="disabled"
        )
        self.open_button.pack(side="left", padx=(8, 0))

        self.text = tk.Text(self, wrap="word", font=("Consolas", 9))
        self.text.pack(fill="both", expand=True, pady=(PAD, 0))
        self._say(
            "Choose a PGN and build. The result is a complete EPUB: one chapter "
            "per group, editorial typography, and generated indexes of players, "
            "openings and games.\n\nSample files live in chessbook/tests/corpus/pgn."
        )

    def pick(self) -> None:
        chosen = filedialog.askopenfilename(
            title="Choose a PGN file",
            filetypes=[("Chess games", "*.pgn"), ("All files", "*.*")],
        )
        if chosen:
            self.pgn_path = Path(chosen)
            self.chosen.configure(text=self.pgn_path.name, foreground="black")

    def build(self) -> None:
        if self.pgn_path is None:
            messagebox.showinfo("ChessBook", "Choose a PGN file first.")
            return
        self.build_button.configure(state="disabled")
        self._say("Reading…")
        threading.Thread(target=self._work, daemon=True).start()

    def _work(self) -> None:
        try:
            report = read_pgn_file(str(self.pgn_path))
            lines = [
                f"{self.pgn_path.name}",
                f"  {report.game_count} game(s), encoding {report.encoding}",
            ]
            for issue in report.issues[:8]:
                lines.append(f"  [{issue.severity}] {issue.message}")
            if not report.games:
                self.after(0, self._done, "\n".join(lines), None)
                return

            spec = BookSpec(
                title=self.pgn_path.stem,
                template=self.template.get(),
                language=self.language.get(),
                notation_language=self.language.get(),
                figurine=self.figurine.get(),
                diagram_mode=self.mode.get(),
                auto_diagram_every=int(self.spacing.get() or 0),
                chapters=ChapterRule(mode="header", header="Event"),
            )
            book = build(report.games, spec)

            target = self.pgn_path.with_suffix(".epub")
            with zipfile.ZipFile(target, "w") as archive:
                archive.writestr("mimetype", book.files["mimetype"], zipfile.ZIP_STORED)
                for href, data in sorted(book.files.items()):
                    if href != "mimetype":
                        archive.writestr(href, data, zipfile.ZIP_DEFLATED)

            lines += [
                "",
                f"  {book.chapter_count} chapter(s)",
                f"  {book.diagram_count} diagram(s) from "
                f"{book.unique_diagrams} unique position(s)",
                f"  {book.index_count} index(es)",
                f"  fonts embedded: {book.embedded_fonts or 'none'}",
                "",
                f"Written to {target}  ({target.stat().st_size / 1024:.0f} KB)",
            ]
            for warning in book.warnings:
                lines.append(f"  warning: {warning}")
            self.after(0, self._done, "\n".join(lines), target)
        except Exception as exc:
            self.after(0, self._done, f"Failed: {type(exc).__name__}: {exc}", None)

    def _done(self, message: str, target: Path | None) -> None:
        self._say(message)
        self.built = target
        self.build_button.configure(state="normal")
        self.open_button.configure(state="normal" if target else "disabled")

    def reveal(self) -> None:
        if self.built and self.built.exists():
            if sys.platform == "win32":
                subprocess.run(["explorer", "/select,", str(self.built)], check=False)
            else:
                webbrowser.open(self.built.parent.as_uri())

    def _say(self, message: str) -> None:
        self.text.delete("1.0", "end")
        self.text.insert("1.0", message)


# --------------------------------------------------------------------------


class VisionPanel(ttk.Frame):
    def __init__(self, parent) -> None:
        super().__init__(parent, padding=PAD)
        self.photo = None

        controls = ttk.Frame(self)
        controls.pack(fill="x")
        ttk.Button(controls, text="Choose an image…", command=self.pick).pack(side="left")
        self.flipped = tk.BooleanVar(value=False)
        ttk.Checkbutton(
            controls, text="Black at the bottom", variable=self.flipped
        ).pack(side="left", padx=(12, 0))

        service = EXTERNAL_SERVICES[0]
        ttk.Button(
            controls,
            text="Try an online service…",
            command=lambda: self.handoff(service),
        ).pack(side="right")

        body = ttk.Frame(self)
        body.pack(fill="both", expand=True, pady=(PAD, 0))
        self.canvas = tk.Label(body, background="white", relief="solid", borderwidth=1)
        self.canvas.pack(side="left", padx=(0, PAD))
        self.text = tk.Text(body, width=56, wrap="word", font=("Consolas", 9))
        self.text.pack(side="left", fill="both", expand=True)
        self._say(
            "Choose a picture of a chessboard — a screenshot, a page from a PDF, "
            "a scan.\n\nOnly the piece placement is in a picture. Side to move, "
            "castling rights and en passant are not, so they are reported as "
            "inferred rather than read."
        )

    def pick(self) -> None:
        chosen = filedialog.askopenfilename(
            title="Choose a diagram image",
            filetypes=[
                ("Images", "*.png *.jpg *.jpeg *.gif *.bmp *.webp"),
                ("All files", "*.*"),
            ],
        )
        if not chosen:
            return
        self._show(Path(chosen))
        self._say("Reading…")
        self.update_idletasks()
        self._read(Path(chosen))

    def _show(self, path: Path) -> None:
        try:
            from PIL import Image, ImageTk

            with Image.open(path) as opened:
                preview = opened.convert("RGB")
                preview.thumbnail((420, 420))
                self.photo = ImageTk.PhotoImage(preview)
            self.canvas.configure(image=self.photo, text="")
        except Exception:
            self.canvas.configure(image="", text="(cannot preview this file)")

    def _read(self, path: Path) -> None:
        orientation = "black" if self.flipped.get() else "white"
        result = detect_fen(str(path), orientation=orientation)
        if not result.ok:
            self._say("\n".join(["Nothing was read.", *result.warnings]))
            return

        lines = [
            f"FEN         {result.fen}",
            f"placement   {result.placement}",
            "",
            f"style       {result.template_set}",
            f"confidence  {result.confidence:.3f}",
            f"orientation {result.orientation}",
            "",
            "inferred, not read from the picture:",
            f"  {', '.join(result.inferred_fields)}",
        ]
        if result.uncertain_squares:
            lines += ["", f"uncertain   {', '.join(result.uncertain_squares)}"]
        if result.repaired:
            lines += ["", "repaired to make the position legal:"]
            lines += [f"  {entry}" for entry in result.repaired]
        for warning in result.warnings:
            lines += ["", f"warning: {warning}"]
        self._say("\n".join(lines))

    def handoff(self, service) -> None:
        agreed = messagebox.askokcancel(
            "Send this diagram elsewhere?",
            f"{service.display_name}\n{service.url}\n\n{service.notes}\n\n"
            "ChessBook will open the site in your browser. It does not upload "
            "anything for you — you choose what to send, and you copy the FEN "
            "back when it is done.\n\nOpen the site now?",
        )
        if agreed:
            webbrowser.open(service.url)

    def _say(self, message: str) -> None:
        self.text.delete("1.0", "end")
        self.text.insert("1.0", message)


def main() -> int:
    os.environ.setdefault("PYTHONIOENCODING", "utf-8")
    App().mainloop()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
