//! Command-line arguments for `sentinal` (also installed as `ta`).

use crate::{hook_report::ReportKind, hook_script::HookShell};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// Sentinal: persistent, observable terminal Sessions.
#[derive(Debug, Parser)]
#[command(
    name = "sentinal",
    version = crate::version::VERSION.as_str(),
    about,
    after_help = "Attach: `sentinal attach <id>`; detach while attached with Ctrl+J (or run `sentinal detach` inside the Session), and the Session keeps running. AI agents: `sentinal agent-guide`."
)]
pub struct Cli {
    /// Daemon WebSocket URL.
    #[arg(long, env = "SENTINAL_URL")]
    pub url: Option<String>,
    /// Bearer token file; defaults to ~/.config/terminal-agent/token.
    #[arg(long, env = "SENTINAL_TOKEN_FILE")]
    pub token_file: Option<PathBuf>,
    /// Operation to perform.
    #[command(subcommand)]
    pub command: Command,
}

/// Commands supported by `sentinal`.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// List sessions on the daemon.
    #[command(name = "ls")]
    List {
        /// Print the API's `Session` objects as JSON.
        #[arg(long)]
        json: bool,
        /// Also list ended and hidden Sessions.
        #[arg(long)]
        all: bool,
    },
    /// Live text view of this Machine's load and running Sessions.
    Top {
        /// Print one snapshot and exit (also the default when not on a terminal).
        #[arg(long)]
        once: bool,
        /// Print one snapshot as JSON (Machine, details, latest sample, Sessions).
        #[arg(long)]
        json: bool,
    },
    /// One Session's progress, training numbers, health, processes, and Events.
    Status {
        /// Session ID.
        id: u64,
        /// Print the Session, its Events, and its processes as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Why the latest failed Command failed.
    Why {
        /// Session ID; without one, the latest failure on this Machine.
        id: Option<u64>,
    },
    /// A local model that points at the line causing a failure no rule knows.
    Think {
        /// What to do.
        #[command(subcommand)]
        action: crate::think_command::ThinkAction,
    },
    /// Create a new persistent session.
    New {
        /// Initial working directory.
        #[arg(long)]
        cwd: Option<PathBuf>,
    },
    /// Attach the local terminal to a session.
    Attach {
        /// Session ID.
        id: u64,
    },
    /// Kill a session.
    Kill {
        /// Session ID.
        id: u64,
    },
    /// Queue work on a Machine, start it, and follow it: `sentinal job add -- COMMAND`.
    Job(crate::job_args::JobArgs),
    /// Print the guide for AI agents using Sentinal on this Machine.
    AgentGuide,
    /// Alias for `agent-guide`, so `sentinal help agents` prints the guide.
    #[command(name = "agents", hide = true)]
    Agents,
    /// Print the skill file an AI agent can add to its own instructions.
    #[command(alias = "skill")]
    AgentSkill {
        /// Add or update the skill in this project's AGENTS.md or CLAUDE.md,
        /// after showing you the exact change and asking on your terminal.
        #[arg(long)]
        install: bool,
        /// The instructions file to change instead of AGENTS.md / CLAUDE.md.
        #[arg(long, requires = "install", value_name = "FILE")]
        file: Option<PathBuf>,
    },
    /// From inside a Session: tell the owner what you, an AI agent, are doing.
    ///
    /// Prints nothing and exits 0 when not inside Sentinal or when the daemon
    /// is down, so it is always safe to call.
    AgentState {
        /// What to report.
        #[command(flatten)]
        report: crate::agent_state_command::Report,
    },
    /// From inside an attached Session: detach, as Ctrl+J does.
    ///
    /// Every terminal attached to this Session with `sentinal attach` or
    /// `sentinal watch` lets go; the Session keeps running. Web viewers stay.
    Detach,
    /// Put a Session in a group, e.g. `layout-tests/gemma`, or take it out.
    ///
    /// Sessions in one group show together in the web app, and its finished
    /// Sessions can be hidden at once. Up to four parts split by `/`.
    Group {
        /// Session ID.
        id: u64,
        /// Group path; leave out with --clear.
        #[arg(required_unless_present = "clear")]
        path: Option<String>,
        /// Take the Session out of its group.
        #[arg(long, conflicts_with = "path")]
        clear: bool,
    },
    /// Show Claude Code Sessions as a chat: link their conversation file (AC1).
    AgentChat {
        /// What to do.
        #[command(subcommand)]
        action: AgentChatAction,
    },
    /// Serve Sentinal's agent tools to an MCP client over stdio (Claude Code, Claude Desktop, …).
    ///
    /// Needs an agent token from Settings → Agents, in SENTINAL_AGENT_TOKEN
    /// or a file. The control enforces the agent's level on every call.
    Mcp {
        /// The control's origin, e.g. https://sentinal.example-tailnet.ts.net.
        #[arg(long, env = "SENTINAL_CONTROL_URL")]
        control: String,
        /// File holding the agent token (else SENTINAL_AGENT_TOKEN).
        #[arg(long, env = "SENTINAL_AGENT_TOKEN_FILE")]
        token_file: Option<PathBuf>,
        /// Also allow an http:// control on loopback or a Tailscale IP (development).
        #[arg(long)]
        development: bool,
    },
    /// Complete the Command line being typed from this Machine's history (5.A).
    ///
    /// The shell widget (Ctrl-Space, from `sentinal hook`) passes the line in
    /// SENTINAL_COMPLETE_PREFIX so it never appears in `ps`.
    Complete {
        /// Text typed so far (else SENTINAL_COMPLETE_PREFIX).
        prefix: Option<String>,
        /// Directory being typed in; defaults to the current one.
        #[arg(long)]
        cwd: Option<PathBuf>,
        /// Most completions to print.
        #[arg(long, default_value_t = 9, value_parser = clap::value_parser!(u32).range(1..=20))]
        limit: u32,
        /// Also offer Commands that never succeeded.
        #[arg(long)]
        include_failed: bool,
        /// Print a JSON array of completions instead of one line each.
        #[arg(long)]
        json: bool,
    },
    /// Check this Machine's installation and whether its sentinald works now.
    #[command(visible_alias = "diagnostics")]
    Doctor {
        /// Installed program prefix; defaults to ~/.local.
        #[arg(long)]
        prefix: Option<PathBuf>,
        /// Daemon configuration directory; defaults to ~/.config/terminal-agent.
        #[arg(long)]
        config_dir: Option<PathBuf>,
        /// Also check a pilot control: loopback-only listeners, Serve and
        /// Funnel, HTTPS, the published release, and backup age.
        #[arg(long)]
        pilot: bool,
        /// On the control: save the health report (Settings → Diagnostics) to a file.
        #[arg(long)]
        report: bool,
        /// Report range: 1h, 24h (default), 7d, or 30d.
        #[arg(long, requires = "report")]
        range: Option<String>,
        /// Machine names in the report: anonymous (default) or real.
        #[arg(long, requires = "report")]
        names: Option<String>,
        /// Where to save it; defaults to ./sentinal-health-<range>.json.
        #[arg(long, requires = "report")]
        output: Option<PathBuf>,
    },
    /// Make this Machine a control, or connect it to one, after a preview.
    ///
    /// Re-running finishes what is missing and changes nothing that is right.
    Setup {
        /// Role to set up; asked when absent.
        #[arg(long, value_enum)]
        role: Option<SetupRoleArg>,
        /// Display name for this control (or, as a worker, this Machine).
        #[arg(long)]
        name: Option<String>,
        /// Worker: the control's https origin (skips the question).
        #[arg(long)]
        control_url: Option<String>,
        /// Apply the preview without asking (never approves pairing).
        #[arg(long)]
        yes: bool,
        /// Worker: read the one-time code from one stdin line.
        #[arg(long)]
        code_stdin: bool,
        /// Installed program prefix; defaults to the running binary's prefix.
        #[arg(long)]
        prefix: Option<PathBuf>,
        /// Daemon configuration directory; defaults to ~/.config/terminal-agent.
        #[arg(long)]
        config_dir: Option<PathBuf>,
    },
    /// Back up or restore this Machine's config and data (credentials included).
    Backup {
        /// Backup operation.
        #[command(subcommand)]
        action: BackupAction,
        /// Daemon configuration directory; defaults to ~/.config/terminal-agent.
        #[arg(long, global = true)]
        config_dir: Option<PathBuf>,
    },
    /// Check, install, or roll back signed releases on the control.
    Release {
        /// Release action.
        #[command(subcommand)]
        action: crate::release_args::ReleaseAction,
        /// Shared release options.
        #[command(flatten)]
        options: crate::release_args::ReleaseOptions,
    },
    /// Check for, install, or explicitly roll back a verified worker release.
    Update {
        /// Report whether the stable release differs without installing it.
        #[arg(long, conflicts_with = "rollback")]
        check: bool,
        /// Explicitly permit installing this older stable release.
        #[arg(long, value_name = "VERSION")]
        rollback: Option<String>,
        /// Installed program prefix; defaults to the running binary's prefix.
        #[arg(long)]
        prefix: Option<PathBuf>,
        /// Record the outcome here (used by sentinald for dashboard updates).
        #[arg(long, hide = true)]
        result_file: Option<PathBuf>,
        /// Update even though it ends this Machine's live terminals.
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Run this terminal inside a persistent Sentinal Session and attach.
    ///
    /// With `-- COMMAND [ARG...]`, the Command runs once in the Session's
    /// shell and the shell stays open afterwards. Detach with Ctrl+J;
    /// closing the window also only detaches.
    Watch {
        /// Pick up this Session: an ID, MACHINE:ID, its title, its agent
        /// (`claude`), or its folder. Without one, choose from a list.
        #[arg(value_name = "NAME|ID", conflicts_with_all = ["command", "new", "last"])]
        target: Option<String>,
        /// Pick up the Session that changed most recently.
        #[arg(long, conflicts_with_all = ["command", "new"])]
        last: bool,
        /// Start a new shell Session instead of picking one up.
        #[arg(long, conflicts_with = "command")]
        new: bool,
        /// Only Sessions on this Machine (its name or ID).
        #[arg(long, value_name = "NAME")]
        machine: Option<String>,
        /// Without a terminal: print the list as JSON.
        #[arg(long)]
        json: bool,
        /// Session title shown in `ls` and the web UI.
        #[arg(short = 't', long)]
        title: Option<String>,
        /// Group path, e.g. `layout-tests/gemma/job-12`: Sessions in one group show together.
        #[arg(long, value_name = "PATH")]
        group: Option<String>,
        /// End the Session when the Command ends, with its exit code (for jobs).
        ///
        /// The Command replaces the shell, so the Session finishes COMPLETED
        /// or FAILED instead of waiting at a prompt.
        #[arg(long, requires = "command")]
        exit: bool,
        /// Start the Command, print the Session ID, and return without attaching.
        ///
        /// Needs no terminal and may run inside another Session, so AI agents
        /// and scripts can run work under Sentinal.
        #[arg(short = 'd', long, requires = "command")]
        detach: bool,
        /// Start in its own working folder (kept afterwards for review).
        ///
        /// Still runs as you: a separate place to work, not a security boundary.
        #[arg(long)]
        sandbox: bool,
        /// With --sandbox: work in this folder instead of a new one.
        #[arg(long, value_name = "DIR", requires = "sandbox")]
        cwd: Option<PathBuf>,
        /// Command and arguments, passed exactly as given after `--`.
        #[arg(last = true, num_args = 1.., value_name = "COMMAND")]
        command: Option<Vec<String>>,
    },
    /// Put new interactive terminals into FULL Sessions automatically (opt-in).
    Auto {
        /// Auto-wrap operation.
        #[command(subcommand)]
        action: AutoAction,
    },
    /// Observe an existing same-user process read-only (ADOPTED / PROCESS).
    ///
    /// Sentinal samples the process tree's Metrics and notices when it ends.
    /// It never signals, traces, or writes to the process; the exit code of an
    /// adopted process is always unknown.
    #[command(group(clap::ArgGroup::new("target").required(true).args(["pid", "pick"])))]
    Adopt {
        /// Process ID to adopt.
        pid: Option<u32>,
        /// Choose from your running processes instead of naming a PID.
        #[arg(long)]
        pick: bool,
        /// Log file the process writes; Sentinal follows it read-only for Events.
        #[arg(long, value_name = "PATH")]
        log: Option<PathBuf>,
        /// Session title shown in `ls` and the web UI.
        #[arg(short = 't', long)]
        title: Option<String>,
        /// Group path, e.g. `layout-tests/gemma`: Sessions in one group show together.
        #[arg(long, value_name = "PATH")]
        group: Option<String>,
    },
    /// Connect this already-installed Machine to an owner-selected control Machine.
    ///
    /// Create a one-time code in the control's Settings → Machines → Add
    /// Machine, then type it at the hidden prompt. The code is never accepted
    /// on the command line.
    Connect {
        /// Control origin, e.g. `https://sentinal-control.<tailnet>.ts.net`.
        control_url: String,
        /// Display name to propose (defaults to the hostname).
        #[arg(long)]
        name: Option<String>,
        /// Read the pairing code from one stdin line instead of a hidden prompt.
        #[arg(long)]
        code_stdin: bool,
    },
    /// Show or manage this Machine's control link.
    Connection {
        /// Connection operation.
        #[command(subcommand)]
        action: ConnectionAction,
    },
    /// Remove this Machine's control link (the Machine ID is kept).
    Disconnect,
    /// Restart this Machine's sentinald and wait until it answers again.
    /// Terminals held by a keeper keep running.
    Restart,
    /// Sign in to the control as the owner, so `watch` can pick up Sessions
    /// on your other Machines. Reads the password from the terminal; the
    /// sign-in lasts 24 hours, like a browser's.
    Login {
        /// The control's origin; defaults to the control this Machine is linked to.
        control_url: Option<String>,
    },
    /// Sign out of the control and forget the sign-in here.
    Logout,
    /// Manage this Machine's immutable identity.
    Identity {
        /// Identity operation.
        #[command(subcommand)]
        action: IdentityAction,
    },
    /// Report Commands from ordinary zsh, bash, or fish terminals (COMMANDS capture).
    Hook {
        /// Hook operation.
        #[command(subcommand)]
        action: HookAction,
    },
}

/// `sentinal connection` operations.
#[derive(Debug, Subcommand)]
pub enum ConnectionAction {
    /// Show whether this Machine is connected to a control.
    Status {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
}

/// `sentinal agent-chat` operations.
#[derive(Debug, Subcommand)]
pub enum AgentChatAction {
    /// From Claude Code's SessionStart hook: name its conversation file.
    ///
    /// Reads the hook's JSON on stdin. Prints nothing and exits 0 outside a
    /// Sentinal Session or when the daemon is down.
    Link,
    /// Add the hook to ~/.claude/settings.json, after showing it and asking.
    Setup {
        /// Only print the hook, to add by hand.
        #[arg(long)]
        print: bool,
    },
}

/// `sentinal identity` operations.
#[derive(Debug, Subcommand)]
pub enum IdentityAction {
    /// Replace a corrupt or unwanted Machine ID with a new one.
    Reset {
        /// Skip the confirmation prompt.
        #[arg(long)]
        yes: bool,
    },
}

/// `sentinal auto` operations.
#[derive(Debug, Subcommand)]
pub enum AutoAction {
    /// Add the auto-wrap block to your shell's rc file (off by default).
    On {
        /// Shell to configure; defaults to $SHELL.
        shell: Option<HookShell>,
        /// Edit this rc file instead of the default for the shell.
        #[arg(long, value_name = "PATH")]
        rc: Option<PathBuf>,
    },
    /// Remove exactly the auto-wrap block from your shell's rc file.
    Off {
        /// Shell to configure; defaults to $SHELL.
        shell: Option<HookShell>,
        /// Edit this rc file instead of the default for the shell.
        #[arg(long, value_name = "PATH")]
        rc: Option<PathBuf>,
    },
    /// Show where auto-wrap is configured and whether it applies to this terminal.
    Status {
        /// Shell to inspect; defaults to $SHELL.
        shell: Option<HookShell>,
        /// Inspect this rc file instead of the default for the shell.
        #[arg(long, value_name = "PATH")]
        rc: Option<PathBuf>,
    },
    /// Internal: enter an AUTO_WRAP Session from the rc block, or exit 75.
    #[command(hide = true)]
    Enter {
        /// Shell being started.
        #[arg(long)]
        shell: String,
        /// Executable path of that shell.
        #[arg(long)]
        shell_path: String,
    },
}

/// `sentinal hook` operations.
#[derive(Debug, Subcommand)]
pub enum HookAction {
    /// Print the zsh integration without editing any file.
    Zsh,
    /// Print the bash integration without editing any file.
    Bash,
    /// Print the fish integration without editing any file.
    Fish,
    /// Add the Sentinal block to your shell's rc file (idempotent, with backup).
    Install {
        /// Shell to configure; defaults to $SHELL.
        shell: Option<HookShell>,
        /// Edit this rc file instead of the default for the shell.
        #[arg(long, value_name = "PATH")]
        rc: Option<PathBuf>,
    },
    /// Remove exactly the Sentinal block from your shell's rc file.
    Uninstall {
        /// Shell to configure; defaults to $SHELL.
        shell: Option<HookShell>,
        /// Edit this rc file instead of the default for the shell.
        #[arg(long, value_name = "PATH")]
        rc: Option<PathBuf>,
    },
    /// Internal: report one shell event to sentinald (used by the hook).
    #[command(hide = true)]
    Report {
        /// Event kind.
        kind: ReportKind,
        /// Shell PID.
        #[arg(long)]
        pid: u32,
        /// Shell name or path.
        #[arg(long)]
        shell: String,
        /// Command sequence number.
        #[arg(long, default_value_t = 0)]
        seq: u64,
        /// Command exit status.
        #[arg(long, default_value_t = 0, allow_negative_numbers = true)]
        exit: i32,
        /// Event time as Unix seconds with an optional fraction.
        #[arg(long, default_value = "")]
        at: String,
    },
}

/// `sentinal setup --role`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum SetupRoleArg {
    /// Serve the dashboard and packages for workers.
    Control,
    /// Run Sessions for an existing control.
    Worker,
}

/// `sentinal backup` operations.
#[derive(Debug, Subcommand)]
pub enum BackupAction {
    /// Stop sentinald, archive config and data (0600), and start it again.
    Create {
        /// Archive to write; defaults to ~/sentinal-backups/sentinal-backup-<time>.tar.gz.
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Restore an archive onto a stopped install with no data.
    Restore {
        /// Archive written by `sentinal backup create`.
        archive: PathBuf,
    },
}
