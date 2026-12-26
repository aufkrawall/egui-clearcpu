"""Optional build subprocess measurements. No compiler wrapper or persistent logs."""

import ctypes
import os
import sys
import time
from contextlib import contextmanager


def windows_counter():
    # JobObjectBasicAndIoAccountingInformation includes descendants that exit
    # between samples. Keep this process's job handle alive until exit.
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateJobObjectW.restype = ctypes.c_void_p
    job = ctypes.c_void_p(kernel.CreateJobObjectW(None, None))
    if not job or not kernel.AssignProcessToJobObject(job, ctypes.c_void_p(-1)):
        if job:
            kernel.CloseHandle(job)
        return lambda: None

    def sample():
        # 48-byte BASIC_ACCOUNTING followed by six 64-bit IO_COUNTERS.
        data = (ctypes.c_uint64 * 12)()
        if kernel.QueryInformationJobObject(job, 8, data, ctypes.sizeof(data), None):
            return data[10]  # WriteTransferCount
        return None

    return sample


def tree_bytes(root):
    """Logical file sizes including hardlinked names. Never follow directory links."""
    total = 0
    pending = [root]
    try:
        while pending:
            directory = pending.pop()
            with os.scandir(directory) as entries:
                for entry in entries:
                    if directory == root and entry.name == "zig":
                        continue
                    info = entry.stat(follow_symlinks=False)
                    if getattr(info, "st_file_attributes", 0) & 0x400:
                        continue
                    if entry.is_dir(follow_symlinks=False):
                        pending.append(entry.path)
                    elif entry.is_file(follow_symlinks=False):
                        total += info.st_size
    except OSError:
        return None
    return total


def delta(start, end):
    if start is None or end is None:
        return "unavailable"
    return f"{(end - start) / 2**20:+.2f} MiB"


class Metrics:
    def __init__(self, target=None):
        self.target = target
        self.writes = windows_counter() if sys.platform == "win32" else lambda: None

    @contextmanager
    def stage(self, name):
        size = tree_bytes(self.target) if self.target else None
        written = self.writes()
        start = time.perf_counter()
        try:
            yield
        finally:
            elapsed = time.perf_counter() - start
            io = delta(written, self.writes())
            report = f"[metrics] {name} {elapsed:.2f}s | writes {io}"
            if self.target:
                report += f" | target {delta(size, tree_bytes(self.target))}"
            print(report, flush=True)
