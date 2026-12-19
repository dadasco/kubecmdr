// Disposable fixture-only shell. No access to profiles, commands or clusters.
use kubecmdr_core::{project, ModelInput, ModelOutput};

#[tauri::command]
async fn evaluate(input: ModelInput) -> ModelOutput {
    project(input)
}

#[tauri::command]
fn streaming() -> bool {
    std::env::var_os("POD_STREAM").is_some()
}

#[tauri::command]
fn count() -> usize {
    std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(1000)
}

#[tauri::command]
fn report(app: tauri::AppHandle, message: String) {
    println!("{message}");
    if message.starts_with("DONE") || message.starts_with("FAIL") {
        app.exit(0)
    }
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![evaluate, count, streaming, report])
        .run(tauri::generate_context!())
        .unwrap();
}
