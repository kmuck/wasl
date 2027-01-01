//! `weasel init`: creates a new project.

use std::fs;
use std::path::Path;

use clap::ValueEnum;
use waslc::Package;

use crate::error::{Error, Result};
use crate::manifest;

/// The program a new project starts with (§ 14.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Template {
    /// An interface with a function, called with `weasel call`.
    Lib,
    /// A command of WASI 0.3, run with `weasel run`.
    Cli,
    /// An HTTP service of WASI 0.3, served with `weasel serve`.
    Http,
}

/// Creates the project of `package`, `namespace:name` or `namespace:name@version` as in
/// WIT, in a new directory named after the package name, from `template`.
pub fn init(package: &str, template: Template) -> Result<()> {
    let (id, version) = match package.split_once('@') {
        Some((id, version)) => (id, version),
        None => (package, "0.1.0"),
    };
    let Some((namespace, name)) = id.split_once(':') else {
        return Err(Error::new(format!(
            "invalid package `{package}`: expected `namespace:name`, such as `acme:shop`"
        )));
    };
    let package = Package::new(namespace, name, version).map_err(|d| Error::new(d.message))?;

    // The world is named after the project: `hello-world` → `hello_world`.
    let world = name.replace('-', "_");
    if waslc::lexer::is_reserved(&world) {
        return Err(Error::new(format!(
            "`{name}` cannot be used as a project name: `{world}` is a reserved word in WaSL"
        )));
    }

    let dir = Path::new(name);
    if dir.exists() {
        return Err(Error::new(format!("destination `{name}` already exists")));
    }
    let write = |path: &Path, text: &str| {
        fs::write(path, text)
            .map_err(|e| Error::new(format!("cannot write `{}`: {e}", path.display())))
    };
    fs::create_dir_all(dir.join("src"))
        .map_err(|e| Error::new(format!("cannot create `{name}`: {e}")))?;
    let (dependency, source) = match template {
        Template::Lib => ("", lib(&world)),
        Template::Cli => ("\n[dependencies]\n\"wasi:cli\" = \"0.3.0\"\n", cli(&world)),
        Template::Http => (
            "\n[dependencies]\n\"wasi:http\" = \"0.3.0\"\n",
            http(&world),
        ),
    };
    write(
        &dir.join(manifest::FILE_NAME),
        &(manifest::render(&package) + dependency),
    )?;
    write(&dir.join("src").join(format!("{world}.wasl")), &source)?;

    eprintln!("Created project `{name}` in `{name}/`");
    eprintln!();
    eprintln!("    cd {name}");
    match template {
        Template::Lib => {
            eprintln!("    weasel build {world}");
            eprintln!("    weasel call {world} math::add 1 2");
        }
        Template::Cli => eprintln!("    weasel run {world}"),
        Template::Http => {
            eprintln!("    weasel serve {world} &");
            eprintln!("    curl http://127.0.0.1:8080/hello/karim");
        }
    }
    Ok(())
}

/// Source of the project `lib`: an interface.
fn lib(world: &str) -> String {
    format!(
        r#"// A world describes a component: the interfaces it exports.
world {world} {{
  export math;
}}

// Every function of an exported interface is part of the component's interface.
interface math {{

  func add(a: s32, b: s32) -> s32 {{
    return a + b;
  }}

}}
"#
    )
}

/// Source of the project `cli`: the command of § 17.1.
fn cli(world: &str) -> String {
    format!(
        r#"// A command of WASI 0.3: the world exports `wasi:cli/run`, and prints with the
// standard library. Run it with `weasel run {world}` or `weasel run {world} Karim`.

use wasi:cli/types;
use wasl:std/cli;

world {world} {{
  import wasi:cli/environment;
  import wasi:cli/types;
  import wasi:cli/stdout;

  export wasi:cli/run {{
    async func run() -> result {{
      local args = cli::args();
      if (list.len(args) > 1)
        cli::print(greeting::text(args[1]));
      else
        cli::print(greeting::text("world"));
      return result.ok;
    }}
  }}
}}

interface greeting {{
  func text(name: string) -> string {{
    return "Hello, " + name + "!\n";
  }}
}}
"#
    )
}

/// Source of the project `http`: the service of § 17.1.
fn http(world: &str) -> String {
    format!(
        r#"// An HTTP service of WASI 0.3: the world exports `wasi:http/handler`, and routes
// with the standard library. Serve it with `weasel serve {world}`, then
// `curl http://127.0.0.1:8080/hello/karim`.

use wasi:http/types;
use wasl:std/http;

world {world} {{
  import wasi:http/types;

  export wasi:http/handler {{
    async func handle(request: types::request) -> result<types::response, types::error_code> {{
      local answer = routes::route(request);
      local (response, body) = http::response(answer);
      // The host sends the response, then the handler writes its body.
      task.return(result.ok(response));
      http::write(body, answer.body);
    }}
  }}
}}

interface routes {{
  async func route(request: types::request) -> http::answer {{
    if (http::on(request, http::method::get, "/"))
      return http::reply(200, "text/plain", "Hello!\n");
    if (http::on(request, http::method::get, "/hello/*"))
      return http::reply(200, "text/plain", "Hello, " + http::segment(request, 1) + "!\n");
    return http::not_found();
  }}
}}
"#
    )
}
