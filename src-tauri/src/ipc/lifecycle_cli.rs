#[cfg(windows)]
pub fn try_handle_cli_control() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return None;
    }
    let mut action: Option<&'static str> = None;
    let mut authorize = false;
    let mut reason: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--lifecycle-status" => action = Some("status"),
            "--enter-restricted" => action = Some("enter_restricted"),
            "--restore-normal" => action = Some("restore_normal"),
            "--quit" => action = Some("quit"),
            "--authorize" => authorize = true,
            "--reason" => {
                if let Some(value) = args.get(index + 1) {
                    reason = Some(value.clone());
                    index += 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    let action = action?;
    match crate::platform::windows::control_host::send_cli_command(action, reason, authorize) {
        Ok(body) => {
            println!("{body}");
            let ok = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("ok").and_then(|flag| flag.as_bool()))
                .unwrap_or(false);
            Some(if ok { 0 } else { 1 })
        }
        Err(error) => {
            eprintln!("{error}");
            Some(1)
        }
    }
}
