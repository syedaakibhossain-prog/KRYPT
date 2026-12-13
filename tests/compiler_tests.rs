use kryptc::{check_source, compile_to_c};

#[test]
fn compiles_hello_with_option_and_for_loop() {
    let src = r#"
def safe_div(a: i64, b: i64) -> Option[i64]:
    if b == 0:
        return None
    return Some(a / b)

def main() -> i64:
    let mut sum = 0
    for i in 0..5:
        sum += i
    match safe_div(sum, 2):
        case Some(v):
            println("half = {}", v)
        case None:
            println("none")
    return 0
"#;
    let c = compile_to_c(src).expect("should compile");
    assert!(c.contains("krypt_main"));
    assert!(c.contains("Option_i64"));
}

#[test]
fn rejects_use_after_move() {
    let src = r#"
def take(s: String):
    println("{}", s)

def main():
    let s = String.from("krypt")
    take(s)
    println("{}", s)
"#;
    let err = check_source(src).expect_err("expected use-after-move error");
    assert!(
        err.message.contains("moved"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_mutate_while_shared_borrowed() {
    let src = r#"
def main():
    let mut x = 10
    let r = &x
    x = 20
    println("{}", *r)
"#;
    let err = check_source(src).expect_err("expected borrow conflict");
    assert!(
        err.message.contains("borrowed"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_double_mut_borrow() {
    let src = r#"
def main():
    let mut x = 10
    let r1 = &mut x
    let r2 = &mut x
    *r1 = 1
    *r2 = 2
"#;
    let err = check_source(src).expect_err("expected double mut borrow error");
    assert!(
        err.message.contains("borrowed"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn allows_sequential_mut_borrow_and_drop() {
    let src = r#"
def bump(x: &mut i64):
    *x += 1

def main():
    let mut n = 41
    bump(&mut n)
    assert(n == 42, "expected 42")
    let s = String.from("ok")
    println("{}", s)
"#;
    let c = compile_to_c(src).expect("should compile");
    assert!(c.contains("krypt_string_drop"));
}

#[test]
fn rejects_returning_reference_to_local() {
    let src = r#"
def bad() -> &i64:
    let x = 5
    return &x

def main():
    return
"#;
    let err = check_source(src).expect_err("expected dangling reference error");
    assert!(
        err.message.contains("local variable"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn compiles_struct_enum_and_result() {
    let src = r#"
struct Vec2:
    x: i64
    y: i64

enum Cmd:
    Move(i64, i64)
    Stop

def run(c: &Cmd) -> Result[i64, str]:
    match c:
        case Move(dx, dy):
            return Ok(dx + dy)
        case Stop:
            return Err("stopped")

def main():
    let v = Vec2(x: 3, y: 4)
    let c = Move(v.x, v.y)
    match run(&c):
        case Ok(total):
            println("total = {}", total)
        case Err(e):
            println("err = {}", e)
"#;
    let c = compile_to_c(src).expect("should compile");
    assert!(c.contains("typedef struct"));
    assert!(c.contains("Cmd_Tag_Move"));
    assert!(c.contains("Result_i64_str"));
}
