"""Build the reference and current kernels together and produce a shareable report."""
import argparse
import csv
import hashlib
import io
import json
import math
import os
import sys
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCES = ("benchmarks/matmul.c", "runtime/ml.h", "benchmarks/run.py")
FLAGS = ["-O2", "-std=c99"]


def output(*cmd):
    return subprocess.check_output(cmd, cwd=ROOT, text=True, encoding="utf-8").strip()


def digest(path):
    # Treat checkouts with CRLF and LF as the same source.
    return hashlib.sha256((ROOT / path).read_bytes().replace(b"\r\n", b"\n")).hexdigest()


def measure():
    with tempfile.TemporaryDirectory() as temp:
        binary = Path(temp) / ("matmul.exe" if os.name == "nt" else "matmul")
        subprocess.run(["gcc", *FLAGS, "benchmarks/matmul.c", "-o", binary, "-lm"],
                       cwd=ROOT, check=True)
        raw = output(binary) + "\n"
    rows = list(csv.DictReader(io.StringIO(raw)))
    shapes = [(1, 64, 128), (32, 64, 128), (32, 128, 10), (32, 784, 128),
              (128, 128, 128), (31, 65, 7)]
    expected = {(dtype, *shape) for dtype in ("f32", "f64") for shape in shapes}
    if len(rows) != len(expected):
        raise ValueError("incomplete benchmark output")
    for row in rows:
        dtype = row["dtype"]
        expected.remove((dtype, int(row["m"]), int(row["k"]), int(row["n"])))
        error = float(row["max_abs_error"])
        if not 0 <= error <= (1e-5 if dtype == "f32" else 1e-10):
            raise ValueError("matrix mismatch")
        for field in ("baseline_us", "current_us", "speedup"):
            value = float(row[field])
            if not math.isfinite(value) or value <= 0:
                raise ValueError("unusable timing")
    return raw, rows


def cpu_name():
    if sys.platform.startswith("linux") and Path("/proc/cpuinfo").is_file():
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.partition(":")[2].strip()
    if os.name == "nt":
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as key:
            return winreg.QueryValueEx(key, "ProcessorNameString")[0].strip()
    return os.uname().machine


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", type=Path, default=ROOT / "target/benchmarks")
    folder = parser.parse_args().out
    system = ("Windows " + str(sys.getwindowsversion().build) if os.name == "nt" else os.uname().sysname + " " + os.uname().release)
    info = {"compiler": output("gcc", "--version").splitlines()[0],
            "target": output("gcc", "-dumpmachine"), "flags": FLAGS + ["-lm"],
            "os": system, "cpu": cpu_name(),
            "source_sha256_lf": {name: digest(name) for name in SOURCES}}
    raw, rows = measure()
    report = ["# Matrix multiplication results", "",
              f"{info['os']} on {info['cpu']}. {info['compiler']} targeting {info['target']}.",
              "", "Run \u0060python benchmarks/run.py\u0060 with GCC on PATH. Both kernels use "
              "\u0060-O2 -std=c99 -lm\u0060 and identical inputs seeded with 42 and 43. "
              "The baseline processes one row in blocks of 32 columns. The current kernel "
              "pairs rows in blocks of 64 columns and processes the last odd row separately.",
              "", "Times are medians of five alternating samples per kernel, each at least "
              "50 ms of C clock time. They include result allocation, a sample read and cleanup. "
              "Speedup is baseline time divided by current time. Values below 1 indicate a slowdown. "
              "Input setup and backpropagation are excluded. Machine load and timer resolution affect timings.",
              "", "| Storage | M × K × N | Baseline (µs) | Current (µs) | Speedup | Maximum absolute error |",
              "|---|---|---:|---:|---:|---:|"]
    for r in rows:
        report.append("| {dtype} | {m} × {k} × {n} | {baseline_us} | {current_us} | {speedup}× | {max_abs_error} |".format(**r))
    report.extend(["", "## Source fingerprints", "",
                   "SHA-256 after converting CRLF to LF. The runner rejects incomplete cases, "
                   "invalid timings and absolute errors above 1e-5 for f32 or 1e-10 for f64.", ""])
    report.extend(f"- {name}  \n  \u0060{sha}\u0060" for name, sha in info["source_sha256_lf"].items())
    folder.mkdir(exist_ok=True, parents=True)
    for name, text in [("results.csv", raw), ("environment.json", json.dumps(info, indent=2) + "\n"),
                       ("report.md", "\n".join(report) + "\n")]:
        (folder / name).write_bytes(text.encode("utf-8"))
    print(raw, end="")


if __name__ == "__main__":
    main()
