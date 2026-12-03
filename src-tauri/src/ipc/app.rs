use tauri::AppHandle;

#[tauri::command]
pub async fn app_quit(app: AppHandle) -> Result<(), String> {
    super::lifecycle::shutdown_runtime(&app).await;
    app.exit(0);
    Ok(())
}
