# 23. Structured Concurrency (`parallel:`, `spawn`, `Channel[T]`, `Mutex[T]`)

Krypt groups spawned tasks in a `parallel:` block. The checker tracks borrowed captures and restricts which values may cross thread boundaries. Code using raw pointers or foreign functions must also follow the synchronization rules of that code.

### Scoped `parallel:` Blocks & `spawn`

Every `spawn` expression must live inside a `parallel:` block and immediately launches an OS thread (`pthread` on POSIX, `CreateThread` on Windows), returning a `JoinHandle[T]`:

```krypt
def partial_sum(xs: &[i64], start: i64, end: i64) -> i64:
    let mut sum = 0
    for i in start..end:
        sum += xs[i]
    return sum

def main():
    let mut data = [1, 2, 3, 4, 5, 6]
    let mut s1 = 0
    let mut s2 = 0

    parallel:
        let h1 = spawn partial_sum(&data, 0, 3)
        let h2 = spawn partial_sum(&data, 3, 6)
        s1 = h1.join()
        s2 = h2.join()

    # Outer borrows end when `parallel:` finishes:
    data.push(7)
    println("sum = {}", s1 + s2)
```

- **Mandatory Join Guarantee**: Any `JoinHandle[T]` not explicitly consumed by `.join()` is **automatically joined and freed** before the `parallel:` block (or inner scope) exits—even on early `return` or `?`.
- **Non-Escaping Handles**: `JoinHandle[T]` cannot be returned out of a function, assigned to variables declared outside `parallel:`, pushed into an outer `Vec`, or sent into another `spawn`.
- Declare borrowed inputs outside `parallel:`. A spawned task cannot borrow a binding created inside that region, even if the task is joined immediately.
- **Persistent Borrow Locking**: Variables captured by `&` or `&mut` in a `spawn` stay borrowed for the entire `parallel:` region so sibling threads and the parent block obey shared-XOR-mutable exclusivity.

### Thread Safety Rules (`Send` / `Sync`)

| Type | `Send` (Move Across Threads) | `Sync` (Share `&T` Across Threads) | Notes |
|------|------------------------------|------------------------------------|-------|
| Numbers, `bool`, `str`, `String`, `Vec[T]`, `Box[T]`, `Tensor` | Yes (if fields are `Send`) | Yes (if fields are `Sync`) | Safe to own or read-share |
| `Channel[T]`, `Mutex[T]` | Yes (`T: Send`, no `&` refs) | Yes (`T: Send`, no `&` refs) | Designed for `&Channel` / `&Mutex` sharing |
| `*T`, `*mut T`, `fn(...)`, `&dyn Trait` | No | No | Rejected at compile time |
| `Tape`, `Var` | No | No | Autograd arena is thread-local |
| `&T` | Yes if `T: Sync` (must outlive `parallel:`) | Yes if `T: Sync` | Must borrow from outside `parallel:` |
| `&mut T` | Yes if `T: Send` (must outlive `parallel:`) | No | Exclusive to a single `spawn` |

### Message Passing with `Channel[T]`

`Channel[T]` is an unbounded, mutex-and-condition-variable synchronized queue:

```krypt
def producer(ch: &Channel[String]):
    ch.send(String.from("alpha"))
    ch.send(String.from("beta"))
    ch.close()

def consumer(ch: &Channel[String]) -> i64:
    let mut count = 0
    while true:
        match ch.recv():
            case Some(_msg):
                count += 1
            case None:
                break
    return count
```

| Method | Signature | Behavior |
|--------|-----------|----------|
| `Channel.new()` / `Channel[T].new()` | `() -> Channel[T]` | Creates a new synchronized FIFO channel (`T: Send`, no `&` refs) |
| `.send(val)` | `(&self, val: T)` | Moves `val` into the channel and wakes a waiting receiver |
| `.recv()` | `(&self) -> Option[T]` | Blocks until a value arrives or channel closes (`None` when drained & closed) |
| `.close()` | `(&self)` | Closes the channel and wakes all waiting receivers |

### Collecting results from two producers

Two workers each send two integers. Either worker can send first. The main thread needs a count and a sum, so it can process the messages in any order.

Run [channels.kr](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/channels.kr) with `kryptc run examples/guide/channels.kr` from the repository root.

```krypt
def produce(ch: &Channel[i64], value: i64):
    ch.send(value)
    ch.send(value + 1)

def main():
    let ch: Channel[i64] = Channel.new()
    parallel:
        let first = spawn produce(&ch, 10)
        let second = spawn produce(&ch, 20)

    ch.close()
    let mut total = 0
    let mut count = 0
    while true:
        match ch.recv():
            case Some(n):
                total += n
                count += 1
            case None:
                break
    println("received = {}, total = {}", count, total)
```

Expected output

```text
received = 4, total = 62
```

The first worker sends 10 and 11. The second sends 20 and 21. The total stays at 62 even if their sends interleave.

The order of the three steps matters.

1. Leaving `parallel:` joins both workers. The unbounded queue can hold all four messages while the main thread waits.
2. The main thread closes the channel after both producers finish. Closing wakes receivers and leaves queued messages available.
3. The loop drains the queue. Only a closed, empty channel returns `None`.

If you omit `close()`, the receiver can wait forever for a fifth message. If each worker closes the channel on its own, one worker may close it while the other still has work. Let the code that knows all producers have finished close it.

### Shared State with `Mutex[T]`

`Mutex[T]` pairs a heap-allocated `T` with an OS mutex and provides scoped locked access:

```krypt
def add_one(v: &mut i64) -> i64:
    *v += 1
    return *v

def main():
    let mtx = Mutex.new(0)
    parallel:
        spawn mtx.with(add_one)
        spawn mtx.with(add_one)
    assert(mtx.get() == 2, "safe atomic increments")
```

| Method | Signature | Behavior |
|--------|-----------|----------|
| `Mutex.new(val)` | `(T) -> Mutex[T]` | Wraps an owned `Send` value in a heap mutex |
| `.with(f)` | `(&self, f: fn(&mut T) -> R) -> R` | Locks mutex, runs `f(&mut val)`, unlocks (`R: Send`, no escaping refs) |
| `.get()` | `(&self) -> T` | Locks and copies `val` (for `Copy` inner types) |
| `.set(val)` | `(&self, val: T)` | Locks, drops previous value if needed, and stores `val` |
