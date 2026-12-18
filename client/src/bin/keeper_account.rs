//! Let hosts discover their permanent roster ID before provisioning a room.
fn main() -> std::process::ExitCode {
    let runtime = tokio::runtime::Runtime::new().expect("desktop runtime");
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [cmd, input @ ..] = args.as_slice()
        && cmd == "home"
    {
        if let Some(reply) = runtime.block_on(wildbound_client::joyid::home_command(input)) {
            println!("{reply}");
            return std::process::ExitCode::SUCCESS;
        }
        eprintln!(
            "JoyID home request unavailable. Use home, home wake WORLD or home \
             resident|visitor|remove WORLD PLAYER, home stable [AFTER], home \
             move ASSET GENERATION WORLD|stable [TICKET], home cancel TICKET or home archive ORDER."
        );
        return std::process::ExitCode::FAILURE;
    }
    if let Some((id, name)) = runtime.block_on(wildbound_client::joyid::account()) {
        println!("{name}  {id}");
        std::process::ExitCode::SUCCESS
    } else {
        eprintln!("JoyID did not complete. Check WILDBOUND_SIGNIN_ORIGIN and retry.");
        std::process::ExitCode::FAILURE
    }
}
