//! Arguments for `sentinal job` (Milestone 4.J, `docs/JOB_QUEUE_DESIGN.md`).

use clap::{Args, Subcommand};
use protocol::JobAnswer;

/// `sentinal job` and what it should do; without an action it lists.
#[derive(Debug, Args)]
pub struct JobArgs {
    /// What to do; lists the Jobs when left out.
    #[command(subcommand)]
    pub action: Option<JobAction>,
    /// Use another Machine's list (its name or ID), after `sentinal login`.
    #[arg(long, global = true, value_name = "NAME")]
    pub machine: Option<String>,
    /// Print the API's `Job` objects as JSON.
    #[arg(long, global = true)]
    pub json: bool,
}

/// What `sentinal job add` puts in the list.
#[derive(Debug, Clone, Args)]
pub struct NewJob {
    /// Name shown in the list; defaults to the command.
    #[arg(short = 'n', long)]
    pub name: Option<String>,
    /// Folder it runs in; defaults to this one. Required with --machine.
    #[arg(long, value_name = "DIR")]
    pub cwd: Option<String>,
    /// GPU memory it needs, in GB.
    #[arg(long, value_name = "GB")]
    pub gpu: Option<f64>,
    /// A file or folder that must exist first (repeatable).
    #[arg(long, value_name = "PATH")]
    pub needs: Vec<String>,
    /// A Job that must be done first (repeatable).
    #[arg(long, value_name = "JOB")]
    pub after: Vec<u64>,
    /// A file that must exist at the end for the Job to count as done.
    #[arg(long, value_name = "PATH")]
    pub proof: Option<String>,
    /// Try it again up to this many times when it fails: a minute later, in a
    /// new Session, and not when it failed within 30 seconds.
    #[arg(long, value_name = "TIMES",
          value_parser = clap::value_parser!(u32).range(1..=i64::from(protocol::job::MAX_JOB_RETRIES)))]
    pub retries: Option<u32>,
    /// Stop it after this long, e.g. 90m, 12h or 2d.
    #[arg(long, value_name = "TIME", value_parser = crate::job_text::parse_span)]
    pub time_limit: Option<i64>,
    /// The command that goes on from its last checkpoint, e.g.
    /// 'python train.py --resume latest'. Without it, only --freeze can pause it.
    #[arg(long, value_name = "COMMAND")]
    pub resume: Option<String>,
    /// The folder it saves checkpoints in; its own folder when left out.
    #[arg(long, value_name = "DIR", requires = "resume")]
    pub checkpoints: Option<String>,
    /// Stop it with TERM and not with Ctrl-C (INT) when it is paused.
    #[arg(long, requires = "resume")]
    pub stop_with_term: bool,
    /// Ask before it is stopped at its limit or paused for you, and say at
    /// once how it ended, also at night.
    #[arg(long, conflicts_with = "retries")]
    pub ask_first: bool,
    /// The command. One quoted argument may be a whole shell line:
    /// `-- 'python eval.py | tee eval.log'`.
    #[arg(last = true, required = true, num_args = 1.., value_name = "COMMAND")]
    pub command: Vec<String>,
}

/// `sentinal job` operations.
#[derive(Debug, Subcommand)]
pub enum JobAction {
    /// List the Jobs: running, waiting in their order, then finished.
    #[command(name = "ls")]
    List {
        /// Every finished Job, not only the latest five.
        #[arg(long)]
        all: bool,
    },
    /// Check a Job and put it at the end of the list. It starts nothing.
    Add(Box<NewJob>),
    /// One Job: its command, checks, times and Session.
    Status {
        /// Job ID.
        id: u64,
    },
    /// Wait until a Job is over: exit 0 when it is done, 1 when it failed, was
    /// cancelled, or is held because Sentinal stopped while starting it.
    Wait {
        /// Job ID.
        id: u64,
    },
    /// Start a waiting Job now, if its checks pass and nothing else runs.
    Start {
        /// Job ID.
        id: u64,
    },
    /// Run several Jobs one after another without asking again. Shows them
    /// first; `--yes` approves them.
    Run {
        /// The Jobs in their order; every ready Job when left out.
        ids: Vec<u64>,
        /// Start nothing more after this many hours.
        #[arg(long, value_name = "HOURS", default_value_t = 12,
              value_parser = clap::value_parser!(u32).range(1..=168))]
        hours: u32,
        /// Approve them.
        #[arg(long)]
        yes: bool,
    },
    /// Start nothing more from the approved list. A running Job goes on.
    End,
    /// Tell the queue to start nothing (`on`) until you turn it `off`.
    HandsOff {
        /// `on` or `off`.
        switch: Switch,
    },
    /// Pause a running Job. It stops after its next checkpoint and goes on from
    /// it later; its costs are in `sentinal job status`.
    #[command(group(clap::ArgGroup::new("how").args(["now", "freeze"])))]
    Pause {
        /// Job ID.
        id: u64,
        /// Stop it now. Work since its last checkpoint is lost.
        #[arg(long)]
        now: bool,
        /// Hold its processes still. They keep their memory, also the GPU's.
        #[arg(long)]
        freeze: bool,
    },
    /// Let a paused Job go on.
    Resume {
        /// Job ID.
        id: u64,
    },
    /// Answer the question a Job has open.
    Answer {
        /// Job ID, or `model` for the question about your model.
        about: Asked,
        /// The answer; `sentinal job status` shows which ones there are.
        answer: Answer,
    },
    /// "I'm using this": the queue starts nothing, a Job on the GPU is paused,
    /// and your model starts. Choose the model on the Jobs page.
    Take,
    /// "I'm done": your model ends, the paused Job and the queue go on.
    GiveBack,
    /// See or change when this Machine writes to your phone or browser about
    /// its Jobs.
    Messages(crate::job_messages::MessageTimes),
    /// Take a held Job as it is now, e.g. after its code changed. Starts nothing.
    Accept {
        /// Job ID.
        id: u64,
    },
    /// Move a waiting Job before another one, or to the end.
    #[command(group(clap::ArgGroup::new("place").required(true).args(["before", "last"])))]
    Move {
        /// Job ID.
        id: u64,
        /// The waiting Job it goes before.
        #[arg(long, value_name = "JOB")]
        before: Option<u64>,
        /// To the end of the list.
        #[arg(long)]
        last: bool,
    },
    /// Check every waiting Job again.
    Check,
    /// Cancel a Job; one that runs is stopped.
    Cancel {
        /// Job ID.
        id: u64,
    },
    /// Take a finished Job off the list. Its Session stays.
    #[command(name = "rm")]
    Remove {
        /// Job ID.
        id: u64,
    },
}

/// What an answer is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// A Job.
    Job(u64),
    /// The owner's model.
    Model,
}

impl std::str::FromStr for Asked {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == "model" {
            return Ok(Asked::Model);
        }
        text.parse()
            .map(Asked::Job)
            .map_err(|_| "give a Job ID, or `model`")
    }
}

/// An answer to a Job's question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Answer {
    /// Wait longer.
    Wait,
    /// Stop it now, to go on later from its last checkpoint.
    StopNow,
    /// Hold it still; it keeps its memory.
    Freeze,
    /// End it with force. A file it is writing may be damaged.
    End,
    /// Do not pause it.
    KeepRunning,
}

impl Answer {
    pub(crate) const fn wire(self) -> JobAnswer {
        match self {
            Answer::Wait => JobAnswer::Wait,
            Answer::StopNow => JobAnswer::StopNow,
            Answer::Freeze => JobAnswer::Freeze,
            Answer::End => JobAnswer::End,
            Answer::KeepRunning => JobAnswer::KeepRunning,
        }
    }

    pub(crate) const fn of(answer: JobAnswer) -> Self {
        match answer {
            JobAnswer::Wait => Answer::Wait,
            JobAnswer::StopNow => Answer::StopNow,
            JobAnswer::Freeze => Answer::Freeze,
            JobAnswer::End => Answer::End,
            JobAnswer::KeepRunning => Answer::KeepRunning,
        }
    }

    /// As it is typed.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Answer::Wait => "wait",
            Answer::StopNow => "stop-now",
            Answer::Freeze => "freeze",
            Answer::End => "end",
            Answer::KeepRunning => "keep-running",
        }
    }
}

/// On or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Switch {
    /// The queue starts nothing.
    On,
    /// The approved list goes on.
    Off,
}

impl JobAction {
    /// Whether it changes the list, which only the owner may do.
    pub const fn changes(&self) -> bool {
        match self {
            JobAction::List { .. } | JobAction::Status { .. } | JobAction::Wait { .. } => false,
            JobAction::Messages(times) => times.any(),
            _ => true,
        }
    }
}
