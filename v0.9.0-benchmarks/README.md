# KRYPT v0.9.0-dev matrix multiplication benchmark

This directory is a standalone snapshot of the benchmark and its runtime dependency. The compiler on the repository's main branch is independent of this experiment.

## Reproduce the comparison

With Python 3.9 or later and GCC on PATH, run these commands from the root of this branch.

```sh
cd v0.9.0-benchmarks
python benchmarks/run.py
```

The runner checks all output values before timing and writes `results.csv`, `environment.json` and `report.md` under `target/benchmarks/`. Compare your source hashes with the [recorded environment](benchmarks/results/environment.json). Reruns do not overwrite the [published CSV](benchmarks/results/results.csv).

On this Windows run, all ten multi-row cases improved by 1.23× to 1.57×. The two single-row cases were roughly unchanged. Timings describe this machine and compiler only. This comparison covers forward matrix multiplication, not complete model training.

## Matrix multiplication results

Windows 19045 on Intel(R) Core(TM) i3-5005U CPU @ 2.00GHz. gcc (MinGW.org GCC-6.3.0-1) 6.3.0 targeting mingw32.

Run `python benchmarks/run.py` with GCC on PATH. Both kernels use `-O2 -std=c99 -lm` and identical inputs seeded with 42 and 43. The baseline processes one row in blocks of 32 columns. The current kernel pairs rows in blocks of 64 columns and processes the last odd row separately.

Times are medians of five alternating samples per kernel, each at least 50 ms of C clock time. They include result allocation, a sample read and cleanup. Speedup is baseline time divided by current time. Values below 1 indicate a slowdown. Input setup and backpropagation are excluded. Machine load and timer resolution affect timings.

| Storage | M × K × N | Baseline (µs) | Current (µs) | Speedup | Maximum absolute error |
|---|---|---:|---:|---:|---:|
| f64 | 1 × 64 × 128 | 17.007 | 17.147 | 0.99× | 0 |
| f64 | 32 × 64 × 128 | 480.769 | 378.788 | 1.27× | 0 |
| f64 | 32 × 128 × 10 | 91.743 | 59.172 | 1.55× | 0 |
| f64 | 32 × 784 × 128 | 5555.556 | 3529.412 | 1.57× | 0 |
| f64 | 128 × 128 × 128 | 3857.143 | 2727.273 | 1.41× | 0 |
| f64 | 31 × 65 × 7 | 36.969 | 29.985 | 1.23× | 0 |
| f32 | 1 × 64 × 128 | 11.809 | 11.848 | 1.00× | 0 |
| f32 | 32 × 64 × 128 | 357.143 | 280.899 | 1.27× | 0 |
| f32 | 32 × 128 × 10 | 76.453 | 55.928 | 1.37× | 0 |
| f32 | 32 × 784 × 128 | 5000.000 | 3388.889 | 1.48× | 0 |
| f32 | 128 × 128 × 128 | 3000.000 | 2307.692 | 1.30× | 0 |
| f32 | 31 × 65 × 7 | 32.503 | 23.468 | 1.38× | 0 |

### Source fingerprints

SHA-256 after converting CRLF to LF. The runner rejects incomplete cases, invalid timings and absolute errors above 1e-5 for f32 or 1e-10 for f64.

- benchmarks/matmul.c  
  `f5a81d2b8d119876b9f67b7bbe0753dceb3f2e6d7f18253cd48f9ebb4888f3c6`
- runtime/ml.h  
  `85957a82660a1fae10e219c48300be282b1f93b440b0beb24ea09c595c321c23`
- benchmarks/run.py  
  `23fbd3c1507c1e8d403b3942ff5c1052ccfb9ec2040d3de996744f231131744c`
