# 9. Structs & Enums

### Structs

Define product types with `struct` and construct them with **named fields**:

```krypt
struct Point:
    x: f64
    y: f64

def distance_sq(p: &Point) -> f64:
    return p.x * p.x + p.y * p.y

def main():
    let mut p = Point(x: 3.0, y: 4.0)
    p.x = 6.0
    println("dist^2 = {}", distance_sq(&p))
```

> **Note:** In v0.1, user-defined `struct` and `enum` values use **move semantics** by default. Pass `&Point` or `&mut Point` when you want to read or mutate without transferring ownership.

### Enums (Tagged Unions)

Enums support unit variants and tuple-data variants:

```krypt
enum Shape:
    Circle(f64)
    Rect(f64, f64)
    Dot
```

You can construct variants either directly or qualified by the enum name:

```krypt
let c = Circle(3.0)
let r = Shape.Rect(4.0, 5.0)
let d = Shape.Dot
```
