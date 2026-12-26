//! What `sentinald` and its older name `tad` do with their arguments.

/// Run the program called `name` and exit. Only a call without arguments
/// starts the daemon, so a mistyped option never does.
pub fn main(name: &str) -> ! {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let code = match arguments.as_slice() {
        [] => serve(),
        ["keeper", "stop-all", ..] => match crate::keeper::stop_all() {
            Ok(count) => {
                println!("asked {count} keeper(s) to stop");
                0
            }
            Err(error) => {
                eprintln!("{name} keeper stop-all: {error}");
                1
            }
        },
        ["keeper", ..] => crate::keeper::process::main(),
        ["--version" | "-V" | "version", ..] => {
            println!("{name} {}", crate::DAEMON_VERSION);
            0
        }
        ["--help" | "-h" | "help", ..] => {
            println!("{}", usage(name));
            0
        }
        [unknown, ..] => {
            eprintln!("{name}: unknown argument '{unknown}'\n{}", usage(name));
            2
        }
    };
    std::process::exit(code)
}

fn usage(name: &str) -> String {
    format!(
        "Usage: {name}            start the daemon; TA_CONFIG names its config file\n\
        \x20      {name} --version  print the version\n\
         See and control terminals with `sentinal`."
    )
}

fn serve() -> i32 {
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("Error: {error:?}");
            return 1;
        }
    };
    let result = runtime.block_on(crate::entry::run());
    if let Err(error) = &result {
        eprintln!("Error: {error:?}");
    }
    // Exit now: dropping the runtime would wait for blocking tasks (PTY
    // readers, log tails), which can outlive SIGTERM and stall launchd/systemd.
    std::process::exit(i32::from(result.is_err()))
}
