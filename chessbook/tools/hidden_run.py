"""Runs a command on a hidden Windows desktop, so its windows never show.

    python chessbook/tools/hidden_run.py [--timeout SECONDS] COMMAND [ARGUMENT ...]

Output and exit code are the command's own. Whatever it starts opens on the same
hidden desktop, and ends with it: nobody could see a program left behind there.
"""

from __future__ import annotations

import argparse
import ctypes
import msvcrt
import os
import shutil
import subprocess
import sys
from ctypes import wintypes

GENERIC_ALL = 0x10000000
CREATE_SUSPENDED = 0x4
STARTF_USESTDHANDLES = 0x100
KILL_ON_JOB_CLOSE = 0x2000
EXTENDED_LIMIT_INFORMATION = 9
WAIT_TIMEOUT = 0x102
INFINITE = 0xFFFFFFFF
TIMED_OUT, NOT_STARTED = 124, 127  # as the `timeout` command answers

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
user32 = ctypes.WinDLL("user32", use_last_error=True)


class StartupInfo(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD),
        ("lpReserved", wintypes.LPWSTR),
        ("lpDesktop", wintypes.LPWSTR),
        ("lpTitle", wintypes.LPWSTR),
        ("dwX", wintypes.DWORD),
        ("dwY", wintypes.DWORD),
        ("dwXSize", wintypes.DWORD),
        ("dwYSize", wintypes.DWORD),
        ("dwXCountChars", wintypes.DWORD),
        ("dwYCountChars", wintypes.DWORD),
        ("dwFillAttribute", wintypes.DWORD),
        ("dwFlags", wintypes.DWORD),
        ("wShowWindow", wintypes.WORD),
        ("cbReserved2", wintypes.WORD),
        ("lpReserved2", ctypes.c_void_p),
        ("hStdInput", wintypes.HANDLE),
        ("hStdOutput", wintypes.HANDLE),
        ("hStdError", wintypes.HANDLE),
    ]


class ProcessInformation(ctypes.Structure):
    _fields_ = [
        ("hProcess", wintypes.HANDLE),
        ("hThread", wintypes.HANDLE),
        ("dwProcessId", wintypes.DWORD),
        ("dwThreadId", wintypes.DWORD),
    ]


class JobLimits(ctypes.Structure):
    """JOBOBJECT_EXTENDED_LIMIT_INFORMATION."""

    _fields_ = [
        ("PerProcessUserTimeLimit", wintypes.LARGE_INTEGER),
        ("PerJobUserTimeLimit", wintypes.LARGE_INTEGER),
        ("LimitFlags", wintypes.DWORD),
        ("MinimumWorkingSetSize", ctypes.c_size_t),
        ("MaximumWorkingSetSize", ctypes.c_size_t),
        ("ActiveProcessLimit", wintypes.DWORD),
        ("Affinity", ctypes.c_size_t),
        ("PriorityClass", wintypes.DWORD),
        ("SchedulingClass", wintypes.DWORD),
        ("IoInfo", ctypes.c_ulonglong * 6),
        ("ProcessMemoryLimit", ctypes.c_size_t),
        ("JobMemoryLimit", ctypes.c_size_t),
        ("PeakProcessMemoryUsed", ctypes.c_size_t),
        ("PeakJobMemoryUsed", ctypes.c_size_t),
    ]


user32.CreateDesktopW.restype = wintypes.HANDLE
user32.CreateDesktopW.argtypes = [
    wintypes.LPCWSTR, wintypes.LPCWSTR, ctypes.c_void_p,
    wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p,
]
user32.CloseDesktop.argtypes = [wintypes.HANDLE]
kernel32.CreateJobObjectW.restype = wintypes.HANDLE
kernel32.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
kernel32.SetInformationJobObject.argtypes = [
    wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD,
]
kernel32.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
kernel32.CreateProcessW.argtypes = [
    wintypes.LPCWSTR, wintypes.LPWSTR, ctypes.c_void_p, ctypes.c_void_p, wintypes.BOOL,
    wintypes.DWORD, ctypes.c_void_p, wintypes.LPCWSTR,
    ctypes.POINTER(StartupInfo), ctypes.POINTER(ProcessInformation),
]
kernel32.ResumeThread.argtypes = [wintypes.HANDLE]
kernel32.TerminateProcess.argtypes = [wintypes.HANDLE, wintypes.UINT]
kernel32.WaitForSingleObject.restype = wintypes.DWORD
kernel32.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
kernel32.GetExitCodeProcess.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD)]
kernel32.CloseHandle.argtypes = [wintypes.HANDLE]


def _checked(result):
    if not result:
        raise ctypes.WinError(ctypes.get_last_error())
    return result


def _standard_handle(descriptor: int) -> int:
    handle = msvcrt.get_osfhandle(descriptor)
    os.set_handle_inheritable(handle, True)
    return handle


def _job() -> int:
    """A job that ends every process in it when its handle closes."""
    job = _checked(kernel32.CreateJobObjectW(None, None))
    limits = JobLimits(LimitFlags=KILL_ON_JOB_CLOSE)
    _checked(kernel32.SetInformationJobObject(
        job, EXTENDED_LIMIT_INFORMATION, ctypes.byref(limits), ctypes.sizeof(limits)))
    return job


def run(command: list[str], timeout: float | None = None) -> int:
    """The exit code of ``command``. Raises ``TimeoutError`` at the limit."""
    program = shutil.which(command[0])
    if program is None:
        raise FileNotFoundError(f"program not found: {command[0]}")
    line = ctypes.create_unicode_buffer(subprocess.list2cmdline([program, *command[1:]]))
    name = f"hidden-run-{os.getpid()}"
    desktop = _checked(user32.CreateDesktopW(name, None, None, 0, GENERIC_ALL, None))
    job = _job()
    startup = StartupInfo(
        cb=ctypes.sizeof(StartupInfo), lpDesktop=name, dwFlags=STARTF_USESTDHANDLES,
        hStdInput=_standard_handle(0), hStdOutput=_standard_handle(1),
        hStdError=_standard_handle(2))
    process = ProcessInformation()
    try:
        _checked(kernel32.CreateProcessW(
            None, line, None, None, True, CREATE_SUSPENDED, None, None,
            ctypes.byref(startup), ctypes.byref(process)))
        try:
            _checked(kernel32.AssignProcessToJobObject(job, process.hProcess))
        except OSError:
            kernel32.TerminateProcess(process.hProcess, 1)
            raise
        kernel32.ResumeThread(process.hThread)
        limit = INFINITE if timeout is None else int(timeout * 1000)
        if kernel32.WaitForSingleObject(process.hProcess, limit) == WAIT_TIMEOUT:
            raise TimeoutError(f"ended after {timeout:g} s")
        code = wintypes.DWORD()
        _checked(kernel32.GetExitCodeProcess(process.hProcess, ctypes.byref(code)))
        return code.value
    finally:
        kernel32.CloseHandle(job)
        for handle in (process.hThread, process.hProcess):
            if handle:
                kernel32.CloseHandle(handle)
        user32.CloseDesktop(desktop)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--timeout", type=float, help="seconds before the command is ended")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    arguments = parser.parse_args()
    if not arguments.command:
        parser.error("no command to run")
    try:
        return run(arguments.command, arguments.timeout)
    except OSError as error:
        print(f"hidden_run: {error}", file=sys.stderr)
        return TIMED_OUT if isinstance(error, TimeoutError) else NOT_STARTED


if __name__ == "__main__":
    sys.exit(main())
