use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

fn parse_args(args: impl IntoIterator<Item = OsString>) -> Option<(PathBuf, String)> {
    let mut root = None;
    let mut pipe = None;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        match flag.to_str()? {
            "--root" if root.is_none() => root = Some(PathBuf::from(args.next()?)),
            "--pipe" if pipe.is_none() => pipe = Some(args.next()?.into_string().ok()?),
            _ => return None,
        }
    }
    let (root, pipe) = (root?, pipe?);
    let valid_pipe = !pipe.is_empty()
        && pipe.len() <= 256 - r"\\.\pipe\".len()
        && pipe
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == b'-');
    (root.is_absolute() && valid_pipe).then_some((root, pipe))
}

fn main() -> ExitCode {
    let Some((root, pipe)) = parse_args(std::env::args_os().skip(1)) else {
        eprintln!("usage: termplex-host --root <absolute-private-folder> --pipe <private-name>");
        return ExitCode::FAILURE;
    };
    match termplex_host::server::run(root, pipe) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
