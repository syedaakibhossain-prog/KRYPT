# 8. Control Flow

### `if` / `elif` / `else`

Conditions must evaluate strictly to `bool` (integers and strings are **not** implicitly truthy):

```krypt
def grade(score: i64) -> str:
    if score >= 90:
        return "A"
    elif score >= 80:
        return "B"
    elif score >= 70:
        return "C"
    else:
        return "F"
```

### `while` Loops

Repeat a block while a `bool` condition holds:

```krypt
let mut n = 1
while n < 100:
    n *= 2
println("first power >= 100 is {}", n)
```

### `for` Loops (Ranges & Collections)

Iterate over integer ranges (`start..end` exclusive, `start..=end` inclusive) or directly over `Vec[T]` and `&[T]` elements:

```krypt
# Exclusive range: 0, 1, 2, 3, 4
for i in 0..5:
    println("index = {}", i)

# Inclusive range: 1, 2, 3, 4, 5
for i in 1..=5:
    println("step = {}", i)

# Collection iteration
let primes = [2, 3, 5, 7]
for p in primes:
    println("prime = {}", p)
```

### `break` and `continue`

Both `while` and `for` loops support `break` (exit loop immediately) and `continue` (skip to next iteration). Krypt automatically cleans up any loop-local owned values before jumping.

### Skipping bad readings and stopping at a marker

Suppose a device sends positive measurements, a negative number for a failed reading and zero to end the sample. The value after zero belongs to the next sample. Here is how to process only the first sample.

Run [readings.kr](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/readings.kr) with `kryptc run examples/guide/readings.kr` from the repository root.

```krypt
def main():
    let readings = [12, -1, 18, 0, 99]
    let mut total = 0
    let mut count = 0

    for value in readings:
        if value == 0:
            break
        if value < 0:
            continue
        total += value
        count += 1

    if count == 0:
        println("No readings")
    else:
        println("count = {}, mean = {}", count, (total as f64) / (count as f64))
```

Expected output

```text
count = 2, mean = 15
```

| Value | Action | Running total | Accepted readings |
|---|---|---:|---:|
| 12 | Add the first reading | 12 | 1 |
| -1 | Skip the rest of this iteration | 12 | 1 |
| 18 | Add the next reading | 30 | 2 |
| 0 | Exit the loop | 30 | 2 |
| 99 | Never visited | 30 | 2 |

The guard keeps the denominator nonzero. Converting the operands to `f64` before division preserves a fractional mean. Try `[12, 19, 0]` for a mean of `15.5`, then `[-1, 0]` for the empty case.
