# Krypt v1.0.0 dense matrix multiplication benchmark

To build the C harness directly, run these commands from the repository root after creating the Cargo target directory with `cargo build --locked`.

```sh
gcc -O2 -std=c99 benchmarks/matmul.c -o target/matmul -lm
./target/matmul
```

On Windows, run `./target/matmul.exe`. Both kernels run in the same executable. Each case first compares all output values for seeded matrices of shape M × K and K × N. A mismatch above 1e-5 for Float32 or 1e-10 for Float64 fails the run. The baseline is the previous 32-column, single-row kernel from the Float32 development build. The current kernel processes pairs of rows in 64-column blocks and handles an unpaired row separately.

Each timing is the median of five samples per kernel. A sample repeats the operation for at least 50 ms of C `clock()` time, including output allocation, reading one result element and freeing the output. Input setup is excluded. The order alternates to reduce bias. The speedup column divides the baseline median by the current median. Results depend on compiler, processor, system load and timer resolution.

## Reproducible run

Run `python benchmarks/run.py` from the project root with Python 3.9 or later and GCC on PATH. The runner creates `target/benchmarks/`, validates all twelve cases and records the compiler, CPU, target, flags and source hashes. Use `--out <directory>` to choose another output directory.

See the [recorded report](results/report.md), [CSV](results/results.csv), [environment](results/environment.json) and [standalone source snapshot](https://github.com/syedaakibhossain-prog/KRYPT/tree/benchmarks-v0.9.0/v0.9.0-benchmarks). The baseline is the earlier v0.8 development kernel. Timings cover forward multiplication only.
