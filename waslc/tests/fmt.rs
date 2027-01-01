//! `weasel fmt` (specification, § 14.2): the layout of WaSL, on the examples and on the
//! standard library, which are written in it.

use waslc::fmt::format;
use waslc::source::FileId;

fn fmt(text: &str) -> String {
    format(FileId(0), text).unwrap_or_else(|e| panic!("{}", e.message))
}

/// The files that are written in the layout of WaSL.
fn files() -> Vec<(String, String)> {
    let mut files = Vec::new();
    for dir in ["../examples", "std"] {
        let mut stack = vec![std::path::PathBuf::from(dir)];
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(&d).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "wasl") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    files.push((path.display().to_string(), text));
                }
            }
        }
    }
    files.sort();
    files
}

#[test]
fn examples_and_library_are_formatted() {
    let mut changed = Vec::new();
    for (path, text) in files() {
        let once = fmt(&text);
        assert_eq!(fmt(&once), once, "not idempotent: {path}");
        if once != text {
            if std::env::var("WASL_FMT_WRITE").is_ok() {
                std::fs::write(&path, &once).unwrap();
            }
            changed.push(path);
        }
    }
    assert!(changed.is_empty(), "not formatted: {changed:?}");
}

#[test]
fn layout_of_a_messy_file() {
    let messy = "use wasl:std/text;\nuse wasl:std/json as j;\ninterface a{\n\n\n  func f(x:u32)->u32{ // trailing\n if(x==0)return 1;else return x*2;\n    local xs=[1,2,\n3];\n// alone\nreturn -x+f(x-1);}\n  record r{a:u32,b:list<option<u8>>}\n}\n";
    let expected = "use wasl:std/json as j;\nuse wasl:std/text;\n\ninterface a {\n\n  func f(x: u32) -> u32 { // trailing\n    if (x == 0)\n      return 1;\n    else\n      return x * 2;\n    local xs = [1, 2,\n      3];\n    // alone\n    return -x + f(x - 1);\n  }\n  record r {\n    a: u32,\n    b: list<option<u8>>\n  }\n}\n";
    assert_eq!(fmt(messy), expected);
    assert_eq!(fmt(expected), expected);
}

#[test]
fn a_syntax_error_is_not_formatted() {
    assert!(format(FileId(0), "interface a { func f( }").is_err());
}
