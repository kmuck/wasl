//! `weasel fmt [--check]` (§ 14.2): the source and test files in the layout of WaSL.

use std::fs;
use std::process::ExitCode;

use crate::error::{Error, Result};
use crate::project::{Project, display};

/// Formats the files of `src/` and `tests/`. With `check`, writes nothing, prints the
/// files that would change on standard output, and fails if there is one. A file with a
/// syntax error is reported and left as it is, and the command fails.
pub fn fmt(check: bool) -> Result<ExitCode> {
    let mut project = Project::load()?;
    project.add_tests()?;
    let mut failed = false;
    for id in project.sources.ids() {
        let file = project.sources.get(id);
        let path = display(&file.path);
        match waslc::fmt::format(id, &file.text) {
            Err(d) => {
                eprintln!("{}", d.display(&project.sources));
                failed = true;
            }
            Ok(text) if text == file.text => {}
            Ok(_) if check => {
                println!("{path}");
                failed = true;
            }
            Ok(text) => {
                fs::write(&file.path, text)
                    .map_err(|e| Error::new(format!("cannot write `{path}`: {e}")))?;
                eprintln!("Formatted `{path}`");
            }
        }
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
