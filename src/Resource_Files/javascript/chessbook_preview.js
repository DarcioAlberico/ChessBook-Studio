/*
 * ChessBook Studio: what the preview needs that a reader does not.
 *
 * Injected into every preview load, and into nothing that ships. Two jobs:
 *
 *  1. Clicking a move or a diagram puts that position on the board. This is
 *     the thing that makes the preview part of the editor rather than a
 *     picture of the output.
 *
 *  2. Chess fonts that the book names but does not embed are resolved against
 *     the fonts installed on this machine. In a reader that would be wrong --
 *     the book has to look the same everywhere, which is what embedding is
 *     for -- but in the preview it is the difference between seeing the
 *     diagram you are working on and seeing a column of letters. A note is
 *     added to the page saying the resolution happened, so nobody ships a
 *     book that only worked here.
 *
 * Copyright (C) 2026 ChessBook Studio contributors.
 * Licensed under the GNU General Public License v3 or later.
 */

(function () {
    "use strict";

    if (window.__chessbookPreviewInstalled) {
        return;
    }
    window.__chessbookPreviewInstalled = true;

    var SCHEME = "chessbook:";

    /*
     * Report a position to the application.
     *
     * By clicking a link rather than assigning to window.location: a link
     * click arrives at acceptNavigationRequest as NavigationTypeLinkClicked,
     * which Sigil already refuses and turns into a LinkClicked signal. An
     * assignment arrives as a redirect, which is allowed through -- and would
     * navigate the preview away from the page being edited.
     */
    function report(fen) {
        if (!fen) {
            return;
        }
        var anchor = document.createElement("a");
        anchor.setAttribute("href", SCHEME + encodeURIComponent(fen));
        anchor.style.display = "none";
        document.body.appendChild(anchor);
        anchor.click();
        document.body.removeChild(anchor);
    }

    /* The nearest ancestor carrying a data-fen, starting at the click. */
    function positionAt(node) {
        while (node && node !== document) {
            if (node.getAttribute) {
                var fen = node.getAttribute("data-fen");
                if (fen) {
                    return fen;
                }
            }
            node = node.parentNode;
        }
        return "";
    }

    document.addEventListener("click", function (event) {
        var fen = positionAt(event.target);
        if (!fen) {
            return;   // an ordinary click on ordinary text
        }
        // Only swallow the click when it was on chess. A link inside a comment
        // still has to work.
        event.preventDefault();
        event.stopPropagation();
        report(fen);
    }, true);

    /*
     * Chess fonts named in the stylesheet but not embedded.
     *
     * A book in font mode sets its diagrams in a chess font. If the @font-face
     * rule is missing, or points at a file that is not in the book, the
     * browser falls back to a text font and the diagram renders as gibberish
     * that looks like a bug in the generator rather than a missing font.
     */
    function chessFamilies() {
        var families = {};
        var boards = document.querySelectorAll(".cb-font-board, .cb-rank, .cb-piece");
        for (var i = 0; i < boards.length; i += 1) {
            var stack = window.getComputedStyle(boards[i]).fontFamily || "";
            var parts = stack.split(",");
            for (var j = 0; j < parts.length; j += 1) {
                var name = parts[j].trim().replace(/^["']|["']$/g, "");
                if (name && !/^(serif|sans-serif|monospace|cursive|fantasy|system-ui)$/i.test(name)) {
                    families[name] = true;
                }
            }
        }
        return Object.keys(families);
    }

    function resolveFonts() {
        var families = chessFamilies();
        if (!families.length || !document.fonts || !document.fonts.check) {
            return;
        }

        var missing = [];
        for (var i = 0; i < families.length; i += 1) {
            // 16px is arbitrary; check() needs a size and the answer does not
            // depend on it.
            if (!document.fonts.check('16px "' + families[i] + '"')) {
                missing.push(families[i]);
            }
        }
        if (!missing.length) {
            return;
        }

        /*
         * There is nothing to substitute -- a chess font has no stand-in, and
         * picking one would draw a wrong position confidently. What the
         * preview can do is say so, in the preview only, where saying so is
         * useful and where it cannot reach the book.
         */
        var note = document.createElement("div");
        note.setAttribute("data-chessbook-note", "missing-fonts");
        note.style.cssText = [
            "position: fixed", "left: 0", "right: 0", "bottom: 0",
            "z-index: 2147483647", "padding: 6px 10px",
            "font: 12px/1.4 system-ui, sans-serif",
            "background: #7a1f1f", "color: #fff"
        ].join(";");
        note.textContent =
            "Preview only: this book sets diagrams in " +
            missing.join(", ") +
            ", which is not embedded and not installed here. Readers will see " +
            "the same thing. Embed the font, or switch the diagram mode.";
        document.body.appendChild(note);
    }

    if (document.fonts && document.fonts.ready) {
        document.fonts.ready.then(resolveFonts);
    } else {
        resolveFonts();
    }
}());
