//! The icon, and the name and version that Windows shows in "Open with" and the Task Manager.

fn main() -> std::io::Result<()> {
    const ICON: &str = "../../assets/skimviewer-icons/windows/skimviewer.ico";
    println!("cargo:rerun-if-changed={ICON}");
    winresource::WindowsResource::new().set_icon(ICON).set("ProductName", "SkimViewer").set("FileDescription", "SkimViewer, installs new versions").compile()
}
