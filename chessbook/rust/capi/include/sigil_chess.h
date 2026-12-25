/************************************************************************
**
**  Copyright (C) 2026 ChessBook Studio contributors
**
**  This file is part of ChessBook Studio, based on Sigil. It is licensed
**  under the GNU General Public License, version 3 or later.
**
*************************************************************************/

#pragma once
#ifndef SIGIL_CHESS_H
#define SIGIL_CHESS_H

/*
 * The chess core, written in Rust: chessbook/rust/capi/src/lib.rs.
 *
 * C++ code does not include this. It goes through EmbedPython/ChessRoutines.h,
 * which owns the pointers.
 */

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#else
#include <stdbool.h>
#endif

/*
 * Run a call of the core: UTF-8 JSON in, UTF-8 JSON out. It never fails; a
 * problem is a reply with "ok": false. Safe from any thread. The reply is not
 * terminated, and goes back to sigil_chess_free with its length.
 */
uint8_t *sigil_chess_call(const uint8_t *name, size_t name_len,
                          const uint8_t *request, size_t request_len,
                          size_t *reply_len);
void sigil_chess_free(uint8_t *reply, size_t len);

/* Where the game at `offset` starts and ends. All counts are UTF-16 units. */
void sigil_chess_pgn_game_at(const uint16_t *text, size_t len, size_t offset,
                             size_t *start, size_t *end);

/* What a stretch of a PGN line is; `Kind` in core/src/core/pgn_source.rs. */
enum {
    SIGIL_CHESS_COMMENT = 0,
    SIGIL_CHESS_STRUCTURE = 1,
    SIGIL_CHESS_TAG_NAME = 2,
    SIGIL_CHESS_TAG_VALUE = 3,
    SIGIL_CHESS_MOVE_NUMBER = 4,
    SIGIL_CHESS_MOVE = 5,
    SIGIL_CHESS_NAG = 6
};

/*
 * Call `mark` for each part of a line. `in_comment` says that a brace comment
 * was open when the line began; the result says whether one is at its end.
 */
bool sigil_chess_pgn_highlight(const uint16_t *line, size_t len, bool in_comment,
                               void (*mark)(void *context, size_t start,
                                            size_t length, int kind),
                               void *context);

/*
 * The last position a chapter writes in `data-fen` at or before `caret`, as
 * UTF-8, or an empty text. It goes back to sigil_chess_free with its length.
 */
uint8_t *sigil_chess_fen_at(const uint16_t *text, size_t len, size_t caret,
                            size_t *fen_len);

/* Whether a chapter writes `fen`, given as UTF-8, and where it first does. */
bool sigil_chess_find_fen(const uint16_t *text, size_t len,
                          const uint8_t *fen, size_t fen_len, size_t *at);

#ifdef __cplusplus
}
#endif

#endif /* SIGIL_CHESS_H */
