//! What a signed-in browser may see of the local model, and ask of it.

use super::{catalog, Question, Thinking, ThinkingError};
use crate::audit::InputSource;
use protocol::{ClientRequest, LocalModel, ModelChoice, ModelFile, ThinkSettings};
use std::path::Path;

impl Thinking {
    /// Do what a signed-in browser asks, and say how things are afterwards.
    pub fn answer(
        &self,
        request: ClientRequest,
        by: &InputSource,
    ) -> Result<LocalModel, ThinkingError> {
        match request {
            ClientRequest::SetLocalModel { choice } => {
                self.choose(choice, by)?;
            }
            ClientRequest::TryLocalModel {
                id,
                command,
                exit_code,
                lines,
            } => self.try_it(
                id,
                Question {
                    command,
                    exit_code,
                    lines,
                },
            )?,
            ClientRequest::TestLocalModel { run } => self.test(run)?,
            _ => {}
        }
        self.local_model().ok_or(ThinkingError::Lock)
    }

    /// Everything a browser may see. The first call reads whole model files.
    pub fn local_model(&self) -> Option<LocalModel> {
        let (settings, running, waiting, problem, tries, test, results) = {
            let state = self.lock()?;
            (
                state.settings.clone(),
                state.program.is_some(),
                u32::try_from(state.waiting.len()).unwrap_or(u32::MAX),
                state.problem.clone(),
                state.tries.list(),
                state
                    .test
                    .as_ref()
                    .map(super::full_test::FullTest::progress),
                state.results.clone(),
            )
        };
        let in_use = settings.as_ref().map(|settings| Path::new(&settings.model));
        let files = self.catalog.models(in_use);
        Some(LocalModel {
            on: settings.is_some(),
            model: files
                .iter()
                .find(|(path, _)| Some(path.as_path()) == in_use)
                .map(|(_, file)| file.id.clone()),
            engine: settings
                .as_ref()
                .map(|settings| catalog::engine_of(&settings.server)),
            running,
            waiting,
            problem,
            // The same file in two places is one choice.
            models: files.into_iter().fold(Vec::new(), |mut list, (_, file)| {
                if !list.iter().any(|known: &ModelFile| known.id == file.id) {
                    list.push(file);
                }
                list
            }),
            engines: self
                .catalog
                .engines()
                .into_iter()
                .map(|(engine, _)| engine)
                .collect(),
            tries,
            test,
            results,
        })
    }

    /// Turn on what the owner picked in a browser, or turn it off. Only files
    /// and programs found on this Machine can be picked.
    fn choose(&self, choice: Option<ModelChoice>, by: &InputSource) -> Result<(), ThinkingError> {
        let Some(choice) = choice else {
            return self.set_by(None, Some(by)).map(|_| ());
        };
        let in_use = self.lock().ok_or(ThinkingError::Lock)?.settings.clone();
        let model = self
            .catalog
            .models(in_use.as_ref().map(|settings| Path::new(&settings.model)))
            .into_iter()
            .find(|(_, file)| file.id == choice.model)
            .ok_or_else(|| ThinkingError::Refused("this model is not on this Machine".into()))?;
        let server = self
            .catalog
            .engines()
            .into_iter()
            .find(|(engine, _)| *engine == choice.engine)
            .ok_or_else(|| ThinkingError::Refused("this engine is not on this Machine".into()))?;
        let settings = ThinkSettings {
            model: model.0.to_string_lossy().into_owned(),
            server: server.1.to_string_lossy().into_owned(),
        };
        self.set_by(Some(settings), Some(by)).map(|_| ())
    }

    /// Ask the model a test question; its answer shows up in [`Self::local_model`].
    pub fn try_it(&self, id: u64, question: Question) -> Result<(), ThinkingError> {
        let mut state = self.lock().ok_or(ThinkingError::Lock)?;
        if state.settings.is_none() {
            return Err(ThinkingError::Refused(
                "turn the local model on first".into(),
            ));
        }
        state.tries.add(id, question)?;
        drop(state);
        self.changed.notify_one();
        Ok(())
    }
}
