pub(crate) fn shell(which: impl Fn(&str) -> bool) -> String {
    if which("pwsh.exe") {
        "pwsh.exe"
    } else {
        "powershell.exe"
    }
    .into()
}
