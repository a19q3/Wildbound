//! Let hosts discover their permanent roster ID before provisioning a room.
fn main() -> std::process::ExitCode {
    let runtime = tokio::runtime::Runtime::new().expect("desktop runtime");
    if let Some((id, name)) = runtime.block_on(wildbound_client::joyid::account()) {
        println!("{name}  {id}");
        std::process::ExitCode::SUCCESS
    } else {
        eprintln!("JoyID did not complete. Check WILDBOUND_SIGNIN_ORIGIN and retry.");
        std::process::ExitCode::FAILURE
    }
}
