use tauri::{plugin::TauriPlugin, Runtime};

const SCRIPT: &str = r#"
window.addEventListener("DOMContentLoaded", () => {
  const style = document.createElement("style");
  style.textContent = `
    *, *::before, *::after {
      -webkit-user-select: none !important;
      user-select: none !important;
    }
    input, textarea,
    [contenteditable]:not([contenteditable="false"]),
    [contenteditable]:not([contenteditable="false"]) *,
    #remote-url, #remote-pin {
      -webkit-user-select: text !important;
      user-select: text !important;
    }
    .st-cmd code {
      -webkit-user-select: all !important;
      user-select: all !important;
    }
  `;
  document.head.appendChild(style);
});
"#;

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    tauri::plugin::Builder::new("no-select")
        .js_init_script(SCRIPT.to_string())
        .build()
}