use std::io;
use std::path::Path;

use crate::proc::cmd;
use crate::{CoreError, Result};

/// Opens `path` in VS Code. On Windows `code` is a `.cmd` shim, which `Command` does not find without the
/// extension. Starts the editor and returns without waiting for it.
pub fn open_in_editor(path: &Path) -> Result<()> {
    open_with("code.cmd", path)
}

fn open_with(program: &str, path: &Path) -> Result<()> {
    match cmd(program).arg(path).spawn() {
        Ok(_child) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(CoreError::Process(
            "VS Code (code) not found on PATH".into(),
        )),
        Err(e) => Err(CoreError::Process(format!("could not start VS Code: {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn open_in_editor_reports_missing_code() {
        let error = open_with("definitely-missing-xyz.cmd", Path::new("C:\\")).unwrap_err();
        assert_eq!(error.to_string(), "VS Code (code) not found on PATH");
    }
}
