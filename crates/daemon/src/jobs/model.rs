//! The owner's model (J4): started when the Machine is theirs, ended when they
//! are done.

use super::{
    checks,
    host::Model,
    pause::{question_id, END_MS},
    JobError, Jobs, Stop,
};
use crate::session_manager::CreateSession;
use protocol::{
    JobAnswer, JobQuestion, JobQuestionKind, MachineUse, MachineUseSettings, SessionOrigin,
    Timestamp,
};

/// The model has finished its request when the GPU does nothing for this long.
const IDLE_MS: i64 = 10_000;
/// It is told to stop after this long, busy or not.
const LINGER_MS: i64 = 60_000;

impl Jobs {
    pub(super) async fn start_model(
        &self,
        in_use: &mut MachineUse,
        settings: &MachineUseSettings,
        gpu: Option<u32>,
        now: Timestamp,
    ) -> Result<(), JobError> {
        let failed = |why: String| format!("Your model was not started: {why}");
        let made = (self.host.model)(settings).and_then(|model| {
            let argv = checks::argv(&model.command, &self.host.shell, gpu)?;
            Ok((model, argv))
        });
        let (Model { name, cwd, .. }, command) = match made {
            Ok(made) => made,
            Err(why) => {
                in_use.notes.push(failed(why));
                return Ok(());
            }
        };
        in_use.model_started_at = Some(now);
        // Written first: a stop in between must not start it twice.
        self.store.set_machine_use(Some(in_use))?;
        let started = self
            .sessions
            .create(CreateSession {
                shell: Some(self.host.shell.clone()),
                cwd: Some(checks::expand(
                    cwd.as_deref().unwrap_or("~"),
                    &self.host.home,
                )),
                cols: 120,
                rows: 40,
                origin: SessionOrigin::Watch,
                title: Some(name),
                command: Some(command),
                env: None,
                sandbox: false,
            })
            .await;
        match started {
            Ok(session) => in_use.model = Some(session.id),
            Err(error) => {
                in_use.model_started_at = None;
                in_use.notes.push(failed(error.to_string()));
            }
        }
        self.record_list("MODEL_STARTED", None, None);
        Ok(())
    }

    /// Let the model finish its request, then tell it to stop, as Ctrl-C does.
    pub(super) fn end_model(
        &self,
        in_use: &mut MachineUse,
        now: Timestamp,
    ) -> Result<(), JobError> {
        let Some(told) = in_use.signalled_at else {
            if (self.host.gpu_busy)() == Some(true) {
                in_use.idle_since = None;
            } else {
                in_use.idle_since.get_or_insert(now);
            }
            let idle = in_use.idle_since.is_some_and(|at| now.0 - at.0 >= IDLE_MS);
            if !idle && now.0 - in_use.since.0 < LINGER_MS {
                in_use
                    .notes
                    .push("Your model may finish its request.".into());
                return Ok(());
            }
            in_use.signalled_at = Some(now);
            // Written first; after a restart it counts as sent.
            self.store.set_machine_use(Some(in_use))?;
            self.record_list("MODEL_STOPS", None, None);
            return self.signal_model(in_use, Stop::Ask);
        };
        in_use.notes.push("Your model is ending.".into());
        let waits = in_use.wait_until.is_some_and(|until| now < until);
        if now.0 - told.0 >= END_MS && !waits && in_use.question.is_none() {
            in_use.question = Some(JobQuestion {
                id: question_id(now),
                kind: JobQuestionKind::DoesNotStop,
                text: vec!["Your model was told to stop and still runs.".into()],
                answers: vec![JobAnswer::Wait, JobAnswer::End],
            });
        }
        Ok(())
    }

    /// Whether the model or anything it started still runs.
    pub(super) fn model_runs(&self, in_use: &MachineUse) -> Result<bool, JobError> {
        let Some(id) = in_use.model else {
            return Ok(false);
        };
        let Some(session) = self.stored_session(id)? else {
            return Ok(false);
        };
        Ok(!session.state.is_finished() || !(self.host.leftovers)(id, session.pid).is_empty())
    }

    pub(super) fn signal_model(&self, in_use: &MachineUse, how: Stop) -> Result<(), JobError> {
        if let Some(id) = in_use.model {
            if let Some(session) = self.stored_session(id)? {
                (self.host.signal)(id, session.pid, !session.state.is_finished(), how);
            }
        }
        Ok(())
    }
}
