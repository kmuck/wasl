//! `weasel`, the build tool of the WaSL language.

mod call;
mod compose;
mod deps;
mod error;
mod fmt;
mod host;
mod init;
mod keyvalue;
mod manifest;
mod project;
mod run;
mod serve;
mod sql;
mod test;

use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::process::ExitCode;

use clap::{ArgAction, Args, Parser, Subcommand};

use error::{Error, Result};
use project::{BUILD_DIR, Project};

/// The command line has one spelling per option (§ 14.1): long options only, and no
/// `help` command, so `--help` and `--version` replace clap's `-h`, `-V` and `weasel help`.
#[derive(Parser)]
#[command(
    name = "weasel",
    version,
    about = "Build tool for the WaSL language",
    disable_help_flag = true,
    disable_version_flag = true,
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    #[command(flatten)]
    help: Help,
    /// Print version
    #[arg(long, action = ArgAction::Version)]
    version: (),
}

/// `--help`, the only spelling of help, on `weasel` and on every command.
#[derive(Args)]
struct Help {
    /// Print help
    #[arg(long, action = ArgAction::Help, global = true)]
    help: (),
}

#[derive(Subcommand)]
enum Command {
    /// Create a new project in a new directory
    Init {
        /// Package of the project, `namespace:name` or `namespace:name@version`
        /// (kebab-case); the directory is named after the package name
        package: String,
        /// Program the project starts with: an interface (`lib`), a command of WASI 0.3
        /// (`cli`) or an HTTP service of WASI 0.3 (`http`)
        #[arg(long, value_enum, default_value_t = init::Template::Lib)]
        template: init::Template,
    },
    /// Compile a world into a component (build/<world>.wasm)
    Build {
        /// World to build
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        world: Option<String>,
        /// Build every world of the package
        #[arg(long)]
        all: bool,
    },
    /// Check the project for errors without producing components
    Check,
    /// Print the WIT of the package
    Wit,
    /// Call a function exported by a world of the project
    Call {
        /// World whose component runs the function
        world: String,
        /// Function to call: `interface::function`
        function: String,
        /// Arguments, one per parameter
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Run a world as a command, through its export of `wasi:cli/run`
    Run {
        /// World to run, then the arguments of the program, given unchanged (even
        /// `--help`)
        #[arg(
            value_names = ["WORLD", "ARGUMENTS"],
            required = true,
            trailing_var_arg = true,
            allow_hyphen_values = true
        )]
        command: Vec<String>,
    },
    /// Serve a world over HTTP, through its export of `wasi:http/handler`
    Serve {
        /// World to serve
        world: String,
        /// Address to listen on
        #[arg(long, value_name = "HOST:PORT", default_value = "127.0.0.1:8080")]
        addr: SocketAddr,
        /// Give each request a new instance, whose globals start from their initial
        /// values, instead of an instance whose request has ended
        #[arg(long)]
        fresh: bool,
        /// Give the database `NAME` that the world opens with `wasi:sql` (experimental):
        /// `--sql users=postgres://localhost/auth`; repeat for several databases
        #[arg(long, value_name = "NAME=URL")]
        sql: Vec<String>,
        /// Keep the buckets of `wasi:keyvalue` (experimental) in `memory`, or on a
        /// Redis server: `--kv redis://localhost`
        #[arg(long, value_name = "URL", default_value = "memory")]
        kv: String,
    },
    /// Run the tests of the test files (tests/)
    Test {
        /// Run only the tests whose name (`interface::function`) contains this text
        filter: Option<String>,
    },
    /// Rewrite the source and test files in the layout of WaSL
    Fmt {
        /// Write nothing: print the files that would change, and fail if there is one
        #[arg(long)]
        check: bool,
    },
    /// Remove the build directory
    Clean,
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Runs a command, and returns the exit code of `weasel`: that of the program for
/// `weasel run` (§ 14.2), success otherwise.
fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Init { package, template } => init::init(&package, template)?,
        Command::Build { world, all } => build(world.as_deref(), all)?,
        Command::Check => {
            let project = Project::load()?;
            project.analyze()?;
            eprintln!("No errors in `{}`", project.package.name);
        }
        Command::Wit => {
            let project = Project::load()?;
            let wit = project
                .analyze()?
                .wit()
                .map_err(|d| Error::diagnostic(&d, &project.sources))?;
            print!("{wit}");
        }
        Command::Call {
            world,
            function,
            args,
        } => {
            if let Some(result) = call::call(&Project::load()?, &world, &function, &args)? {
                println!("{result}");
            }
        }
        Command::Run { command } => {
            let (world, args) = command.split_first().expect("a world");
            return run::run(&Project::load()?, world, args);
        }
        Command::Serve {
            world,
            addr,
            fresh,
            sql,
            kv,
        } => serve::serve(&Project::load()?, &world, addr, !fresh, &sql, &kv)?,
        Command::Test { filter } => return test::test(&mut Project::load()?, filter.as_deref()),
        Command::Fmt { check } => return fmt::fmt(check),
        Command::Clean => {
            if Path::new(BUILD_DIR).exists() {
                fs::remove_dir_all(BUILD_DIR)
                    .map_err(|e| Error::new(format!("cannot remove `{BUILD_DIR}`: {e}")))?;
                eprintln!("Removed `{BUILD_DIR}/`");
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Builds one world, or every world with `--all`, after one analysis (§ 14.2).
fn build(world: Option<&str>, all: bool) -> Result<()> {
    let project = Project::load()?;
    let analysis = project.analyze()?;
    let worlds: Vec<String> = if all {
        analysis.worlds().iter().map(|w| w.name.clone()).collect()
    } else {
        vec![world.expect("a world").to_string()]
    };
    for world in &worlds {
        let bytes = project.build(&analysis, world)?;
        fs::create_dir_all(BUILD_DIR)
            .map_err(|e| Error::new(format!("cannot create `{BUILD_DIR}`: {e}")))?;
        let path = format!("{BUILD_DIR}/{world}.wasm");
        fs::write(&path, bytes).map_err(|e| Error::new(format!("cannot write `{path}`: {e}")))?;
        eprintln!("Built `{path}`");
    }
    Ok(())
}
