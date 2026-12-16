use kryptc::check_source;

fn rejects(src: &str, expected: &str) {
    match check_source(src) {
        Err(err) => assert!(err.message.contains(expected), "{src}\n{err}"),
        Ok(_) => panic!("unexpectedly accepted:\n{src}"),
    }
}

#[test]
fn alias_of_parameter_can_be_returned() {
    check_source(
        r#"
def forward(x: &i64) -> &i64:
    let a = x
    let b = a
    return b

def main():
    return
"#,
    )
    .unwrap();
}

#[test]
fn shadow_does_not_end_a_surviving_loan() {
    rejects(
        r#"
def main():
    let mut x = 1
    let r = &x
    let alias = r
    let r = 3
    x = 2
    println("{}", *alias)
"#,
        "borrow",
    );
}

#[test]
fn rejects_escaping_inner_reference_assignment() {
    rejects(
        r#"
def main():
    let x = 1
    let mut r = &x
    if true:
        let inner = 2
        r = &inner
    println("{}", *r)
"#,
        "reference",
    );
}

#[test]
fn rejects_returned_local_string_view() {
    rejects(
        r#"
def bad() -> str:
    let name = String.from("krypt")
    let view = name.as_str()
    return view

def main():
    return
"#,
        "local variable",
    );
}

#[test]
fn rejects_inner_closure_environment_escape() {
    rejects(
        r#"
def main():
    let mut f: fn(i64) -> i64 = |x| x
    if true:
        let k = 3
        f = |x| x + k
    println("{}", f(4))
"#,
        "closure",
    );
}

#[test]
fn rejects_spawn_borrow_of_parallel_local() {
    rejects(
        r#"
def size(x: &String) -> i64:
    return x.len()

def main():
    parallel:
        let s = String.from("hello")
        let task = spawn size(&s)
"#,
        "parallel",
    );
}

#[test]
fn loop_move_is_valid_if_reinitialized_before_the_next_read() {
    check_source(
        r#"
def consume(x: String):
    return

def main():
    let mut s = String.from("start")
    for i in 0..3:
        s = String.from("new")
        consume(s)
        continue
"#,
    )
    .unwrap();
}

#[test]
fn propagated_move_reaches_loop_exit_after_continue() {
    rejects(
        r#"
def consume(x: String):
    return

def main():
    let mut s = String.from("start")
    for i in 0..3:
        s = String.from("new")
        consume(s)
        continue
    consume(s)
"#,
        "moved",
    );
}

#[test]
fn drop_plan_tracks_match_and_arm_scopes() {
    use kryptc::drops::Cleanup;
    let module = check_source(include_str!("fixtures/ownership_cleanup.kr")).unwrap();
    let main = module.mono_fns.iter().find(|f| f.c_name == "main").unwrap();
    let exits = &main.info.drops.exits;
    assert_eq!(
        exits.values().filter(|c| **c == Cleanup::Scopes(3)).count(),
        2
    );
    assert!(exits.values().any(|c| *c == Cleanup::Function));
    assert!(main.info.drops.owned.len() >= 5);
}

#[test]
fn views_lock_their_owner_until_scope_exit() {
    for (binding, mutation) in [
        ("let view = xs.at(0)", "xs.push(3)"),
        ("let view = xs.as_slice()", "xs.push(3)"),
        ("let view = s.as_str()", "s.push_str(\"more\")"),
        ("let view = forward(&xs)", "xs.push(3)"),
    ] {
        let src=format!("def forward(x: &Vec[i64]) -> &Vec[i64]:\n    return x\n\ndef main():\n    let mut xs = [1,2]\n    let mut s = String.from(\"ok\")\n    {binding}\n    {mutation}\n");
        rejects(&src, "borrow");
    }
}

#[test]
fn move_facts_use_binding_identity_and_argument_order() {
    let prefix="def take(a: String, b: String):\n    return\n\ndef main():\n    let a = String.from(\"old\")\n";
    rejects(&format!("{prefix}    take(a, a)\n"), "moved");
    check_source(&format!("{prefix}    for i in 0..3:\n        let a = String.from(\"new\")\n        take(a, String.from(\"other\"))\n    println(\"{{}}\", a)\n")).unwrap();
}

#[test]
fn alias_of_shadowed_local_cannot_escape_as_parameter() {
    rejects("def bad(x: &i64) -> &i64:\n    let y = 3\n    let x = &y\n    let r = x\n    return r\n\ndef main():\n    return\n","local variable");
}

#[test]
fn conflicting_argument_loans_are_rejected() {
    let prefix = "def both(x: &mut i64, y: &i64):\n    return\n\ndef main():\n    let mut n = 7\n";
    rejects(&format!("{prefix}    both(&mut n, &n)\n"), "borrow");
    rejects("def take(x: &String, y: String):\n    return\n\ndef main():\n    let s = String.from(\"s\")\n    take(&s,s)\n","moved");
}

#[test]
fn scalar_result_does_not_carry_the_closure_environment() {
    check_source(
        r#"
def plus(n: i64) -> i64:
    let f: fn(i64) -> i64 = |x| x + n
    return f(2)

def main():
    return
"#,
    )
    .unwrap();
}

#[test]
fn spawned_generic_body_cannot_capture_its_own_parameter_from_the_caller() {
    let checked = check_source(
        r#"
def identity[T](value: T) -> T:
    return value

def main():
    let data = 8
    parallel:
        let task = spawn identity(data)
        let answer = task.join()
"#,
    )
    .unwrap();
    let captures = &checked.spawns[0].captures;
    assert_eq!(captures.len(), 1);
    assert_eq!(captures[0].name, "data");
}

#[test]
fn spawned_closure_and_borrowed_result_cannot_escape() {
    rejects(
        r#"
def main():
    let n = 2
    let f: fn(i64) -> i64 = |x| x + n
    parallel:
        let task = spawn f(4)
"#,
        "closure",
    );
    rejects(
        r#"
def main():
    let n = 2
    parallel:
        let task = spawn &n
"#,
        "borrowed references",
    );
}
