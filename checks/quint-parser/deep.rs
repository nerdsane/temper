//! The inputs that nest as deep as a form can, shared by `compare.rs` and `deep_stack.rs`.

/// Nesting far past the limit, in each form that can nest, and long chains of each that can repeat.
pub fn deep_inputs() -> Vec<String> {
    let in_expr = |body: String| format!("module m {{ val x = {body} }}");
    let in_type = |body: String| format!("module m {{ val x: {body} = 1 }}");
    let expression_forms: &[(&str, &str)] = &[
        ("(", ")"),
        ("[", "]"),
        ("{ ", " }"),
        ("{ a: ", " }"),
        ("{ ...", " }"),
        ("f(", ")"),
        ("a.f(", ")"),
        ("a[", "]"),
        ("-", ""),
        ("x => ", ""),
        ("(x, y) => ", ""),
        ("((x, y)) => ", ""),
        ("_ => ", ""),
        ("if (", ") 1 else 2"),
        ("if (a) ", " else 2"),
        ("if (a) 1 else ", ""),
        ("val a = 1 ", ""),
        ("val a = ", " 1"),
        ("def f(p: int): int = ", " 1"),
        ("and { ", " }"),
        ("or { ", " }"),
        ("all { ", " }"),
        ("any { ", " }"),
        ("and(", ")"),
        ("match ", " { | _ => 1 }"),
        ("match a { | _ => ", " }"),
        ("x' = ", ""),
        ("a + ", ""),
        ("a ^ ", ""),
        ("a -> ", ""),
        ("a and ", ""),
        ("a implies ", ""),
    ];
    let type_forms: &[(&str, &str)] = &[
        ("(", ")"),
        ("Set[", "]"),
        ("List[", "]"),
        ("T[", "]"),
        ("(int, ", ")"),
        ("{ a: ", " }"),
        ("int -> ", ""),
        ("int => ", ""),
        ("(int) => ", ""),
    ];
    let chains: &[&str] = &[".a", "._1", ".f()", "[0]", " + a", " and a", " -> a", " ^ a", " or a"];
    let mut inputs = Vec::new();
    for size in [64, 65, 127, 128, 129, 1000, 100_000] {
        for (open, close) in expression_forms {
            inputs.push(in_expr(format!("{}1{}", open.repeat(size), close.repeat(size))));
            inputs.push(in_expr(open.repeat(size)));
        }
        for (open, close) in type_forms {
            inputs.push(in_type(format!("{}int{}", open.repeat(size), close.repeat(size))));
            inputs.push(in_type(open.repeat(size)));
        }
        for chain in chains {
            inputs.push(in_expr(format!("a{}", chain.repeat(size))));
        }
        // Every way a definition can owe a body, over and over: this is where the parser reads again.
        inputs.push(format!("module m {{ val x = {} 1 }}", "val y = a [0] ".repeat(size)));
        inputs.push(format!("module m {{ val x = {} }}", "val y = a (b) ".repeat(size)));
        inputs.push(format!("module m {{ val x = {} }}", "val y = a - b ".repeat(size)));
        inputs.push(format!("module m {{ {} }}", "type T = int ".repeat(size)));
        inputs.push("module m { val x = 1 } ".repeat(size));
    }
    inputs
}
