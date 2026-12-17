"""Compare two local compilers on bundled programs and optionally KRYPT Vision."""

import argparse
from pathlib import Path
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]


def run(cwd, *command, timeout=180):
    result = subprocess.run(command, cwd=cwd, capture_output=True, timeout=timeout)
    if result.returncode:
        raise SystemExit(
            f"{command} exited with {result.returncode}\n"
            + (result.stdout + result.stderr).decode(errors="replace")
        )
    return result.stdout, result.stderr


def compare_program(compilers, cwd, path, *flags):
    # Same executable path for argv[0], including the file_tool example.
    binary = cwd / "audit.exe"
    results = []
    for compiler in compilers:
        run(cwd, compiler, "build", path, *flags, "-o", binary)
        results.append(run(cwd, binary))
        binary.unlink()
    if results[0] != results[1]:
        raise SystemExit(f"Output mismatch for {path}\n{results[0]!r}\n{results[1]!r}")
    print(f"PASS {path}", flush=True)
    return results[1][0].decode()


def check_format(compiler, cwd, paths):
    for path in paths:
        run(cwd, compiler, "fmt", path)
        run(cwd, compiler, "fmt", "--check", path)
    print(f"PASS formatter round trip for {len(paths)} files")


def examples(compilers, cwd):
    shutil.copytree(ROOT / "examples", cwd / "examples")
    for path in sorted((cwd / "examples").glob("*.kr")):
        compare_program(compilers, cwd, path.relative_to(cwd))
    compare_program(compilers, cwd, "examples/modules_demo/src/main.kr")
    compare_program(compilers, cwd, "examples/packages/src/main.kr", "--locked")
    check_format(compilers[1], cwd, sorted((cwd / "examples").rglob("*.kr")))


def compare_training(compilers, src, model_dir, trainer, evaluator, epochs):
    """Require fresh checkpoints and identical training and evaluation results."""
    checkpoints = [model_dir / f"{stem}.ktensor" for stem in ("w1", "b1", "w2", "b2")]
    previous = None
    for compiler in compilers:
        for path in checkpoints:
            path.unlink(missing_ok=True)
        print(f"Training {trainer} with {compiler.name}", flush=True)
        training = run(src, compiler, "run", trainer, timeout=1200)
        losses = [
            float(line.split(" = ")[-1])
            for line in training[0].decode().splitlines() if line.startswith("Epoch ")
        ]
        if len(losses) != epochs or not 0 <= losses[-1] < losses[0]:
            raise SystemExit(f"Unexpected loss history for {trainer}")
        weights = [path.read_bytes() for path in checkpoints]
        evaluation = run(src, compiler, "run", evaluator)
        result = training, weights, evaluation
        if previous is not None and result != previous:
            raise SystemExit(f"Training output, checkpoint or evaluation mismatch for {trainer}")
        previous = result
        print(f"{epochs} epochs, loss {losses[0]} -> {losses[-1]}, "
              f"{evaluation[0].decode().splitlines()[-1]}", flush=True)
    print(f"PASS {trainer} output and four checkpoint files match", flush=True)


def vision(compilers, cwd, project, train=False):
    src = cwd / "src"
    src.mkdir(parents=True)
    shutil.copyfile(project / "krypt.toml", cwd / "krypt.toml")
    for path in (project / "src").glob("*.kr"):
        shutil.copyfile(path, src / path.name)
    files = sorted(src.glob("*.kr"))
    for compiler in compilers:
        for path in files:
            run(src, compiler, "check", path.name)
    print(f"PASS both compilers checked {len(files)} Vision sources")

    for folder, name in [("", "train"), ("mnist", "test")]:
        data = Path("dataset") / folder
        (cwd / data).mkdir(parents=True, exist_ok=True)
        for kind in ["features", "labels"]:
            file = data / f"{kind}_{name}.csv"
            shutil.copyfile(project / file, cwd / file)
    frozen = project / "models/releases/krypt-vision-v2.0-baseline"
    weights = cwd / "models/mnist"
    weights.mkdir(parents=True)
    for name in ["w1", "b1", "w2", "b2"]:
        shutil.copyfile(frozen / f"{name}.ktensor", weights / f"{name}.ktensor")

    training = compare_program(compilers, src, "training_step_test.kr")
    evaluation = compare_program(compilers, src, "evaluate_mnist_test.kr")
    metrics = dict(
        line.split(": ", 1)
        for line in (training + "\n" + evaluation).splitlines()
        if ": " in line
    )
    before = float(metrics["Initial loss"])
    after = float(metrics["Loss after Adam update"])
    if not 0 <= after < before:
        raise SystemExit("Expected an Adam update to reduce loss")
    if int(metrics["Test samples"]) != 10000 or not 0 <= float(metrics["Test accuracy"]) <= 1:
        raise SystemExit("Invalid MNIST sample count or accuracy for the v2.0 baseline")
    print(f"Adam loss {before} -> {after}, MNIST accuracy {metrics['Test accuracy']}")
    if train:
        for kind in ["features", "labels"]:
            file = Path("dataset/mnist") / f"{kind}_train.csv"
            shutil.copyfile(project / file, cwd / file)
        compare_training(compilers, src, cwd, "train_network.kr", "evaluate_network.kr", 200)
        compare_training(compilers, src, weights, "train_mnist.kr", "evaluate_mnist_test.kr", 30)
    check_format(compilers[1], src, files)
    for path in files:
        run(src, compilers[1], "check", path.name)
    print(f"PASS development compiler rechecked {len(files)} formatted Vision sources")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path, help="path to kryptc 0.9.0")
    parser.add_argument("candidate", type=Path, help="path to the development compiler")
    parser.add_argument("--vision", type=Path, help="trusted local KRYPT Vision v2.0 project")
    parser.add_argument("--train", action="store_true", help="also retrain both Vision networks in temporary storage")
    args = parser.parse_args()
    if args.train and not args.vision:
        parser.error("--train requires --vision")
    compilers = args.baseline.resolve(), args.candidate.resolve()
    versions = [run(ROOT, c, "--version")[0].decode().strip() for c in compilers]
    if versions[0] != "kryptc 0.9.0" or versions[1] == versions[0]:
        parser.error("supply v0.9.0 followed by a different development version")
    print(" vs ".join(versions), flush=True)
    with tempfile.TemporaryDirectory(prefix="krypt audit ") as tmp:
        examples(compilers, Path(tmp))
        if args.vision:
            vision(compilers, Path(tmp) / "vision", args.vision.resolve(), args.train)


if __name__ == "__main__":
    main()
