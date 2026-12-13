# 17. Traits & Generics

Define shared behavior with `trait` and implement it with `impl Trait for Type:`. Generic functions, structs, enums, and `impl` blocks are **monomorphized** at compile time with zero runtime overhead:

```krypt
trait Summarizable:
    def summary(&self) -> i64

struct Pair[A, B]:
    first: A
    second: B

impl[A, B] Pair[A, B]:
    def get_first(&self) -> A:
        return self.first

def print_summary[T: Summarizable](item: &T):
    println("Summary = {}", item.summary())
```

Multiple trait bounds can be combined with `+` (e.g., `[T: Printable + Clone]`).
