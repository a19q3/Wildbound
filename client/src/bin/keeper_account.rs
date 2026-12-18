//! Resolve a permanent keeper ID or manage an official Wildbound home.
use std::process::ExitCode;

const USAGE: &str = "Usage: keeper_account [home [COMMAND]]

With no arguments, sign in with JoyID and print your keeper name and ID.
Use home to list your worlds. Home commands also use JoyID.

  home wake WORLD
  home resident|visitor|remove WORLD PLAYER
  home stable [AFTER]
  home move ASSET GENERATION WORLD|stable [TICKET]
  home cancel TICKET
  home archive ORDER

  -h, --help    Show this help without signing in";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let home = match args.as_slice() {
        [] => None,
        [cmd, input @ ..] if cmd == "home" => Some(input),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        },
    };
    let runtime = tokio::runtime::Runtime::new().expect("desktop runtime");
    if let Some(input) = home {
        if let Some(reply) = runtime.block_on(wildbound_client::joyid::home_command(input)) {
            println!("{reply}");
            return ExitCode::SUCCESS;
        }
        eprintln!("JoyID home request unavailable.\n{USAGE}");
        return ExitCode::FAILURE;
    }
    if let Some((id, name)) = runtime.block_on(wildbound_client::joyid::account()) {
        println!("{name}  {id}");
        ExitCode::SUCCESS
    } else {
        eprintln!("JoyID did not complete. Check WILDBOUND_SIGNIN_ORIGIN and retry.");
        ExitCode::FAILURE
    }
}
