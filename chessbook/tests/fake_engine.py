"""A real UCI engine that plays badly, for tests.

The engine layer cannot be tested against a mock: the thing it does is talk a
line protocol to a subprocess, and a mock of ``chess.engine`` would test that
the mock was called. So the suite ships an engine. It speaks UCI properly —
handshake, options, ``go``, ``bestmove``, MultiPV — and searches one ply,
scoring by material.

One ply is enough to be *useful* rather than merely present. It sees a hanging
queen, so "giving a queen away is a blunder" is a test of the thresholds and
not of a table of made-up numbers. It does not see a fork two moves out, which
is why the assessment tests that need a specific evaluation supply it directly
rather than going through here.

Deterministic on purpose: moves are ordered by score and then by UCI string, so
the same position always produces the same principal variation, on every
platform, forever. A test that fails once a fortnight is worse than no test.

Run as ``python fake_engine.py``; ``uci.Options(path=sys.executable,
args=[__file__])`` is how the tests start it.

Flags make it misbehave the way real engines do: ``--no-multipv`` omits that
option, ``--hang-on-go`` and ``--ignore-quit`` stop answering at that command,
``--silent-on-go`` never answers a search but still obeys ``quit``, and
``--pid-file PATH`` records which process to check afterwards.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import os
import sys
import time

import chess

NAME = "FakeFish 1.0"
AUTHOR = "ChessBook Studio tests"

#: Centipawns. The classic table, so a queen for a knight reads as a blunder
#: at the thresholds a real engine would produce.
_VALUE = {
    chess.PAWN: 100,
    chess.KNIGHT: 320,
    chess.BISHOP: 330,
    chess.ROOK: 500,
    chess.QUEEN: 900,
    chess.KING: 0,
}

#: Mate is worth more than every piece on the board put together.
_MATE = 100000


def material(board: chess.Board) -> int:
    """Material balance in centipawns, White's point of view."""
    total = 0
    for piece_type, value in _VALUE.items():
        total += value * len(board.pieces(piece_type, chess.WHITE))
        total -= value * len(board.pieces(piece_type, chess.BLACK))
    return total


def score_move(board: chess.Board, move: chess.Move) -> int:
    """What the position is worth to the side that just moved, after *move*."""
    sign = 1 if board.turn == chess.WHITE else -1
    board.push(move)
    try:
        if board.is_checkmate():
            return _MATE
        if board.is_stalemate() or board.is_insufficient_material():
            return 0
        # The opponent gets one reply, and takes the most valuable thing going.
        # Without this every capture looks free and the engine hangs its queen
        # on move one, which would make the blunder tests pass for the wrong
        # reason.
        best_reply = 0
        for reply in board.legal_moves:
            captured = board.piece_at(reply.to_square)
            gain = _VALUE[captured.piece_type] if captured else 0
            best_reply = max(best_reply, gain)
        return sign * material(board) - best_reply
    finally:
        board.pop()


def search(board: chess.Board, multipv: int) -> list[tuple[chess.Move, int]]:
    """Every legal move, best for the side to move first."""
    scored = [(move, score_move(board, move)) for move in board.legal_moves]
    scored.sort(key=lambda pair: (-pair[1], pair[0].uci()))
    return scored[: max(1, multipv)]


def emit(line: str) -> None:
    sys.stdout.write(line + "\n")
    sys.stdout.flush()


def _hang() -> None:
    """Stop reading stdin. Bounded, so a failed test cannot orphan it forever."""
    time.sleep(60)


def main() -> int:
    flags = sys.argv[1:]
    if "--pid-file" in flags:
        with open(flags[flags.index("--pid-file") + 1], "w", encoding="utf-8") as out:
            out.write(str(os.getpid()))
    board = chess.Board()
    multipv = 1

    # readline rather than iteration: iterating a pipe reads ahead, and a
    # read-ahead buffer on a protocol that alternates request and reply
    # deadlocks both ends.
    while True:
        raw = sys.stdin.readline()
        if not raw:
            return 0
        line = raw.strip()
        if not line:
            continue
        parts = line.split()
        command = parts[0]

        if command == "uci":
            emit(f"id name {NAME}")
            emit(f"id author {AUTHOR}")
            emit("option name Threads type spin default 1 min 1 max 8")
            emit("option name Hash type spin default 16 min 1 max 1024")
            if "--no-multipv" not in flags:
                emit("option name MultiPV type spin default 1 min 1 max 16")
            emit("uciok")
        elif command == "isready":
            emit("readyok")
        elif command == "setoption":
            if "MultiPV" in line:
                try:
                    multipv = int(parts[parts.index("value") + 1])
                except (ValueError, IndexError):
                    multipv = 1
        elif command == "ucinewgame":
            board = chess.Board()
        elif command == "position":
            board = _position(parts)
        elif command == "go" or command == "stop":
            if "--hang-on-go" in flags:
                _hang()
            if "--silent-on-go" not in flags:
                _go(board, multipv)
        elif command == "quit":
            if "--ignore-quit" in flags:
                _hang()
            return 0


def _position(parts: list[str]) -> chess.Board:
    if "startpos" in parts:
        board = chess.Board()
        rest = parts[parts.index("startpos") + 1 :]
    elif "fen" in parts:
        start = parts.index("fen") + 1
        end = parts.index("moves") if "moves" in parts else len(parts)
        board = chess.Board(" ".join(parts[start:end]))
        rest = parts[end:]
    else:
        return chess.Board()

    if rest and rest[0] == "moves":
        for token in rest[1:]:
            try:
                board.push_uci(token)
            except ValueError:
                break
    return board


def _go(board: chess.Board, multipv: int) -> None:
    lines = search(board, multipv)
    if not lines:
        # A finished game. The caller should not have asked, but an engine that
        # says nothing here would hang it rather than tell it so.
        emit("bestmove (none)")
        return

    for index, (move, score) in enumerate(lines, start=1):
        if abs(score) >= _MATE:
            reported = f"score mate {1 if score > 0 else -1}"
        else:
            reported = f"score cp {score}"
        emit(f"info depth 1 seldepth 1 multipv {index} {reported} "
             f"nodes {len(lines)} nps 1000 pv {move.uci()}")
    emit(f"bestmove {lines[0][0].uci()}")


if __name__ == "__main__":
    sys.exit(main())
