# 16. Collections & Memory Primitives (`Vec`, `&[T]`, `Box`, `HashMap`)

### `Vec[T]` — Growable Dynamic Arrays

Create vectors using literals `[1, 2, 3]`, explicit `Vec[T].new()`, or `Vec.new()` (with an annotation):

```krypt
def main():
    let mut nums = [10, 20, 30]
    nums.push(40)
    nums[0] = 5                  # Bounds-checked index write
    println("len = {}, first = {}", nums.len(), nums[0])

    match nums.pop():            # Removes and returns Option[i64]
        case Some(last):
            println("popped {}", last)
        case None:
            println("empty")

    let maybe = nums.get(1)      # Safe bounds-checked lookup -> Option[i64]
    let borrowed = nums.at(1)    # Returns &T (works even when T is non-Copy like String!)
```

### Sorting a vector in place

Bubble sort is a small example of why a function might need `&mut Vec[i64]`. The caller owns the vector. During the call, the sorter has exclusive access to swap neighboring values. After the call, the caller reads the same vector in sorted order.

Run [bubble_sort.kr](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/bubble_sort.kr) with `kryptc run examples/guide/bubble_sort.kr` from the repository root.

```krypt
def bubble_sort(values: &mut Vec[i64]):
    let mut end = values.len()
    while end > 1:
        let mut changed = false
        for i in 1..end:
            let left = values[i - 1]
            let right = values[i]
            if left > right:
                values[i - 1] = right
                values[i] = left
                changed = true
        if not changed:
            break
        end -= 1

@test
def test_sort():
    let mut empty: Vec[i64] = Vec.new()
    bubble_sort(&mut empty)
    assert(empty.len() == 0, "empty input")
    let mut data = [3, -1, 3, 0]
    bubble_sort(&mut data)
    assert(data[0] == -1 and data[1] == 0, "smallest first")
    assert(data[2] == 3 and data[3] == 3, "keep duplicates")

def main():
    let mut data = [4, 1, 3, 2]
    bubble_sort(&mut data)
    println("{} {} {} {}", data[0], data[1], data[2], data[3])
```

Expected output

```text
1 2 3 4
```

The upper bound of `1..end` is excluded. Starting at one makes `i - 1` a valid left index. Reading both integers into locals before writing either slot preserves the original pair.

| Pass | Values after the pass | What changed |
|---|---|---|
| 1 | `1 3 2 4` | The largest value reached the last slot. |
| 2 | `1 2 3 4` | The next largest reached the slot before it. |
| 3 | `1 2 3 4` | No swaps were needed, so the loop stopped. |

Each pass shortens the unsorted prefix by one. The algorithm needs constant extra storage. The worst case takes quadratic time, while an already sorted vector needs only one scan. The `end > 1` guard skips both empty and single-element inputs. Run `kryptc test examples/guide/bubble_sort.kr` to check empty input, negative values and duplicates.

### Choosing an element access method

| Expression | Result | Element requirement | Out of bounds |
|---|---|---|---|
| `items[i]` as a value | `T` | `Copy` | Runtime error |
| `items.get(i)` | `Option[T]` | `Copy` | `None` |
| `items.at(i)` | `&T` | Any element type | Runtime error |

A `Task` with an owned `String` moves by default. Borrow it with `at` to read the title. If the index comes from user input, check it against `0` and `items.len()` before calling `at`.

```krypt
struct Task:
    title: String

def print_tasks(items: &[Task]):
    for i in 0..items.len():
        let task = items.at(i)
        println("{}", task.title.as_str())

def main():
    let mut tasks: Vec[Task] = Vec.new()
    tasks.push(Task(title: String.from("Check the compiler")))
    print_tasks(&tasks)
    tasks.push(Task(title: String.from("Run the tests")))
    println("tasks = {}", tasks.len())
```

The loan ends when `print_tasks` returns, so the caller can push another task. Borrowing an indexed expression with `&items[i]` can still trigger an index-move diagnostic for a non-`Copy` element. Use `items.at(i)` directly.

### `&[T]` borrowed slices

A slice `&[T]` is a lightweight, non-owning `{ ptr, len }` view over contiguous elements in a `Vec[T]`. Functions taking `&[T]` can read any vector without copying or taking ownership:

```krypt
def sum_slice(xs: &[i64]) -> i64:
    let mut total = 0
    for x in xs:
        total += x
    return total

def main():
    let nums = [1, 2, 3, 4]
    println("sum via & = {}", sum_slice(&nums))
    println("sum via method = {}", sum_slice(nums.as_slice()))
```

### `Box[T]` — Single-Value Heap Allocation

`Box[T]` places a single value on the heap behind a deterministic owned pointer. Its main use case is **recursive data structures** (like linked lists and trees) whose size wouldn't otherwise be finite on the stack:

```krypt
enum List:
    Nil
    Cons(i64, Box[List])

def sum_list(node: &List) -> i64:
    match node:
        case Nil:
            return 0
        case Cons(head, tail):
            return head + sum_list(&*tail)

def main():
    let b = Box.new(99)
    assert(*b == 99, "deref Copy Box value")
    let inner = b.into_inner()   # Unboxes value and frees Box immediately
    println("unboxed = {}", inner)
```

### `HashMap[K, V]` — Fast Key-Value Lookup

`HashMap[K, V]` is an owned open-addressed hash table supporting **integer, `bool`, `str`, and `String`** keys:

```krypt
def main():
    let mut counts: HashMap[String, i64] = HashMap.new()
    counts.insert(String.from("krypt"), 1)
    counts.insert(String.from("rust"), 2)

    # Note: Lookup methods on HashMap[String, V] accept str literals or &String!
    assert(counts.contains_key("krypt"), "has krypt")

    match counts.get("krypt"):
        case Some(n):
            println("krypt count = {}", n)
        case None:
            println("missing")

    let removed = counts.remove("rust")  # Returns Option[V]
    println("remaining len = {}", counts.len())
```

| Method | Signature | Notes |
|--------|-----------|-------|
| `HashMap[K, V].new()` | `() -> HashMap[K, V]` | Creates an empty map (`let mut m: HashMap[K, V] = HashMap.new()` also works) |
| `.insert(k, v)` | `(&mut self, K, V) -> ()` | Inserts or overwrites a key-value pair |
| `.get(k)` | `(&self, K \| str \| &String) -> Option[V]` | Requires `V` to be `Copy` |
| `.contains_key(k)` | `(&self, K \| str \| &String) -> bool` | Checks key membership |
| `.remove(k)` | `(&mut self, K \| str \| &String) -> Option[V]` | Removes key and returns old value if present |
| `.len()` / `.is_empty()` | `(&self) -> i64` / `bool` | Entry count check |
