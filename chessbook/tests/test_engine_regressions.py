"""Regressions in the engine layer, each reproduced on a live fake engine."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

import pytest

from sigil_chess import bridge
from sigil_chess.core.pgn import parse_pgn_text
from sigil_chess.engine import discovery, uci

ROOT = Path(__file__).resolve().parents[2]
FAKE_ENGINE = str(Path(__file__).with_name("fake_engine.py"))
START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"


@pytest.fixture(autouse=True)
def _no_leftover_engine():
    uci.close_session()
    yield
    uci.close_session()


def options(*flags: str) -> dict:
    return {"path": sys.executable, "args": [FAKE_ENGINE, *flags]}


def call(function, request: dict) -> dict:
    return json.loads(function(json.dumps(request)))


def game(pgn: str) -> dict:
    return parse_pgn_text(pgn).games[0].to_dict()


# -- what the review says ---------------------------------------------------


@pytest.mark.parametrize(
    "pgn",
    [
        "1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7# 1-0",
        "1. f3 e5 2. g4 Qh4# 0-1",
    ],
)
def test_delivering_mate_is_not_a_missed_mate(pgn):
    reply = call(
        bridge.engine_analyse_game_json,
        {"game": game(pgn), "options": options(), "limit": {"movetime_ms": 50}},
    )
    mating = reply["review"]["assessments"][-1]
    assert mating["san"].endswith("#")
    assert mating["missed_mate"] is False
    assert not [f for f in reply["review"]["findings"] if f["code"] == "missed_mate"]


def _review_one_move(nags: list[int], before: int, after: int) -> dict:
    played = game("1. e4 *")
    played["moves"][0]["nags"] = nags
    plan = call(bridge.engine_plan_json, {"game": played})["plan"]
    evaluations = {
        fen: {"ok": True, "score": {"value": value, "mate": None}, "lines": []}
        for fen, value in zip(plan["positions"], (before, after), strict=True)
    }
    reply = call(
        bridge.engine_review_json,
        {"game": played, "plan": plan, "evaluations": evaluations},
    )
    return reply["review"]["assessments"][0]


def test_a_new_position_symbol_keeps_the_authors_move_symbol():
    assert _review_one_move([5], 0, 40)["suggested_nags"] == [5, 14]


def test_a_new_move_symbol_replaces_the_authors_one():
    assert 5 not in _review_one_move([5], 0, -600)["suggested_nags"]


def test_nothing_is_suggested_when_the_engine_has_nothing_to_add():
    assert _review_one_move([5, 146], 0, 0)["suggested_nags"] == []


# -- engines that misbehave -------------------------------------------------


def test_an_engine_without_multipv_still_answers():
    reply = call(
        bridge.engine_analyse_json,
        {"fen": START, "options": options("--no-multipv"), "multipv": 3},
    )
    analysis = reply["analysis"]
    assert analysis["ok"], analysis["error"]
    assert len(analysis["lines"]) == 1


def _wait_until_dead(pid: int, seconds: float = 30.0) -> bool:
    if sys.platform.startswith("win"):
        import ctypes

        kernel32 = ctypes.WinDLL("kernel32")
        kernel32.OpenProcess.restype = ctypes.c_void_p
        kernel32.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
        kernel32.CloseHandle.argtypes = [ctypes.c_void_p]
        handle = kernel32.OpenProcess(0x00100000, False, pid)  # SYNCHRONIZE
        if not handle:
            return True
        try:
            return kernel32.WaitForSingleObject(handle, int(seconds * 1000)) == 0
        finally:
            kernel32.CloseHandle(handle)
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return True
        time.sleep(0.05)
    return False


def _engine_threads(before: set[threading.Thread]) -> list[threading.Thread]:
    started = [t for t in threading.enumerate()
               if t not in before and t.name.startswith("SimpleEngine")]
    for thread in started:
        thread.join(30.0)  # returns at once when the engine really ended
    return [t for t in started if t.is_alive()]


def _assert_engine_gone(pid_file: Path, before: set[threading.Thread]) -> None:
    pid = int(pid_file.read_text(encoding="utf-8"))
    dead = _wait_until_dead(pid)
    if not dead:
        os.kill(pid, 9)  # never leave it behind, whatever the verdict
    assert dead, "the engine process is still running"
    assert _engine_threads(before) == []


@pytest.mark.parametrize("flag", ["--hang-on-go", "--silent-on-go"])
def test_a_hung_search_leaves_no_engine_behind(tmp_path, monkeypatch, flag):
    monkeypatch.setattr(uci, "REPLY_TIMEOUT", 1.0)
    pid_file = tmp_path / "pid"
    before = set(threading.enumerate())

    reply = call(
        bridge.engine_analyse_json,
        {"fen": START, "limit": {"movetime_ms": 100},
         "options": options(flag, "--pid-file", str(pid_file))},
    )
    bridge.engine_close_json()

    assert reply["analysis"]["ok"] is False
    _assert_engine_gone(pid_file, before)


def test_a_probe_of_an_engine_that_will_not_quit_leaves_nothing_behind(
    tmp_path, monkeypatch
):
    monkeypatch.setattr(uci, "REPLY_TIMEOUT", 1.0)
    pid_file = tmp_path / "pid"
    before = set(threading.enumerate())

    candidate = discovery.probe(
        sys.executable,
        [FAKE_ENGINE, "--ignore-quit", "--pid-file", str(pid_file)],
        timeout=30.0,  # the start-up, which must not depend on how busy we are
    )
    discovery.clear_cache()

    assert candidate.ok, candidate.error
    _assert_engine_gone(pid_file, before)


# -- who owns the process ---------------------------------------------------


def _run(arguments: list[str]) -> subprocess.CompletedProcess:
    """A headless caller. A leftover engine thread shows up as a timeout."""
    environment = dict(os.environ, PYTHONPATH=str(ROOT / "src/Resource_Files/python3lib"))
    return subprocess.run(
        [sys.executable, *arguments],
        env=environment, capture_output=True, text=True, timeout=90, check=False,
    )


def test_a_script_that_analyses_a_game_exits():
    request = json.dumps({"game": game("1. e4 *"), "options": options(),
                          "limit": {"movetime_ms": 50}})
    finished = _run([
        "-c",
        "import sys; from sigil_chess import bridge; "
        "print(bridge.engine_analyse_game_json(sys.argv[1]))",
        request,
    ])
    assert finished.returncode == 0, finished.stderr
    assert json.loads(finished.stdout)["analysed"] == 2


def test_the_command_line_tool_exits_after_analysing_a_position():
    request = json.dumps({"fen": START, "options": options(),
                          "limit": {"movetime_ms": 50}})
    finished = _run([
        str(ROOT / "chessbook/tools/chess_tools.py"),
        "run", "analyze-position", "--json", request,
    ])
    assert finished.returncode == 0, finished.stderr
    assert json.loads(finished.stdout)["analysis"]["ok"] is True


def test_analysing_a_game_keeps_a_session_that_was_already_running():
    request = {"fen": START, "options": options(), "limit": {"movetime_ms": 50}}
    call(bridge.engine_analyse_json, request)
    running = uci.session(uci.Options.from_dict(request["options"]))

    call(bridge.engine_analyse_game_json,
         {"game": game("1. e4 *"), "options": options(), "limit": request["limit"]})

    assert running.is_open
    assert uci.session(running.options) is running
