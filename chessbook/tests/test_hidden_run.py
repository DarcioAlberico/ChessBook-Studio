"""The runner that keeps test windows off the user's screen."""

import subprocess
import sys
import time
from pathlib import Path

import pytest

pytestmark = pytest.mark.skipif(sys.platform != "win32", reason="Windows desktops")

TOOL = Path(__file__).resolve().parents[1] / "tools" / "hidden_run.py"

DESKTOP = """
import ctypes
user32, kernel32 = ctypes.WinDLL("user32"), ctypes.WinDLL("kernel32")
user32.GetThreadDesktop.restype = ctypes.c_void_p
name = ctypes.create_unicode_buffer(256)
desktop = ctypes.c_void_p(user32.GetThreadDesktop(kernel32.GetCurrentThreadId()))
user32.GetUserObjectInformationW(desktop, 2, name, 512, None)
print(name.value, flush=True)
"""


def hidden(*arguments) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, TOOL, *arguments],
        capture_output=True, text=True, timeout=60, check=False,
    )


def test_the_command_and_what_it_starts_are_on_the_hidden_desktop():
    starts_another = DESKTOP + (
        f"import subprocess, sys; subprocess.run([sys.executable, '-c', {DESKTOP!r}])"
    )

    finished = hidden(sys.executable, "-c", starts_another)

    own, child = finished.stdout.split()
    assert own.startswith("hidden-run-"), finished.stderr
    assert child == own


def test_output_and_exit_code_are_those_of_the_command():
    finished = hidden(
        sys.executable, "-c",
        "import sys; print(sys.argv[1]); print('erro', file=sys.stderr); sys.exit(7)",
        'com espaço e "aspas"',
    )

    assert finished.returncode == 7
    assert finished.stdout.strip() == 'com espaço e "aspas"'
    assert finished.stderr.strip() == "erro"


def test_nothing_is_left_running(tmp_path):
    beats = tmp_path / "beats"
    beat = (
        f"import time\nwhile True:\n open({str(beats)!r}, 'a').write('.')\n time.sleep(0.05)"
    )
    leaves_one_behind = (
        "import subprocess, sys, time, pathlib\n"
        f"subprocess.Popen([sys.executable, '-c', {beat!r}])\n"
        f"while not pathlib.Path({str(beats)!r}).exists(): time.sleep(0.05)"
    )

    assert hidden(sys.executable, "-c", leaves_one_behind).returncode == 0

    before = beats.stat().st_size
    time.sleep(0.5)
    assert beats.stat().st_size == before


def test_the_time_limit_ends_the_command():
    finished = hidden("--timeout", "1", sys.executable, "-c", "import time; time.sleep(50)")

    assert finished.returncode == 124
    assert "ended after 1 s" in finished.stderr


def test_a_missing_program_is_reported():
    finished = hidden("nao-existe-este-programa")

    assert finished.returncode == 127
    assert "nao-existe-este-programa" in finished.stderr
