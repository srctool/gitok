use super::*;
use crate::i18n::signature as text;
use gitok_core::{Signature, SignatureProblem};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(in crate::app) struct Signatures {
    entries: HashMap<PathBuf, HashMap<String, Check>>,
}
enum Check {
    Running,
    Completed(Signature, Instant),
}

impl Gitok {
    pub(in crate::app) fn verify_signature(&mut self, oid: &str, cx: &mut Context<Self>) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let oid = oid.to_owned();
        let entries = self.signatures.entries.entry(repo.clone()).or_default();
        if matches!(entries.get(&oid), Some(Check::Running)) {
            return;
        }
        entries.retain(|_, state| match state {
            Check::Running => true,
            Check::Completed(_, time) => time.elapsed() < Duration::from_secs(300),
        });
        entries.insert(oid.clone(), Check::Running);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let path = repo.clone();
            let id = oid.clone();
            let result = cx
                .background_spawn(async move {
                    gitok_core::verify_signature(&path, &id)
                        .unwrap_or(Signature::Unverified(SignatureProblem::Other))
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.signatures
                    .entries
                    .entry(repo)
                    .or_default()
                    .insert(oid, Check::Completed(result, Instant::now()));
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn signature_label(&self, oid: &str, detail: bool) -> Option<&'static str> {
        match self
            .signatures
            .entries
            .get(self.navigation.repo()?)?
            .get(oid)?
        {
            Check::Running => Some(text::CHECKING),
            Check::Completed(result, time) if time.elapsed() < Duration::from_secs(300) => {
                Some(text::label(*result, detail))
            }
            _ => None,
        }
    }
}
