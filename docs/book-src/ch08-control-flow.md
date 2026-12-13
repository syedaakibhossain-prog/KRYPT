# 8. Control Flow

### `if` / `elif` / `else`

Conditions must evaluate to `bool` (there is no implicit truthiness on integers or strings):

```krypt
def classify(n: i64) -> str:
    if n < 0:
        return "negative"
    elif n == 0:
        return "zero"
    else:
        return "positive"
```

### `while` Loops

```krypt
let mut i = 1
while i <= 5:
    println("i = {}", i)
    i += 1
```

### `for` Range Loops

Iterate over integer (`i64`) ranges using `..` (exclusive end) or `..=` (inclusive end):

```krypt
# Prints 0, 1, 2, 3, 4
for i in 0..5:
    println("{}", i)

# Prints 1, 2, 3, 4, 5
for i in 1..=5:
    println("{}", i)
```

Both `break` and `continue` are supported inside `while` and `for` loops.
