# 7. Functions

Functions are declared with `def`. Parameters always require explicit types, and return types use `-> Type` (omitted when returning `()`):

```krypt
def add(a: i64, b: i64) -> i64:
    return a + b

def log_value(label: str, val: i64):
    println("{}: {}", label, val)
```

### Mutable Parameters

Function parameters are immutable by default. Prefix a parameter with `mut` to allow reassigning it inside the function body:

```krypt
def clamp_positive(mut n: i64) -> i64:
    if n < 0:
        n = 0
    return n
```

Functions may be defined in any order inside a file; Krypt resolves all top-level definitions in a pre-pass before checking function bodies.
