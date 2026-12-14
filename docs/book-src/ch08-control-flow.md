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
