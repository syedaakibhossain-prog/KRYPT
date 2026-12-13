use kryptc::{check_source, compile_to_c};
use kryptc::project::parse_manifest;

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
    assert!(c.contains("struct Vec2"));
    assert!(c.contains("Cmd_Tag_Move"));
    assert!(c.contains("Result_i64_str"));
}

#[test]
fn compiles_impl_methods_and_receivers() {
    let src = r#"
struct Counter:
    value: i64

impl Counter:
    def new(start: i64) -> Counter:
        return Counter(value: start)

    def get(&self) -> i64:
        return self.value

    def inc(&mut self, by: i64):
        self.value += by

    def consume(self) -> i64:
        return self.value

def main():
    let mut c = Counter.new(10)
    c.inc(5)
    assert(c.get() == 15, "counter should be 15")
    let final_val = c.consume()
    println("{}", final_val)
"#;
    let c = compile_to_c(src).expect("should compile impl methods");
    assert!(c.contains("kr_m_Counter_new"));
    assert!(c.contains("kr_m_Counter_inc"));
    assert!(c.contains("kr_m_Counter_consume"));
}

#[test]
fn compiles_vec_slice_indexing_and_box() {
    let src = r#"
struct Node:
    val: i64
    next: Option[Box[Node]]

def sum_all(xs: &[i64]) -> i64:
    let mut total = 0
    for x in xs:
        total += x
    return total

def main():
    let mut v = [1, 2, 3]
    v.push(4)
    v[1] = 20
    let s: &[i64] = &v
    assert(sum_all(s) == 28, "sum should be 28")

    let b = Box.new(77)
    assert(*b == 77, "box deref")
    let inner = b.into_inner()
    assert(inner == 77, "box into_inner")

    let head = Node(val: 1, next: Some(Box.new(Node(val: 2, next: None))))
    println("head={}", head.val)
"#;
    let c = compile_to_c(src).expect("should compile Vec, Slice, Box, and recursive Node");
    assert!(c.contains("Vec_i64"));
    assert!(c.contains("Slice_i64"));
    assert!(c.contains("Box_Node"));
    assert!(c.contains("krypt_bounds_check"));
}

#[test]
fn compiles_traits_and_generics_with_monomorphization() {
    let src = r#"
trait Printable:
    def score(&self) -> i64

struct Player:
    pts: i64

impl Printable for Player:
    def score(&self) -> i64:
        return self.pts

struct Pair[A, B]:
    first: A
    second: B

impl[A, B] Pair[A, B]:
    def get_first(&self) -> A:
        return self.first

def show_score[T: Printable](x: &T):
    println("score={}", x.score())

def main():
    let p = Player(pts: 99)
    show_score(&p)
    let pair = Pair[i64, str](first: 7, second: "lucky")
    println("{} {}", pair.get_first(), pair.second)
"#;
    let c = compile_to_c(src).expect("should compile traits and generics");
    assert!(c.contains("Pair__i64__str"));
    assert!(c.contains("show_score__Player"));
    assert!(c.contains("kr_m_Player_score"));
}

#[test]
fn rejects_unsatisfied_trait_bound() {
    let src = r#"
trait Printable:
    def score(&self) -> i64

struct Plain:
    x: i64

def show_score[T: Printable](x: &T):
    println("{}", x.score())

def main():
    let p = Plain(x: 1)
    show_score(&p)
"#;
    let err = check_source(src).expect_err("expected trait bound failure");
    assert!(
        err.message.contains("does not implement trait 'Printable'"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_missing_trait_method() {
    let src = r#"
trait Printable:
    def format(&self) -> str

struct Item:
    id: i64

impl Printable for Item:
    def other(&self) -> str:
        return "oops"

def main():
    return
"#;
    let err = check_source(src).expect_err("expected missing trait method error");
    assert!(
        err.message.contains("missing required method 'format'"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn compiles_unsafe_raw_pointers_and_extern_c() {
    let src = r#"
extern "C":
    def abs(x: i32) -> i32
    def malloc(size: usize) -> *mut u8
    def free(ptr: *mut u8)

def main():
    let mut x: i32 = -12
    let p: *mut i32 = &mut x as *mut i32
    assert(not p.is_null(), "not null")
    unsafe:
        *p = abs(*p)
        let buf = malloc(16 as usize)
        free(buf)
    assert(x == 12, "abs worked")
"#;
    let c = compile_to_c(src).expect("should compile unsafe + FFI");
    assert!(c.contains("/* unsafe */"));
    assert!(c.contains("abs("));
}

#[test]
fn rejects_raw_pointer_deref_outside_unsafe() {
    let src = r#"
def main():
    let x = 10
    let p: *i64 = &x as *i64
    let v = *p
    println("{}", v)
"#;
    let err = check_source(src).expect_err("expected unsafe error");
    assert!(
        err.message.contains("unsafe"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_extern_call_outside_unsafe() {
    let src = r#"
extern "C":
    def abs(x: i32) -> i32

def main():
    let y = abs(-5 as i32)
    println("{}", y)
"#;
    let err = check_source(src).expect_err("expected unsafe error for extern call");
    assert!(
        err.message.contains("unsafe"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn parses_krypt_toml_manifest() {
    let toml = r#"
[package]
name = "engine"
version = "0.2.0"
entry = "src/app.kr"

[build]
libs = ["m", "pthread"]
cc_flags = ["-O3", "-Wall"]
"#;
    let m = parse_manifest(toml).expect("should parse manifest");
    assert_eq!(m.name, "engine");
    assert_eq!(m.version, "0.2.0");
    assert_eq!(m.entry, "src/app.kr");
    assert_eq!(m.libs, vec!["m", "pthread"]);
    assert_eq!(m.cc_flags, vec!["-O3", "-Wall"]);
}

#[test]
fn compiles_try_operator_on_result_and_option() {
    let src = r#"
def parse_pos(n: i64) -> Result[i64, str]:
    if n <= 0:
        return Err("must be positive")
    return Ok(n)

def check_unit(ok: bool) -> Result[(), str]:
    if not ok:
        return Err("failed check")
    return Ok(())

def add_positive(a: i64, b: i64) -> Result[i64, str]:
    check_unit(true)?
    let x = parse_pos(a)?
    let y = parse_pos(b)?
    return Ok(x + y)

def half_even(n: i64) -> Option[i64]:
    if n % 2 != 0:
        return None
    return Some(n / 2)

def quarter(n: i64) -> Option[i64]:
    let h = half_even(n)?
    let q = half_even(h)?
    return Some(q)

def main() -> Result[(), str]:
    let sum = add_positive(3, 4)?
    assert(sum == 7, "sum == 7")
    match quarter(12):
        case Some(v):
            assert(v == 3, "quarter == 3")
        case None:
            return Err("unexpected none")
    return Ok(())
"#;
    let c = compile_to_c(src).expect("should compile ? on Result and Option");
    assert!(c.contains("is_ok"));
    assert!(c.contains("is_some"));
}

#[test]
fn rejects_try_operator_in_incompatible_return() {
    let src = r#"
def fail_fast() -> Result[i64, str]:
    return Err("boom")

def main():
    let _x = fail_fast()?
"#;
    let err = check_source(src).expect_err("expected ? return type error");
    assert!(
        err.message.contains("'?'"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_try_operator_with_mismatched_error_type() {
    let src = r#"
def fail_int() -> Result[i64, i64]:
    return Err(404)

def caller() -> Result[i64, str]:
    let v = fail_int()?
    return Ok(v)

def main():
    return
"#;
    let err = check_source(src).expect_err("expected ? error type mismatch");
    assert!(
        err.message.contains("incompatible error type"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn compiles_std_fs_io_env() {
    let src = r#"
import std.fs
import std.io
import std.env

def main() -> Result[(), str]:
    let args = std.env.args()
    if args.len() > 0:
        println("prog = {}", args.at(0))

    match std.env.var("PATH"):
        case Some(val):
            println("PATH len = {}", val.len())
        case None:
            std.io.eprintln("PATH not set")

    if std.fs.exists("Cargo.toml"):
        let text = std.fs.read_to_string("Cargo.toml")?
        println("bytes = {}", text.len())

    std.fs.write_file("out.txt", "hello krypt")?
    let line = std.io.read_line()?
    println("line = {}", line)
    return Ok(())
"#;
    let c = compile_to_c(src).expect("should compile std.fs, std.io, std.env");
    assert!(c.contains("krypt_fs_read_to_string"));
    assert!(c.contains("krypt_fs_write_file"));
    assert!(c.contains("krypt_fs_exists"));
    assert!(c.contains("krypt_io_read_line"));
    assert!(c.contains("krypt_env_args"));
    assert!(c.contains("krypt_env_var"));
    assert!(c.contains("fprintf(stderr"));
}

#[test]
fn rejects_unimported_std_module() {
    let src = r#"
def main():
    if std.fs.exists("Cargo.toml"):
        println("exists")
"#;
    let err = check_source(src).expect_err("expected missing std.fs import error");
    assert!(
        err.message.contains("not imported"),
        "unexpected error: {}",
        err.message
    );
}

