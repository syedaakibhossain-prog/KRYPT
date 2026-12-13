# 16. Collections & Memory Primitives (`Vec`, `&[T]`, `Box`)

### `Vec[T]` (Dynamic Heap Array)

Create vectors with literals (`[1, 2, 3]`), `Vec[T].new()`, or `Vec.new()` (when annotated):

```krypt
let mut nums = [10, 20, 30]
nums.push(40)
nums[0] = 5               # Bounds-checked indexing
let last = nums.pop()     # Returns Option[i64]
let maybe = nums.get(2)   # Returns Option[i64]
let borrowed = nums.at(1) # Bounds-checked &T borrow (works for non-Copy elements too)
```

`Vec[T]` is owned and automatically frees its elements and buffer at scope exit.

### Slices (`&[T]`)

Borrow a read-only view of a `Vec[T]` via `.as_slice()` or `&vec` (when typed `&[T]`):

```krypt
def sum(xs: &[i64]) -> i64:
    let mut total = 0
    for x in xs:
        total += x
    return total
```

### `Box[T]` (Owned Heap Pointer)

Allocate a single value on the heap—ideal for recursive structs like linked lists and trees:

```krypt
struct Node:
    val: i64
    next: Option[Box[Node]]

let b = Box.new(42)
assert(*b == 42, "deref Box")
let val = b.into_inner()  # Moves value out and frees the Box
```
