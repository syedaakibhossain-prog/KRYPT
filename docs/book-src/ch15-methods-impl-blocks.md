# 15. Methods & `impl` Blocks

Attach associated functions and instance methods to any `struct`, `enum`, or primitive type using `impl`:

```krypt
struct Counter:
    value: i64

impl Counter:
    # Associated function (no self)
    def new(start: i64) -> Counter:
        return Counter(value: start)

    # Shared borrow receiver
    def get(&self) -> i64:
        return self.value

    # Mutable borrow receiver
    def add(&mut self, delta: i64):
        self.value += delta

    # By-value receiver (moves ownership if non-Copy)
    def into_value(self) -> i64:
        return self.value
```

Inside `impl` and `trait`, `Self` refers to the implementing type.
