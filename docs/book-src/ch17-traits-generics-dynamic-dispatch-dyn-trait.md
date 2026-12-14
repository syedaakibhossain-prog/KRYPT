# 17. Traits, Generics & Dynamic Dispatch (`dyn Trait`)

### Traits & Static Polymorphism (Generics)

Define shared interfaces with `trait` and implement them for types using `impl TraitName for TypeName:`.

Generic functions (`def f[T: Trait](...)`), structs (`struct Pair[A, B]:`), enums (`enum Either[L, R]:`), and `impl[T]` blocks are **monomorphized** at compile time—`kryptc` generates specialized C code for each concrete type you use, giving zero-overhead static dispatch:

```krypt
trait Summarizable:
    def summary(&self) -> str

struct Article:
    title: str

struct Note:
    body: str

impl Summarizable for Article:
    def summary(&self) -> str:
        return self.title

impl Summarizable for Note:
    def summary(&self) -> str:
        return self.body

def print_item[T: Summarizable](item: &T):
    println("Summary: {}", item.summary())
```

Multiple bounds on one type parameter are joined with `+`, e.g. `def log_pair[T: Printable + Hashable](x: &T):`.

### Generic Structs & Type Inference

```krypt
struct Pair[A, B]:
    first: A
    second: B

impl[A, B] Pair[A, B]:
    def get_first(&self) -> A:
        return self.first

def main():
    let p = Pair(first: 42, second: "answer")
    println("first = {}, second = {}", p.get_first(), p.second)
```

### Dynamic Dispatch (`&dyn Trait` / `&mut dyn Trait`)

Monomorphized `[T: Trait]` works great when every call site knows a single concrete `T`, **but** you cannot store two different struct types (`Server` and `Worker`) in the same `Vec` using static generics alone.

Use a **trait object reference** (`&dyn Trait` or `&mut dyn Trait`) when you want **runtime polymorphism** and heterogeneous collections:

```krypt
trait Describable:
    def describe(&self) -> str

struct Server:
    port: i64

struct Worker:
    id: i64

impl Describable for Server:
    def describe(&self) -> str:
        return "http-server"

impl Describable for Worker:
    def describe(&self) -> str:
        return "bg-worker"

def inspect(item: &dyn Describable):
    println("component: {}", item.describe())

def main():
    let srv = Server(port: 8080)
    let wrk = Worker(id: 1)

    # Coerces &Server and &Worker automatically to &dyn Describable
    inspect(&srv)
    inspect(&wrk)

    # Store mixed concrete types in one Vec!
    let components: Vec[&dyn Describable] = [&srv, &wrk]
    for c in components:
        println("list: {}", c.describe())
```

#### Rules for `dyn Trait`

1. **Always behind a reference**: Write `&dyn Trait` (shared) or `&mut dyn Trait` (exclusive mutable). Bare `dyn Trait` values are rejected at compile time.
2. **Object safety**: Every method in a trait used with `dyn Trait` must take `&self` or `&mut self` and cannot use `Self` in its parameters or return type.
3. **Mutability respected**: You cannot call an `&mut self` trait method on an immutable `&dyn Trait`, and `&T` cannot coerce to `&mut dyn Trait`.
4. **Under the hood**: `&dyn Trait` lowers in C99 to a 2-pointer fat pointer `{ void* data; const VTable_Trait* vtable; }` with zero heap allocation.
