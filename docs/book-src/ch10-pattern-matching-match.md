# 10. Pattern Matching (`match`)

`match` branches cleanly on enum variants, `Option[T]`, `Result[T, E]`, integers, booleans, and strings:

```krypt
enum Command:
    Quit
    Move(i64, i64)
    Echo(str)

def run_cmd(cmd: &Command):
    match cmd:
        case Quit:
            println("Shutting down")
        case Move(x, y):
            println("Moving to ({}, {})", x, y)
        case Echo(text):
            println("Echo: {}", text)
```

### Supported `case` Patterns

| Pattern Kind | Syntax Example | Matches |
|--------------|----------------|---------|
| Variant destructuring | `case Move(x, y):`, `case Some(v):`, `case Err(e):` | Variants carrying payloads |
| Unit variant | `case Quit:`, `case None:` | Payload-free variants |
| Literal | `case 0:`, `case true:`, `case "help":` | Exact integer, bool, or `str` values |
| Variable binding | `case code:` | Matches anything and binds value to `code` |
| Wildcard | `case _:` | Matches anything without binding |

### Key Behavior: `match` Borrows Variables

Matching on a variable **borrows** it rather than moving it, so non-`Copy` structs or enums remain valid after the `match` block (if payload bindings are copied or borrowed as references):

```krypt
let msg: Result[i64, str] = Ok(42)
match msg:
    case Ok(n):
        println("Got {}", n)
    case Err(e):
        println("Failed: {}", e)
```

### Following a message through a retry

A queued message has no server ID yet. A successful send has an ID, and a failed send has a reason. An enum lets each state carry exactly the information the display function needs.

Run [delivery.kr](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/delivery.kr) with `kryptc run examples/guide/delivery.kr` from the repository root.

```krypt
enum Delivery:
    Queued
    Sent(i64)
    Failed(str)

def describe(state: &Delivery):
    match state:
        case Queued:
            println("Waiting to send")
        case Sent(id):
            println("Sent message {}", id)
        case Failed(reason):
            println("Retry because {}", reason)

def main():
    let mut state = Delivery.Queued
    describe(&state)
    state = Delivery.Failed("offline")
    describe(&state)
    state = Delivery.Sent(42)
    describe(&state)
```

Expected output

```text
Waiting to send
Retry because offline
Sent message 42
```

`case Sent(id)` introduces an integer for that arm. `case Failed(reason)` introduces a string view. Neither binding is available in the other arm. This keeps the display code from reading a server ID while a message is still queued.

`describe` accepts a shared reference. The caller keeps ownership and can replace the state after each call because the temporary borrow ends when the call returns. The three assignments simulate a retry without a network connection.
