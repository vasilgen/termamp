//! Puts the icon, the name and the version in the program file for Windows, which shows
//! them in Explorer, on the taskbar and in the Task Manager. Nothing to do elsewhere: a
//! Mac takes them from termamp.app (`scripts/app.sh`).

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set("ProductName", "termamp")
        .set("FileDescription", "termamp")
        .set_icon("assets/icon.ico")
        .compile()?;
    Ok(())
}
