"""Exercise the generated native runtime under a platform sanitizer."""

import argparse
import os
from pathlib import Path
import shutil
import sys
import tempfile

from audit_compatibility import ROOT, run


CASES = {
    "tests/fixtures/string_append.kr": "append ok",
    "tests/fixtures/ownership_cleanup.kr": "cleanup ok",
    "examples/ownership.kr": "Backup still alive: Krypt!",
    "examples/hashmap_and_tests.kr": "krypt count = 2",
    "examples/closures_and_hof.kr": "result = 20",
    "examples/parallel_demo.kr": "Channel total = 40",
    "examples/file_tool.kr": "Read 'examples/hello.kr'",
    "examples/ml_minibatch.kr": "3 batches per epoch",
    "examples/ml_float32.kr": "Training accuracy = 1",
    "examples/ml_model.kr": "Predicted classes = 0, 1",
    "examples/ml_training.kr": "Training finished successfully!",
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    args = parser.parse_args()
    compiler = args.compiler.resolve()
    windows = sys.platform == "win32"
    if windows:
        # Use an x86 or x64 Visual Studio developer shell with ASan installed.
        flags = ["cl", "/nologo", "/std:c11", "/Zi", "/fsanitize=address",
                 "/D_CRT_SECURE_NO_WARNINGS", "case.c", "/Fecase.exe", "/link", "/DEBUG"]
    else:
        flags = [os.environ.get("CC", "cc"), "-std=c99", "-O1", "-g",
                 "-fno-omit-frame-pointer", "-fsanitize=address,undefined",
                 "-fno-sanitize-recover=all", "case.c", "-pthread", "-lm", "-o", "case.exe"]
        os.environ["UBSAN_OPTIONS"] = "halt_on_error=1:print_stacktrace=1"
    os.environ["ASAN_OPTIONS"] = "halt_on_error=1" + (
        ":detect_leaks=1" if sys.platform.startswith("linux") else ""
    )
    with tempfile.TemporaryDirectory(prefix="krypt native ") as tmp:
        cwd = Path(tmp)
        (cwd / "examples").mkdir()
        shutil.copyfile(ROOT / "examples/hello.kr", cwd / "examples/hello.kr")
        for path, expected in CASES.items():
            print(f"Checking {path}", flush=True)
            run(cwd, compiler, "emit-c", ROOT / path, "-o", "case.c")
            run(cwd, *flags)
            stdout, stderr = run(cwd, cwd / "case.exe")
            if expected.encode() not in stdout or stderr:
                raise SystemExit(f"{path}: unexpected output {stdout!r} {stderr!r}")
    print(f"PASS {len(CASES)} native sanitizer cases")


if __name__ == "__main__":
    main()
