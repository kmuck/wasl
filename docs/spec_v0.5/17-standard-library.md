# 17. Standard library

`text`, `json`, `http` and `cli` (§ 17.2 to § 17.5) are available. `fs` (§ 17.6) is *specified, not available yet*: it is planned for 0.6.

The standard library is the package `wasl:std`, written in WaSL, shipped inside `weasel` and versioned with the compiler: `weasel` 0.5 ships `wasl:std@0.5.0`. Every project depends on it without declaring it (§ 3.5), and a file names one of its interfaces with `use` (§ 6.6):

```wasl
use wasl:std/text;
use wasl:std/json;
```

| Interface | Content | Uses |
|---|---|---|
| `text` | operations on strings (§ 17.2) | nothing |
| `json` | the JSON value, parsing and printing (§ 17.3) | nothing |
| `http` | helpers for the `handle` of `wasi:http/handler`: routes, the request body, the response (§ 17.4) | `wasi:http` 0.3 |
| `cli` | helpers for the `run` of `wasi:cli/run`: arguments, environment, standard streams (§ 17.5) | `wasi:cli` 0.3 |
| `fs` | files as text or bytes (§ 17.6) | `wasi:filesystem` 0.3 |

The library sits above WASI as the standard library of other languages sits above the system calls, but it does not hide it: its functions take and return the types of WASI, such as `types::request` and `types::response` of `wasi:http`, and a program still writes its entry point itself, by exporting `wasi:http/handler` or `wasi:cli/run` (§ 2.4.2, § 17.1). It is a library like the others, which gets no special treatment from the compiler: its functions are compiled into the components that call them (§ 3.5), and what it does with WASI, a program can do too.

The library also has an interface `internal`, the helpers that its other interfaces share. It is not meant for programs, and can change in any version.

The functions below are listed with their signatures; their bodies belong to the library. A parameter or result written `string` is UTF-8 text, as everywhere in WaSL.

## 17.1 Entry points

An HTTP service is a world that exports `wasi:http/handler`, and a command is a world that exports `wasi:cli/run`, with the signatures of WASI (§ 2.4.2, § 15.7, § 15.8). The library only gives them helpers. A service written with it has the same four-line `handle`, which `weasel init --template http` writes (§ 14.2):

```wasl
use wasi:http/types;
use wasl:std/http;

// Run it with `weasel serve hello_http`, then `curl http://127.0.0.1:8080/hello/karim`.
world hello_http {
  import wasi:http/types;

  export wasi:http/handler {
    async func handle(request: types::request) -> result<types::response, types::error_code> {
      local answer = routes::route(request);
      local (response, body) = http::response(answer);
      task.return(result.ok(response));
      http::write(body, answer.body);
    }
  }
}

interface routes {
  async func route(request: types::request) -> http::answer {
    if (http::on(request, http::method::get, "/"))
      return http::reply(200, "text/plain", "Hello!\n");
    if (http::on(request, http::method::get, "/hello/*"))
      return http::reply(200, "text/plain", "Hello, " + http::segment(request, 1) + "!\n");
    return http::not_found();
  }
}
```

- `route` is an ordinary function of the package: it reads the request and returns an `http::answer`, a plain record (§ 17.4). All the logic of the service is there, and a test calls it, or the functions it calls, without a server (§ 3.6).
- `http::response(answer)` creates the response of `wasi:http`, and an `http::body`, the resource that holds the writable ends of its body (§ 7.12). `task.return` delivers the response to the host, then `http::write` writes the body, closes the stream and completes the trailers (§ 8.21).
- `route` is async when it reads the body of the request, which `http::text` does (§ 17.4); otherwise it can be a plain `func`.

A command written with the library:

```wasl
use wasi:cli/types;
use wasl:std/cli;

// Run it with `weasel run hello` or `weasel run hello Karim`.
world hello {
  import wasi:cli/environment;
  import wasi:cli/types;
  import wasi:cli/stdout;

  export wasi:cli/run {
    async func run() -> result {
      local args = cli::args();
      if (list.len(args) > 1)
        cli::print("Hello, " + args[1] + "!\n");
      else
        cli::print("Hello, world!\n");
      return result.ok;
    }
  }
}
```

**In the binary.** One component, which exports `wasi:http/handler` or `wasi:cli/run` and imports the interfaces of WASI that the world writes. The functions of the library that it reaches are internal functions of its module, called with a plain `call`, like the functions of the package (§ 2.3). The WIT of the world says exactly this (§ 13.1), and wasmtime, or any other host, runs the file as it is.

**WASI in the world.** The library calls WASI like any code of the package: a world that reaches a function of the library that calls `wasi:cli/stdout` imports `wasi:cli/stdout`, or it is E0221, whose message gives the `import` to add, and the package of WASI is a dependency of the project (E0215). So the WIT of a world lists every capability its component uses, whether the program or the library uses it.

## 17.2 `text`

```wasl
interface text {
  func split(s: string, separator: string) -> list<string> { … }
  func join(parts: list<string>, separator: string) -> string { … }
  func lines(s: string) -> list<string> { … }
  func trim(s: string) -> string { … }
  func starts_with(s: string, prefix: string) -> bool { … }
  func ends_with(s: string, suffix: string) -> bool { … }
  func contains(s: string, part: string) -> bool { … }
  func find(s: string, part: string) -> option<u32> { … }
  func replace(s: string, from: string, to: string) -> string { … }
  func slice(s: string, start: u32, end: u32) -> option<string> { … }
  func lower(s: string) -> string { … }
  func upper(s: string) -> string { … }
}
```

| Function | Result |
|---|---|
| `split(s, separator)` | the parts of `s` between the occurrences of `separator`, in order: `split("a,b,,c", ",")` is `["a", "b", "", "c"]`, `split("", ",")` is `[""]`. An empty separator gives `[s]`. |
| `join(parts, separator)` | the parts, with `separator` between each two: `join(["a", "b"], ", ")` is `"a, b"` |
| `lines(s)` | the lines of `s`: split on `"\n"`, without a `"\r"` that ends a line, and without the empty line after a final `"\n"`: `lines("a\r\nb\n")` is `["a", "b"]` |
| `trim(s)` | `s` without the spaces, tabs, carriage returns and line feeds at its start and end |
| `starts_with`, `ends_with`, `contains` | whether `s` starts with, ends with, or contains the bytes of the other string |
| `find(s, part)` | the position in bytes of the first occurrence of `part`, or `option.none` |
| `replace(s, from, to)` | `s` with every occurrence of `from`, from left to right, replaced by `to`; an empty `from` gives `s` |
| `slice(s, start, end)` | the bytes from `start` to `end` (excluded), or `option.none` if `start > end`, `end` is past the end, or a bound cuts a character in two |
| `lower(s)`, `upper(s)` | `s` with the ASCII letters in lowercase or uppercase; the other characters are unchanged |

Positions count bytes, as `string.len` does (§ 8.17): a position found by `find` can be given to `slice`. The functions compare bytes: `"é"` written with one code point and with two are different strings.

## 17.3 `json`

```wasl
interface json {
  variant value {
    null,
    boolean(bool),
    number(f64),
    text(string),
    array(list<value>),
    object(list<tuple<string, value>>),
  }

  func parse(s: string) -> result<value, string> { … }
  func stringify(v: value) -> string { … }

  func field(v: value, name: string) -> option<value> { … }
  func as_text(v: value) -> option<string> { … }
  func as_number(v: value) -> option<f64> { … }
  func as_u64(v: value) -> option<u64> { … }
  func as_bool(v: value) -> option<bool> { … }
  func as_array(v: value) -> option<list<value>> { … }
  func from_u64(n: u64) -> value { … }
}
```

- `value` is the JSON value of RFC 8259. It is a recursive type, so it never appears in the WIT (E0208): a function of an exported interface takes or returns the JSON **text**, a `string`, and converts it inside.
- `parse(s)` reads one JSON value, with whitespace around it, as RFC 8259 defines it. The fields of an object keep their order; a name that appears twice keeps both. A number becomes an `f64`: exactly the nearest one when it has at most 15 significant digits and an exponent from `-22` to `22`, which covers integers up to 2⁵³ and the usual decimals, and a close one otherwise, which can differ from the nearest in its last digits near the limits of `f64`. Anything else is `result.err` with a message that gives the position in bytes: `"expected `:` at 12"`.
- `stringify(v)` writes `v` on one line, without spaces, with the fields in their order. A number that is an integer of at most 2⁵³ is written without decimal part (`3`, not `3.0`); another number is written with the fewest of 15, 16 or 17 significant digits that `parse` reads back as the same `f64`, `0.1`, `2.5e21` or `1e-7`, and with an exponent below `-6` or from `17` up; NaN and the infinities, which JSON does not have, are written `null`. Strings are escaped as RFC 8259 requires, and the other characters are written as they are.
- `field(v, name)` is the value of the first field named `name` when `v` is an object, `option.none` otherwise. The `as_…` functions return the payload when `v` has that case; `as_u64` when `v` is a number that is an integer from `0` to 2⁵³, the integers that an `f64` holds exactly. `from_u64(n)` is `number(f64(n))` (§ 10.5).

Reading a record from JSON is written by hand, with `?` on each field:

```wasl
use wasl:std/json;

interface shop {
  record product { id: u32, name: string, price: u64 }

  func product_from_json(v: json::value) -> option<product> {
    return option.some(product {
      id: u32(json::as_u64(json::field(v, "id")?)?),
      name: json::as_text(json::field(v, "name")?)?,
      price: json::as_u64(json::field(v, "price")?)?,
    });
  }
}
```

## 17.4 `http`

```wasl
use wasi:http/types;

interface http {
  type method = types::method;

  record answer {
    status: u16,
    content_type: string,
    body: string,
  }

  resource body {
    contents: stream_writer<u8>,
    trailers: future_writer<result<option<types::trailers>, types::error_code>>,
  }

  func on(request: borrow<types::request>, m: method, pattern: string) -> bool { … }
  func segment(request: borrow<types::request>, index: u32) -> string { … }
  func path(request: borrow<types::request>) -> string { … }
  func header(request: borrow<types::request>, name: string) -> option<string> { … }
  func query_param(request: borrow<types::request>, name: string) -> option<string> { … }
  async func text(request: types::request) -> result<string, string> { … }

  func reply(status: u16, content_type: string, body: string) -> answer { … }
  func not_found() -> answer { … }
  func response(a: answer) -> tuple<types::response, body> { … }
  async func write(b: body, s: string) { … }
}
```

**Reading the request.** The request is the `types::request` of `wasi:http`, which `handle` receives.

- **The method.** `http::method` is an alias of the `method` variant of `wasi:http` (§ 7.14), with its cases: `http::method::get`, `http::method::post`, and `http::method::other("PURGE")` for a method without a case of its own. A misspelled case, `http::method::gte`, is a compile-time error (E0307). `request.get_method() == http::method::get` compares two methods (§ 8.3).
- `on(request, m, pattern)` is true when the method of the request is `m` and its path matches the pattern. The path and the pattern are split on `/`, without empty segments: they match when they have the same number of segments and each segment of the pattern is `*`, which stands for any one segment, or equals the segment of the path, with its `%XX` escapes decoded. `"/products/*"` matches `/products/2` and `/products/2/`, not `/products` or `/products/2/reviews`; `"/"` matches `/`.
- `segment(request, index)` is the segment of the path at `index`, counted from 0, with its `%XX` escapes decoded: for `/products/2`, `segment(request, 1)` is `"2"`. An index past the last segment is a trap, like an index past the end of a list (§ 8.13); after an `on` whose pattern has that segment, it cannot happen.
- `path(request)` is the path as received, without the query: `"/products/2"`; `"/"` when the request has none.
- `header(request, name)` is the value of the first header named `name`, compared without case, if it is valid UTF-8. `query_param(request, name)` is the value of the first parameter `name` of the query, with `+` and the `%XX` escapes decoded, or `option.none`.
- `text(request)` reads the whole body, up to **10 MiB**, and returns it if it is valid UTF-8, or `result.err` with a message. It takes the request, as `types::request::consume_body` does: the request cannot be used after it (§ 9.9), so a route calls `on` and `segment` first.

**Routes.** A service chooses what to do with `if`s, tried in the order of the code: the first that matches wins. A route calls an ordinary function of the package with its parameters, which a test calls directly (§ 3.6).

```wasl
interface routes {
  async func route(request: types::request) -> http::answer {
    if (http::on(request, http::method::get, "/products"))
      return http::reply(200, "application/json", json::stringify(api::all()));
    if (http::on(request, http::method::get, "/products/*"))
      return api::one(http::segment(request, 1));
    if (http::on(request, http::method::post, "/products"))
      return api::create(http::text(request));
    return http::not_found();
  }
}
```

**Answering.**

- `answer` is what a route returns: a status, the value of the `content-type` header, and the body, as text. It is a plain record, which a test compares with `==` (§ 8.3). `reply(status, content_type, body)` builds one; `not_found()` is `reply(404, "text/plain", "not found\n")`.
- `response(a)` creates the response of `wasi:http`, with the status and the `content-type` header of `a`, and its `body`: the resource that holds the writable end of the body stream and of the trailers future (§ 7.12). A status outside `100` to `599` is a trap.
- `write(b, s)` writes the bytes of `s` on the body stream, closes it, and completes the trailers without trailers. It takes `b`. A `body` released without `write`, for instance when `handle` returns early, traps, as a `future_writer` released without its value does (§ 9.9).
- `handle` calls `response` before `task.return`, and `write` after it: the body stream has no buffer, so the host must have the response before the body is written (§ 8.21).

## 17.5 `cli`

```wasl
interface cli {
  func args() -> list<string> { … }
  func env(name: string) -> option<string> { … }
  async func print(s: string) { … }
  async func eprint(s: string) { … }
  async func read_all() -> result<string, string> { … }
  async func fail(message: string) -> result { … }
}
```

- `args()` is the list of the arguments of the command, its own name first, as `wasi:cli/environment` gives them: `weasel run wc notes.txt` gives `["wc", "notes.txt"]` (§ 14.2). It is not async, and can be called from any function.
- `env(name)` is the value of the environment variable `name`, or `option.none`.
- `print(s)` writes `s` on the standard output, `eprint(s)` on the standard error, and both wait until the host has taken the bytes. No line feed is added.
- `read_all()` reads the standard input to its end, and returns it as text, or `result.err` if it is not valid UTF-8 or cannot be read.
- `fail(message)` writes `error: <message>` and a line feed on the standard error, and returns `result.err`, the error of `wasi:cli/run`, with which the command exits with the code `1`: `return cli::fail("usage: wc < file");`.

`print`, `eprint`, `read_all` and `fail` are async, as the streams of WASI 0.3 are: only an async function calls them (E0416), so a function that prints is an `async func`, and so are its callers. `args` and `env` are not async.

```wasl
use wasi:cli/types;
use wasl:std/cli;
use wasl:std/text;

// wc: counts the words of the standard input, `weasel run wc < notes.txt`
world wc {
  import wasi:cli/environment;
  import wasi:cli/types;
  import wasi:cli/stdin;
  import wasi:cli/stdout;
  import wasi:cli/stderr;

  export wasi:cli/run {
    async func run() -> result {
      if (list.len(cli::args()) > 1)
        return cli::fail("usage: wc < file");
      match (cli::read_all()) {
        case ok(input) {
          cli::print(s32.to_string(count::words(input)) + " words\n");
          return result.ok;
        }
        case err(message) {
          return cli::fail(message);
        }
      }
    }
  }
}

interface count {
  func words(input: string) -> s32 {
    local words = 0;
    for (line in text::lines(input)) {
      for (w in text::split(line, " ")) {
        if (w != "")
          words = words + 1;
      }
    }
    return words;
  }
}
```

## 17.6 `fs`

*Specified, not available yet, planned for 0.6.* The directories that the host gives a program come from `preopens::get_directories` of `wasi:filesystem`, a `list<tuple<descriptor, string>>`: a list of handles, which WaSL cannot hold yet (E0220). `fs` waits for a rule that takes such a list apart.

```wasl
interface fs {
  async func read_text(path: string) -> result<string, string> { … }
  async func read_bytes(path: string) -> result<list<u8>, string> { … }
  async func write_text(path: string, text: string) -> result<_, string> { … }
  async func write_bytes(path: string, bytes: list<u8>) -> result<_, string> { … }
  async func list_dir(path: string) -> result<list<string>, string> { … }
}
```

- A path is relative, with `/` separators, and is resolved in a directory that the host gives the program: with `weasel run --dir .`, `"notes.txt"` is `./notes.txt` (§ 14.2). A path that leaves that directory, through `..` or as an absolute path, is an error, as WASI requires.
- `read_text` and `read_bytes` read the whole file; `read_text` fails if it is not valid UTF-8. `write_text` and `write_bytes` create the file, or replace its contents. `list_dir` gives the names of the entries of a directory, sorted.
- An error is a message that starts with the path: `"notes.txt: no such file or directory"`.

## 17.7 Limits

What the library of 0.5 does not do, and what to do instead:

- **Streaming.** `http::text` reads the whole body of a request, up to 10 MiB, and `http::write` writes the whole body of a response at once. A service that streams, such as a large download or server-sent events, writes its body with the streams of `wasi:http` itself (§ 15.8).
- **Binary bodies and other headers.** An `answer` has a text body and one header, `content-type`. A service that needs more builds the `types::response` itself, with `types::fields`.
- **Outgoing requests.** `wasl:std/http` serves requests but does not send them. A service that calls another HTTP service imports `wasi:http/client` itself, until the library offers it.
- **The rest of WASI.** Clocks, random numbers, sockets and the other interfaces of WASI are imported directly (§ 2.5).
