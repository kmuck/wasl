# Changelog

All notable changes to WaSL are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## Versioning

- The **language** is versioned by its specification: `docs/spec_v0.1`, `docs/spec_v0.2`…
- The two crates, [`waslc`](waslc) and [`weasel`](weasel), follow [Semantic Versioning](https://semver.org/) and are always released together with the **same version number**.
- While WaSL is in `0.x`, the minor version of the crates is the version of the specification they implement: `0.2.x` implements the v0.2 specification. Patch releases (`0.2.1`, `0.2.2`…) only fix bugs and never change the language.
- Each release is a git tag `vX.Y.Z` on `main`, with a matching GitHub Release.

## [Unreleased]

### Added

- **`wasi:sql` and `wasi:keyvalue`, experimental** (§ 14.2): `weasel` implements these two WASI proposals itself, from frozen copies of their WIT in [`weasel/wit`](weasel/wit/README.md) that a project adds as path dependencies. `weasel serve --sql <name>=<url>` gives a component the Postgres database that it opens by name, through one pool of connections that every instance shares; the component never sees the URL. `weasel serve --kv redis://…` keeps the buckets of `wasi:keyvalue/store` on Redis; they are in memory otherwise, also for `call`, `run` and `test`. `atomics` and `batch` of `wasi:keyvalue` are not provided yet.
- [`examples/auth`](examples/auth): an authentication service, `POST /login` against Postgres, then `GET /me` and `POST /logout` against Redis alone, run in the continuous integration with a real Postgres and Redis.

### Fixed

- The message of E0206 for a type and a function of the same name said `self.types` instead of `types`.

## [0.5.0] - 2027-01-01

Readability, the standard library and the tooling, implementing the [v0.5 specification](docs/spec_v0.5/README.md) (provisional until v0.6). The target program, [`examples/shop`](examples/shop), two HTTP services and a command that share one logic and the standard library, is formatted, built, tested, served and run in the continuous integration, with `weasel` alone. `wasl:std/fs` and `weasel run --dir`, specified in v0.5, are moved to 0.6: `wasi:filesystem` gives the directories of a program as a list of handles, which WaSL cannot hold yet.

### Changed

- **Entry points are written directly** (§ 2.9, § 17.1): the v0.5 specification no longer has functions without body, `include` or the library worlds `wasl:std/service` and `wasl:std/command`, none of which was implemented. A service exports `wasi:http/handler` and a command `wasi:cli/run` with the signatures of WASI, and `wasl:std/http` and `wasl:std/cli` are helpers over the types of WASI: `http::on`, `http::segment`, `http::text`, `http::reply`, `http::response`, `http::write`, `cli::args`, `cli::print`, `cli::fail`. The code of the standard library imports WASI like the code of the program (E0221). E0224 is retired before its release; `include` stays reserved. [`examples/shop`](examples/shop) is rewritten this way.
- **A file names the interfaces of other packages it uses** (§ 6.6): `use wasi:cli/stdout;` at the top of a file makes `stdout::…` nameable in that file, and `use wasi:http/types as http_types;` renames it, so `wasi:cli/types` and `wasi:http/types` can be used together. An interface that a world imports or exports is no longer named in every file: a file that names it without `use` gets E0300 or E0305, with the `use` to add. Two names of one file that clash, or one interface used twice, are E0217. `use` and `as` are keywords. The examples and the templates of `weasel init` are converted.
- **Built-in functions and constructors are written with a `.`** (§ 5.3, § 8.17): `list.len(xs)`, `string.bytes(s)`, `u32.wrapping_add(a, b)`, `option.none`, `result.ok(x)`, `stream.new()`, `task.return(v)`. `::` is only for names declared in code, `status::paid`, `math::fib(n)`. The writing of 0.4, `list::len(xs)`, is E0100, with a message that gives the new one; `xs.len()` is E0100 too, since a built-in function is not a method.
- **A call statement discards its value** (§ 9.6): `f();` is enough for a function that returns a value. `_ = f();` is E0100 and the error E0413 is retired.

### Added

- `weasel fmt` rewrites the source and test files in the one layout of WaSL, and `weasel fmt --check` lists the files it would change and fails if there is one (§ 14.2): two spaces per level, one statement per line, a body without braces on the next line, sorted `use` items; the other line breaks and the comments are kept. The examples and the standard library are written in this layout, which a test of `waslc` checks. `waslc::fmt::format` is the formatter.
- `weasel serve` serves a request with an instance whose request has ended instead of a new one, one request at a time per instance; its globals keep their values from one request to the next, and an instance that trapped is dropped. `weasel serve --fresh` gives each request a new instance, as in 0.4 (§ 14.2). `weasel serve` uses the pooling allocator of wasmtime (§ 14.6). On the `catalog` service of `examples/shop`, this gives about 5 times the requests per second of 0.4, and 1.7 times with `--fresh`.
- `weasel build --all` builds every world of the package, in declaration order, after one analysis (§ 14.2).
- Resources that hold handles (§ 7.12, § 9.9, § 12.10): a field of a resource of the package can be a handle type, such as `stream_writer<u8>` or the resource of another component. The resource is then owned like a handle: it is moved when it is passed, returned or assigned, and released at the end of its local, which releases the handles of its fields. A handle field is borrowed or moved like a local, and a move leaves it empty. Such a resource never reaches the WIT (new error E0227), and cannot be held by a record, a list or a global (E0220). A resource with a handle field in an exported interface, E0220 until now, is E0227.
- `weasel test [<filter>]` (§ 3.6, § 14.2) runs the tests of the test files, the `.wasl` files of `tests/`: every function of a test interface with no parameter that returns `result<_, string>`, each in a new instance, in the order of the files and of the functions. It prints `ok` or `FAIL` with the message or the trap, then a summary, and exits with `1` when a test fails. Test interfaces call every interface of the package, which cannot call them; a world or a global in a test file is the new error E0226. `build` and `check` ignore the test files.
- `wasl:std/http` (§ 17.4): `http::on(request, http::method::get, "/products/*")`, `http::segment`, `http::path`, `http::header`, `http::query_param` and `http::text`, which reads the body up to 10 MiB, over the `types::request` of `wasi:http`; the record `http::answer`, built by `http::reply` and `http::not_found`; `http::response(answer)`, which returns the response of `wasi:http` and the `http::body` that `http::write` fills after `task.return`. A service is a four-line `handle` around a `route` function (§ 17.1).
- `wasl:std/cli` (§ 17.5): `cli::args`, `cli::env`, `cli::print`, `cli::eprint`, `cli::read_all` and `cli::fail`, over `wasi:cli` 0.3.
- `wasl:std/json` (§ 17.3): the variant `json::value`, `json::parse`, which gives the position of an error, `json::stringify`, which writes the fewest digits that read back, `json::field` and the `json::as_…` functions.
- A file of the standard library is analyzed only when the package uses one of its interfaces, with the WASI packages it needs: `wasl:std/http` needs `"wasi:http"` in `[dependencies]`, `wasl:std/cli` needs `"wasi:cli"` (§ 3.5). A world imports the WASI interfaces that the code of the library calls (E0221). A world that imports or exports an interface of the library is E0218.
- `weasel init --template cli|http` writes the programs of § 17.1, with the standard library.
- The standard library `wasl:std` (§ 3.5, chapter 17), written in WaSL and shipped inside the compiler, starts with `text` (§ 17.2): `split`, `join`, `lines`, `trim`, `starts_with`, `ends_with`, `contains`, `find`, `replace`, `slice`, `lower`, `upper`. A file names it with `use wasl:std/text;`; the functions a world reaches are compiled into its component. Its interfaces are never imported or exported by a world (E0218), and `wasl:std` in `[dependencies]` is an error (E0200).
- Structural equality (§ 8.3): `==` and `!=` compare records, tuples, lists, variants, options and results by their contents, `point { x: 1, y: 2 } == p`. The compiler generates one comparison function per compared type, which stops at the first difference; floats inside compare like floats, so a NaN is never equal. A type that contains a `mut` field, a `list<mut T>`, a resource, a handle or a writable end has no `==` (E0403).
- Doc comments (§ 4.2): `///` before a world, an interface, a function, a type, an alias, a field, a case, a flag or an item of a resource is copied into the generated WIT, line for line (§ 13.1), so that editors and bindings generators show it. A `///` followed by another comment, inside a body, or written `////` is an ordinary comment.
- Type aliases (§ 7.14): `type price = u64;` in an interface names a type without making a new one, so a `price` is a `u64` without conversion. The WIT declares the alias and keeps its name in signatures and fields, `total: func(lines: lines) -> price;`. An alias that names itself, `type a = list<a>;`, is the new error E0225. `type`, reserved until now, is a keyword.
- Bodies without braces (§ 5.3): after `if`, `else`, `while` and `for`, a single simple statement can replace the block, an assignment, `break`, `continue`, `return` or a call: `if (n == 0) return 1;`. A `local`, an `if`, a loop, a `match` or `task.return` still needs braces (E0100), so an `else` always belongs to the nearest `if`.
- `T.to_string(n)` and `T.parse(s)` on the integer types (§ 8.17): the decimal form of an integer, and the integer that it writes, or `option.none`.
- Locals without type (§ 8.2, § 9.4): `local x = e;` takes the type of `e`, and a literal alone is an `s32` or an `f64`; a destructuring names its positions with or without a type, `local (count, total) = stats(lines);`. A value that cannot give its type, such as `option::none` or `[]`, is E0408, and `local x;` is E0100.
- `for (x in xs) { … }` (§ 9.10) runs its body for each element of a list, evaluated once; `break` and `continue` act on it. A value that is not a list is the new error E0420. `for` and `in` are now keywords: an identifier named `in` is E0005.
- The [v0.5 specification](docs/spec_v0.5/README.md) describes the features of 0.5 (§ 1.10): locals without type, `for (x in xs)`, bodies without braces, built-in functions written `list.len(xs)`, call statements that discard their value (E0413 retired), structural `==`, type aliases, `///` doc comments, `use`, resources that hold handles, the standard library `wasl:std` with `text`, `json`, `http` and `cli` (chapter 17), and `weasel test`, `weasel fmt`, `weasel build --all`. New error codes E0225 to E0227 and E0420; E0224 was retired before its release.
- [`examples/shop`](examples/shop), the target program of 0.5: two HTTP services and a command sharing their logic, written for the v0.5 specification and not compiled yet (§ 15.10).

### Changed

- The v0.4 specification is frozen. The [v0.5 specification](docs/spec_v0.5/README.md) continues it with the same section numbers and becomes the reference; it will receive the features of 0.5.

## [0.4.0] - 2026-11-08

Async and WASI 0.3, implementing the [v0.4 specification](docs/spec_v0.4/README.md) (provisional until v0.5): async functions, streams and futures, `task::return`, tuple destructuring, and the commands `weasel run` and `weasel serve`. The target programs, [`examples/hello`](examples/hello), a WASI 0.3 command run with `weasel run`, and [`examples/hello-http`](examples/hello-http), an HTTP service served with `weasel serve` and called with `curl`, build and run in the continuous integration, with `weasel` alone.

### Added

- The [v0.4 specification](docs/spec_v0.4/README.md) describes async and WASI 0.3: `async func` with calls that wait without `await` (§ 2.8), `stream<T>`, `future<T>` and their writable ends with their built-in functions (§ 7.13, § 8.21), `task::return` (§ 8.21), tuple destructuring `local (a: A, b: B) = e;` (§ 9.4), WIT names with uppercase letters written in lowercase (§ 13.2), the async boundary of a component (§ 13.13), `weasel run`, `weasel serve` and `weasel init --template` (§ 14.2), and the error codes E0101, E0222, E0223 and E0416 to E0419 (§ 11.3).
- The target program [`examples/hello-http`](examples/hello-http), an HTTP service for WASI 0.3 (§ 15.8). CI builds it with the WIT of `wasi:http@0.3.0`, serves it with `weasel serve`, and checks its answer with `curl`.
- Tuple destructuring, `local (a: A, b: B) = e;`, with `_` for an element that is not kept (§ 9.4). A tuple can hold handles as a temporary, which a destructuring takes apart (§ 7.12): a function can return `tuple<carts::cart, u32>`, and the handles of an element written `_` are released at once (§ 9.9). Reading one element of such a tuple, `t.0`, is E0220.
- Async functions (§ 2.8, § 8.21, § 13.13): `async func` in an interface, in a resource (`async func m()`, `static async func s()`) and in a foreign export block, written `async func` in the WIT. A call to an async function waits for its result, with no `await` (new error E0101), and only an async function can call one (new error E0416). The `async func`s of imported interfaces can be called, and a world can implement an async foreign interface such as `wasi:cli/run` of WASI 0.3; E0218 checks the color of each function. Exported async functions are lifted with a callback that is never called: the body runs to its end, blocking where it waits, and gives its result to `task.return`. The sync calls that run while an async task waits keep its data in linear memory. `async` is now a keyword; `task`, `stream_writer`, `future_writer` and `subtask` are reserved.
- Streams and futures (§ 7.13, § 8.21, § 12.12): the handle types `stream<T>`, `stream_writer<T>`, `future<T>` and `future_writer<T>`, and the built-in functions `stream::new`, `stream::write`, `stream::read`, `stream::close`, `future::new`, `future::write` and `future::read`. The ends are moved, borrowed and released like the other handles (§ 9.9); `stream::write`, `stream::read`, `future::write` and `future::read` are async and wait in the waitable set of the task. The items of foreign interfaces that use `stream<T>` and `future<T>` can be used. `stream`, `future`, `stream_writer` and `future_writer` are now keywords. New errors E0222 (a writable end in the WIT) and E0223 (a stream or future type that no function of the world carries).
- `task::return(e);` (§ 8.21, § 13.13), the `task.return` of the Component Model: an exported async function delivers its result, then goes on running, for instance to write the body of an HTTP response after returning the response. It is a statement of the top level of the body, once, in an async function with a return type (new error E0417). After it, only `return;` ends the function, and the `borrow` parameters, whose handles it gives back, cannot be used (new error E0418). A function that contains it is an entry point, which no function of its component calls (new error E0419). `task` is now a keyword.
- WIT names with uppercase letters, such as `DNS-timeout` in `wasi:http`, are written in lowercase in WaSL, `error_code::dns_timeout`, and keep the spelling of their dependency in the WIT and the core module (§ 13.2). They were E0215.
- `weasel run <world> [<arguments>…]` (§ 14.2) runs a world as a command, through its export of `wasi:cli/run` of WASI 0.2 or 0.3: the program gets the name of the world and the arguments, unchanged, and the standard streams of `weasel`, whose exit code is that of the program; a trap is `` error: `run` trapped: … ``.
- `weasel serve <world> [--addr <host>:<port>]` (§ 14.2) serves a world over HTTP, through its export of `wasi:http/handler` of WASI 0.3, on `127.0.0.1:8080` by default. Each request gets a new instance, which lives until the task of `handle` has ended; a trap or an error of `handle` before the response gives the status 500 and is printed on standard error. `SIGINT` and `SIGTERM` stop the service with the code 0.
- `weasel call` calls async functions: it prints the result once the task has ended (§ 14.2).
- The host of `weasel` provides WASI 0.3 and `wasi:http` 0.3 next to WASI 0.2, without network: sockets are refused and outgoing HTTP requests are denied (§ 14.2).
- `weasel init --template cli|http` (§ 14.2) starts a project from the command of § 15.7 or the HTTP service of § 15.8, with its dependency on `wasi:cli` or `wasi:http` 0.3.0; `lib`, the default, is the project of before.
- `waslc::World::implements` lists the interfaces of other packages that a world implements, with their WIT names (§ 14.3).

### Changed

- [`examples/hello`](examples/hello) is the target program of 0.4 for WASI 0.3 (§ 15.7): `run` is async and writes on the standard output through a stream. CI builds it with the WIT of `wasi:cli@0.3.0` and runs it with `weasel run`.
- `waslc` creates a linear memory for a world whose code uses streams or futures, whose elements are copied through it (§ 13.6).
- `weasel call` takes the world to run, as `build` does: `weasel call <world> <interface>::<function> [<arguments>…]` (§ 14.2). The function is always written with its interface; a function that the world does not export is an error that lists the functions of the world. `call` no longer looks for the function in every world.
- `weasel init` takes the package as in WIT, `weasel init <namespace>:<name>[@<version>]` (§ 14.2), instead of a name and a `--namespace` option; the version defaults to `0.1.0`.
- Each option of `weasel` has a single spelling, its long name (§ 14.1): `--help` and `--version`. The one-letter options `-h` and `-V` and the `help` command are removed.
- `waslc::Analysis::world` returns a world of the package, or E9001 when the package does not define it.
- A compilation reports several errors (§ 11.2): the first syntax error of each file, then, when there is none, the first error of the declarations, or the first error of each function body and every call to an interface that the world does not import. `weasel` shows the first ten, one per line, and counts the others (§ 14.1). `waslc::analyze` returns its errors as a `Vec<Diagnostic>`.
- The v0.3 specification is frozen. The [v0.4 specification](docs/spec_v0.4/README.md) continues it with the same section numbers and becomes the reference; it will receive the features of 0.4.

### Fixed

- An integer literal where a type other than an integer is expected, as in `local s: string = 1;` or `local c: char = 65;`, is E0400 (§ 8.2). It made the compiler crash.

## [0.3.0] - 2026-11-04

Composing with other components, implementing the [v0.3 specification](docs/spec_v0.3/README.md) (provisional until v0.4): dependencies, imports, resources and their handles, `?`, and implementations of the interfaces of WASI. The target programs, [`examples/catalog`](examples/catalog) with [`examples/checkout`](examples/checkout), and [`examples/hello`](examples/hello), build and run in the continuous integration.

### Added

- Imports (§ 2.5, § 13.10): a world imports an interface of a dependency, `import wasi:cli/stdout;`, or of the package, `import accounts;`. Code calls its functions and uses its types with the last part of its name as path (`log::write(log::entry { … })`), and the generated WIT writes `import …@version;` and `use …@version.{…}`. Calls go through reverse adapters that lower the arguments and lift the result through the Canonical ABI. An interface of the package imported by a world is not compiled into its component. `async` functions of other packages are not available yet. New errors E0215 (unknown package or interface, or an item WaSL cannot use), E0216 (interface imported twice, or imported and exported), E0217 (two interfaces with the same name in code) and E0221 (call to an interface of another package that the world does not import). `import` is now a keyword.
- Resources of the package (§ 7.12, § 8.20, § 12.10, § 13.11): `resource cart { … }` in an interface, with private fields (`mut` allowed), a `constructor`, methods that name their object `self`, and `static func`s. Code calls them `carts::cart(…)`, `c.add(x)` and `carts::cart::of(…)`, and a parameter can borrow a resource, `borrow<cart>`. Inside the component a cart is a WasmGC struct; other components get a handle to it, through a table of the objects that have handles, emptied by the destructor that the component exports. The WIT of the interface has the resource with its constructor, methods and static functions. New errors E0219 (misused `borrow`), E0308 (unknown method or static function, or no constructor) and E0309 (field of a resource outside its interface). `resource`, `constructor`, `static`, `borrow` and `self` are now keywords. [`examples/catalog`](examples/catalog) builds, and its cart is tested from wasmtime.
- Imported resources and handles (§ 7.12, § 9.9, § 12.10): the resources of the interfaces of other packages, and of the interfaces of the package that a world imports, are handles in the component. Code calls their constructors, methods and static functions like those of the package; a handle is moved by `return`, assignments, cases and parameters that are not `borrow`, lent by method calls and `borrow` parameters, and given back to its owner automatically at the end of its block, on `break`, `continue`, `return` and `?`, when its local is assigned, and when `_ =` or a `match` case without a name drops it. New error E0220: a handle in a record, tuple, list, field or global, or a local, parameter or binding whose type holds a handle without being one. [`examples/checkout`](examples/checkout) builds.
- Foreign exports (§ 2.4.2, § 13.12): a world implements an interface of another package in a block, `export wasi:cli/run { func run() -> result { … } }`. The block has exactly the functions of the interface, with the signatures of its WIT, or it is E0218 (new error); each world has its own implementation. The WIT of the world exports the foreign interface, `export wasi:cli/run@0.2.6;`. [`examples/hello`](examples/hello), a WASI 0.2 command, builds and runs with `wasmtime run`.
- `weasel call` runs the functions of worlds with imports (§ 14.2): it composes the component with `wac-graph`, plugging in the first world of the package, or of a path dependency that is a WaSL project, that exports each imported interface, composed in turn; the interfaces of WASI 0.2 come from wasmtime, with the standard output of the component on the standard error of `weasel`. Any other import is an error that names it. `weasel call orders::checkout …` in `examples/checkout` runs `checkout` and `catalog` together.
- Dependencies (§ 3.5): `wasl.toml` accepts a `[dependencies]` table. A dependency is an exact version fetched from a registry with the crates of `wkg` and pinned in `wkg.lock`, or a `path` to a WaSL project or a directory of WIT files. Every `weasel` command resolves them first; invalid entries, mismatched package names, conflicting versions and cycles are E0200. `waslc::analyze` takes the WIT of the dependencies as a new argument, `waslc::Dependencies`.
- The `?` operator on `result` and `option` (§ 8.19): `local p: u64 = prices::of(sku)?;` returns the `err` or the `none` from the function. `f(…)?;` is a statement when the `ok` has no payload. New errors E0414 (operand that is not a `result` or an `option`) and E0415 (return type that cannot receive the error). `?` is now a token, so a misplaced `?` is a syntax error (E0100) instead of E0001.
- The v0.3 specification describes the features of 0.3: dependencies in `wasl.toml` and `wkg.lock` (§ 3.5), imports of interfaces of other packages and of the same package (§ 2.5), implementations of foreign interfaces such as `wasi:cli/run` (§ 2.4.2, § 13.12), resources with constructors, methods and static functions (§ 7.12, § 8.20), automatic release of handles (§ 9.9), the `?` operator (§ 8.19), and the errors E0215 to E0221, E0308, E0309, E0414 and E0415 (§ 11.3).
- The target programs of 0.3, which build and run in the continuous integration: [`examples/catalog`](examples/catalog) and [`examples/checkout`](examples/checkout), two components linked by a resource, and [`examples/hello`](examples/hello), a WASI 0.2 command.

### Changed

- The v0.2 specification is frozen. The [v0.3 specification](docs/spec_v0.3/README.md) merges v0.1 and v0.2 into one complete document, without changing any rule; it will receive the features of 0.3. Its README maps the old `§ v2.x.y` numbers to the new ones, and the comments of the compiler cite the new numbers.
- `ROADMAP.md`: the scope of 0.3, with its two target programs (`catalog` and `checkout` composed, and a WASI 0.2 `hello`).

## [0.2.0] - 2026-11-04

Data on the WasmGC heap, implementing the [v0.2 specification](docs/spec_v0.2/README.md) (provisional until v0.3). The target program, [`examples/invoice`](examples/invoice), builds and runs in the continuous integration.

### Added

- `ROADMAP.md`: the direction of WaSL from 0.2 to 1.0, with the target program of each version.
- `waslc` parses the whole v0.2 syntax: string and char literals, type declarations in interfaces, composite types, `match`, field accesses, indexes, record, flags, list and tuple literals.
- `record`, `enum`, `variant` and `flags` declarations in interfaces, and the built-in types `char`, `string`, `list`, `tuple`, `option` and `result` in signatures and declarations, with their errors (E0206 to E0212, E0305).
- The WIT of a package contains the types of its interfaces, and types-only interfaces used through `use`.
- Typing of the v0.2 expressions and statements: string, char, record, flags, list and tuple literals, constructors, field accesses, indexes, `match`, the operators on chars, strings, enums and flags, the built-in functions, constant globals and assignments to `mut` fields and `list<mut T>` elements, with their errors (E0306, E0307, E0406 to E0412, E0505 to E0507). `examples/invoice` passes semantic analysis and `weasel wit` prints its WIT.
- E0211 rejects only the recursive types that have no value (§ v2.2.5): a variant has a value as soon as one of its cases has one, so `variant expr { lit(u32), neg(expr) }` is accepted, and `result<a>` has the value `err`. The message names the field without a value and the possible fixes.
- E0213: interfaces of the WIT that use each other's types in a cycle, which WIT forbids, are reported with the steps of the cycle.
- E0214: a `mut` field or a `list<mut T>` in a type that appears in the WIT (the signature of an exported function, or a type of an exported interface) is an error (§ v2.2.7). Mutability stays inside the component, where it maps to WasmGC.
- `_ = f(…);` discards the value of a call explicitly (§ v2.4.16); it is the `drop` that Wasm requires.
- Built-in functions on each integer type `T` (§ v2.4.11): `T::wrapping_add`, `T::wrapping_sub`, `T::wrapping_mul`, `T::wrapping_neg` (signed types) and `T::wrapping_from` compute modulo 2ⁿ; `T::checked_add`, `T::checked_sub` and `T::checked_mul` return `option::none` instead of overflowing.
- Compilation of the v0.2 types to WasmGC (§ v2.6): structs and arrays in one recursion group, variants as tagged struct subtypes, options as nullable references, string literals and cases without payload in shared globals, long literals in data segments, and helpers for string comparison and concatenation, UTF-8 validation, `string::chars`, `string::from_chars`, `char::from_u32` and list copies.
- Values of every v0.2 type cross the component boundary (§ v2.7): each exported function that takes or returns a heap value gets an adapter that copies it through linear memory, with a bump allocator (`cm32p2_realloc`) and a post-return function; the memory only exists when a function needs it. Types-only interfaces work both imported implicitly and exported.
- `weasel call` reads its arguments and prints its result in WAVE (§ v2.9.1), for values of every v0.2 type: `weasel call invoices::total '{number: 42, …}'` prints `ok(1170)`. Invalid arguments are reported with their WaSL type and the reason.

### Changed

- `waslc` and `weasel` 0.2.0.
- `match`, `case`, `record`, `enum`, `variant`, `flags`, `char`, `string`, `list`, `tuple`, `option` and `result` are keywords; using a keyword as an identifier reports E0005.
- Integer arithmetic and conversions give the exact result or trap with `integer overflow` (§ v2.5.6), instead of wrapping silently: `+`, `-`, `*` and unary `-` on integers, conversions between integer types whose value does not fit, and float to integer conversions out of range. A NaN converted to an integer traps with `invalid conversion to integer` instead of giving `0`. The `fib` of the README now traps from `n = 93`, since it also computes fib(n + 1), where it used to return a wrong number from `n = 94`.
- E0413: a call used as a statement must call a function without a return value (§ v2.4.16). `incr();` on a function that returns a value is now an error, so the error of a `result` can no longer be lost silently; write `_ = incr();` to discard it.
- A local of an enum or `option` type can be declared without an initial value (§ v2.4.13): it starts at the default value of its Wasm type, the first case of the enum (index 0) or `option::none` (null). E0410 is reported for the other heap types, whose Wasm references cannot be null.
- The initial value of a global that is not a literal reports E0409 instead of E0100.
- `weasel` creates its wasmtime engine with WasmGC enabled explicitly (§ v2.9.2).
- `weasel call` prints NaN as `nan`, as WAVE requires.

### Removed

- E0205: exported functions have no parameter limit, parameters beyond 16 flat values go through linear memory (§ v2.7.3).

## [0.1.0] - 2026-10-11

First version of the language, implementing the [v0.1 specification](docs/spec_v0.1/README.md).

### Added

- Specification v0.1: language, mapping to WebAssembly and to the Component Model, diagnostics and tooling.
- `waslc` 0.1.0, the compiler library: numbers, booleans, functions, globals, control flow, `interface`s and `world`s, compiled into WebAssembly components with their generated WIT.
- `weasel` 0.1.0, the build tool: `init`, `build`, `check`, `wit`, `call` and `clean`.
- The `calc` example project.
- Continuous integration building and testing `waslc` and `weasel`.

[Unreleased]: https://github.com/kmuck/wasl/compare/v0.5.0...HEAD
[0.5.0]: https://github.com/kmuck/wasl/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/kmuck/wasl/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/kmuck/wasl/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/kmuck/wasl/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/kmuck/wasl/releases/tag/v0.1.0
