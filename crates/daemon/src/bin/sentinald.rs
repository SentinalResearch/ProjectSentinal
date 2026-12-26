//! `sentinald`: the Sentinal daemon. `sentinald keeper` is the process that
//! holds one terminal across daemon restarts (T5); the daemon starts it.

fn main() {
    daemon::program::main("sentinald")
}
