//! The target program of 0.5, `examples/shop` (specification, § 15.10), and the standard
//! library it uses: `wasl:std/http` (§ 17.4) and `wasl:std/cli` (§ 17.5), built against the
//! WIT of WASI 0.3. The services and the command run with `weasel` in CI.

use waslc::{Dependencies, Package, SourceMap, diag::Code};

const WASI_CLOCKS: &str = r#"
package wasi:clocks@0.3.0;

interface types {
  type duration = u64;
}
"#;

const WASI_HTTP: &str = include_str!("fixtures/wasi_http_0_3_0.wit");
const WASI_CLI: &str = include_str!("fixtures/wasi_cli_0_3_0.wit");

const SHOP: &[(&str, &str)] = &[
    (
        "src/catalog.wasl",
        include_str!("../../examples/shop/src/catalog.wasl"),
    ),
    (
        "src/orders.wasl",
        include_str!("../../examples/shop/src/orders.wasl"),
    ),
    (
        "src/shop.wasl",
        include_str!("../../examples/shop/src/shop.wasl"),
    ),
    (
        "src/shopctl.wasl",
        include_str!("../../examples/shop/src/shopctl.wasl"),
    ),
];

const SHOP_TEST: &str = include_str!("../../examples/shop/tests/shop_test.wasl");

fn deps(http: bool, cli: bool) -> Dependencies {
    let mut deps = Dependencies::default();
    deps.add_wit("wasi:clocks", "clocks.wit", WASI_CLOCKS)
        .unwrap();
    if http {
        deps.add_wit("wasi:http", "http.wit", WASI_HTTP).unwrap();
    }
    if cli {
        deps.add_wit("wasi:cli", "cli.wit", WASI_CLI).unwrap();
    }
    deps
}

fn sources(files: &[(&str, &str)]) -> SourceMap {
    let mut sources = SourceMap::default();
    for (path, text) in files {
        sources.add((*path).into(), text.to_string());
    }
    sources
}

fn analyze(files: &[(&str, &str)], deps: &Dependencies) -> Result<waslc::Analysis, String> {
    let package = Package::new("example", "shop", "0.1.0").unwrap();
    let sources = sources(files);
    waslc::analyze(&package, &sources, deps).map_err(|e| {
        e.iter()
            .map(|d| format!("{:?}: {}", d.code, d.display(&sources)))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn validate(bytes: &[u8]) {
    let mut features = wasmparser::WasmFeatures::default();
    features.insert(wasmparser::WasmFeatures::GC);
    features.insert(wasmparser::WasmFeatures::CM_ASYNC);
    wasmparser::Validator::new_with_features(features)
        .validate_all(bytes)
        .unwrap();
}

#[test]
fn shop_builds() {
    let analysis = analyze(SHOP, &deps(true, true)).unwrap_or_else(|e| panic!("{e}"));
    for world in ["catalog", "orders", "shopctl"] {
        let bytes = analysis
            .build(world)
            .unwrap_or_else(|e| panic!("{world}: {e:?}"));
        validate(&bytes);
    }
    assert_eq!(
        analysis.world("catalog").unwrap().implements,
        ["wasi:http/handler@0.3.0"]
    );
    assert_eq!(
        analysis.world("shopctl").unwrap().implements,
        ["wasi:cli/run@0.3.0"]
    );
    // The WIT shows what each component imports, the standard library included (§ 3.5).
    let wit = analysis.wit().unwrap();
    assert!(wit.contains("world shopctl {"), "{wit}");
    assert!(wit.contains("import wasi:cli/stdin@0.3.0;"), "{wit}");
    assert!(!wit.contains("wasl:std"), "{wit}");
}

#[test]
fn shop_tests_build() {
    let package = Package::new("example", "shop", "0.1.0").unwrap();
    let mut sources = sources(SHOP);
    sources.add_test("tests/shop_test.wasl".into(), SHOP_TEST.to_string());
    let analysis = waslc::analyze(&package, &sources, &deps(true, true))
        .unwrap_or_else(|e| panic!("{}", e[0].display(&sources)));
    assert_eq!(analysis.tests().count(), 8);
    validate(&analysis.build_tests().unwrap().0);
}

#[test]
fn library_needs_its_packages() {
    // `wasl:std/http` is analyzed only when a file uses it, and needs `wasi:http` then.
    let uses_json = [(
        "src/a.wasl",
        "use wasl:std/json;\ninterface a { func f() -> string { return json::stringify(json::value::null); } }",
    )];
    analyze(&uses_json, &deps(false, false)).unwrap();
    let uses_http = [(
        "src/a.wasl",
        "use wasl:std/http;\ninterface a { func f() -> u16 { return http::not_found().status; } }",
    )];
    let e = analyze(&uses_http, &deps(false, false))
        .err()
        .expect("an error");
    assert!(
        e.contains("ForeignInterface") && e.contains("`wasi:http` is not a dependency"),
        "{e}"
    );
    analyze(&uses_http, &deps(true, false)).unwrap();
}

#[test]
fn library_imports_are_written() {
    // The world reaches `cli::print`, which calls `wasi:cli/stdout` (E0221).
    let program = [(
        "src/a.wasl",
        r#"
use wasl:std/cli;

world hello {
  import wasi:cli/types;

  export wasi:cli/run {
    async func run() -> result {
      cli::print("hi\n");
      return result.ok;
    }
  }
}
"#,
    )];
    let e = analyze(&program, &deps(false, true))
        .err()
        .expect("an error");
    assert!(
        e.starts_with("UnimportedCall")
            && e.contains("add `import wasi:cli/stdout;` to world `hello`"),
        "{e}"
    );
}

#[test]
fn library_interfaces_are_not_exported() {
    let program = [(
        "src/a.wasl",
        "use wasl:std/json;\nworld w { export wasl:std/json { } }",
    )];
    let e = analyze(&program, &deps(false, false))
        .err()
        .expect("an error");
    assert!(e.starts_with(&format!("{:?}", Code::ForeignExport)), "{e}");
}
