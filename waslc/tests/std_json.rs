//! The standard library (specification, chapter 17): `wasl:std/json` (§ 17.3), compiled
//! into the component that uses it, run by wasmtime.

use std::sync::OnceLock;

use wasmtime::component::{Component, Linker, Val};
use wasmtime::{Engine, Store};

use waslc::{Package, SourceMap};

const INTERFACE: &str = "test:json/t@0.1.0";

const PROGRAM: &str = r#"
use wasl:std/json;

world w {
  export t;
}

interface t {
  /// The text of `s` read then written, or the error of `parse`.
  func round(s: string) -> string {
    match (json::parse(s)) {
      case ok(v) {
        return json::stringify(v);
      }
      case err(message) {
        return "error: " + message;
      }
    }
  }

  func number(s: string) -> option<f64> {
    match (json::parse(s)) {
      case ok(v) {
        return json::as_number(v);
      }
      case err {
        return option.none;
      }
    }
  }

  func name_of(s: string) -> option<string> {
    match (json::parse(s)) {
      case ok(v) {
        return json::as_text(json::field(v, "name")?);
      }
      case err {
        return option.none;
      }
    }
  }

  func whole(s: string) -> option<u64> {
    match (json::parse(s)) {
      case ok(v) {
        return json::as_u64(v);
      }
      case err {
        return option.none;
      }
    }
  }

  func built(n: u64) -> string {
    return json::stringify(json::value::object([
      tuple("n", json::from_u64(n)),
      tuple("tags", json::value::array([json::value::text("a\tb"), json::value::boolean(true)])),
    ]));
  }
}
"#;

fn component() -> &'static (Engine, Component) {
    static CELL: OnceLock<(Engine, Component)> = OnceLock::new();
    CELL.get_or_init(|| {
        let mut sources = SourceMap::default();
        sources.add("src/t.wasl".into(), PROGRAM.to_string());
        let package = Package::new("test", "json", "0.1.0").unwrap();
        let bytes = waslc::analyze(&package, &sources, &Default::default())
            .and_then(|a| a.build("w").map_err(|e| vec![e]))
            .unwrap_or_else(|e| panic!("{}", e[0].display(&sources)));
        let engine = Engine::default();
        let component = Component::new(&engine, &bytes).unwrap();
        (engine, component)
    })
}

fn call(name: &str, args: &[Val]) -> Val {
    let (engine, component) = component();
    let mut store = Store::new(engine, ());
    let instance = Linker::new(engine)
        .instantiate(&mut store, component)
        .unwrap();
    let iface = instance
        .get_export_index(&mut store, None, INTERFACE)
        .unwrap();
    let index = instance
        .get_export_index(&mut store, Some(&iface), name)
        .unwrap();
    let func = instance.get_func(&mut store, index).unwrap();
    let mut results = [Val::Bool(false)];
    func.call(&mut store, args, &mut results)
        .unwrap_or_else(|e| panic!("{name}{args:?}: {e:?}"));
    results[0].clone()
}

fn round(text: &str) -> String {
    match call("round", &[Val::String(text.into())]) {
        Val::String(s) => s,
        v => panic!("{v:?}"),
    }
}

#[test]
fn parse_and_stringify() {
    assert_eq!(
        round(r#" {"a": 1, "b": [true, false, null], "c": {}} "#),
        r#"{"a":1,"b":[true,false,null],"c":{}}"#
    );
    assert_eq!(round(r#"{"a": 1, "a": 2}"#), r#"{"a":1,"a":2}"#);
    assert_eq!(
        round(r#""x\"y\\z\/\n\t\u00e9\ud83d\ude00""#),
        r#""x\"y\\z/\n\té😀""#
    );
    assert_eq!(round(r#""\u0001""#), r#""\u0001""#);
    assert_eq!(round("[]"), "[]");
}

#[test]
fn numbers() {
    assert_eq!(
        round("[0, -0, 1.5, -0.25, 3e2, 1E+2, 1e-7, 0.1, 0.3, 2.675, 3.14159, 0.000123, 1e-5]"),
        "[0,0,1.5,-0.25,300,100,1e-7,0.1,0.3,2.675,3.14159,0.000123,0.00001]"
    );
    assert_eq!(
        round("[9007199254740992, 123456789012345678, 2.5e21, 1e23, 1e400]"),
        "[9007199254740992,1.2345678901234568e17,2.5e21,1e23,null]"
    );
    assert_eq!(
        call("number", &[Val::String("0.1".into())]),
        Val::Option(Some(Box::new(Val::Float64(0.1))))
    );
    assert_eq!(
        call("number", &[Val::String("-12.5e-1".into())]),
        Val::Option(Some(Box::new(Val::Float64(-1.25))))
    );
    assert_eq!(
        call("whole", &[Val::String("42".into())]),
        Val::Option(Some(Box::new(Val::U64(42))))
    );
    assert_eq!(
        call("whole", &[Val::String("4.5".into())]),
        Val::Option(None)
    );
    assert_eq!(
        call("whole", &[Val::String("-1".into())]),
        Val::Option(None)
    );
}

#[test]
fn errors() {
    assert_eq!(round(r#"{"a" 1}"#), "error: expected `:` at 5");
    assert_eq!(round("[1,]"), "error: expected a value at 3");
    assert_eq!(round("[1 2]"), "error: expected `,` or `]` at 3");
    assert_eq!(round("tru"), "error: expected a value at 0");
    assert_eq!(round("12 13"), "error: expected the end of the text at 3");
    assert_eq!(
        round(r#""\u12""#),
        "error: expected a hexadecimal digit at 5"
    );
    assert_eq!(round("\"a"), "error: expected `\"` at 2");
    assert_eq!(round("01"), "error: expected the end of the text at 1");
    assert_eq!(round("-"), "error: expected a digit at 1");
    assert_eq!(round(&"[".repeat(600)), "error: too deep at 513");
}

#[test]
fn values() {
    assert_eq!(
        call(
            "name-of",
            &[Val::String(r#"{"id": 1, "name": "pen"}"#.into())]
        ),
        Val::Option(Some(Box::new(Val::String("pen".into()))))
    );
    assert_eq!(
        call("name-of", &[Val::String(r#"{"id": 1}"#.into())]),
        Val::Option(None)
    );
    assert_eq!(
        call("built", &[Val::U64(7)]),
        Val::String(r#"{"n":7,"tags":["a\tb",true]}"#.into())
    );
}
