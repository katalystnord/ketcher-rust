//! Runs Indigo on a thread of its own, so that the window never waits for it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use ketcher_core::model::Struct;
use ketcher_indigo::{Engine, Properties};

use crate::error::{Error, Result};

/// What a finished job is for.
#[derive(Debug, Clone, PartialEq)]
pub enum Purpose {
    /// A file: replaces the document.
    Open,
    /// Pasted or opened text, to be put on the canvas.
    Insert,
    /// The document after a change, as an undoable step.
    Replace {
        rescale: bool,
    },
    /// One of the structures of a PowerPoint file.
    Slide,
    /// What a name stands for, to be looked at.
    Named,
    /// Each molecule as SMILES, to be given a name.
    Smiles,
    /// Text for the Save dialog.
    Preview,
    Check,
    Values,
    /// Properties of macromolecules, as Indigo's JSON.
    MacroValues,
    /// Text for the clipboard, and the structure it stands for.
    Copy(Box<Struct>),
}

pub enum Output {
    Text(String),
    Values(Box<Properties>),
    /// `None` for what has no SMILES.
    Smiles(Vec<Option<String>>),
}

type Work = Box<dyn FnOnce(&Engine) -> Result<Output> + Send>;
type Status = std::result::Result<String, Arc<ketcher_indigo::Error>>;

pub struct Worker {
    /// Monomers for the engine to know from the next job on.
    monomers: Arc<Mutex<Option<String>>>,
    jobs: Option<Sender<(u64, Purpose, Work)>>,
    done: Receiver<(u64, Purpose, Result<Output>)>,
    next: u64,
    waiting: usize,
    version: Receiver<Status>,
    /// The library's version, or why there is none.
    pub status: Option<Status>,
}

impl Worker {
    pub fn new(ctx: &egui::Context) -> Worker {
        let (jobs, inbox) = channel::<(u64, Purpose, Work)>();
        let (outbox, done) = channel();
        let (tell, version) = channel();
        let ctx = ctx.clone();
        let monomers = Arc::new(Mutex::new(None::<String>));
        let news = monomers.clone();
        std::thread::spawn(move || {
            let mut engine = Engine::find().map_err(Arc::new);
            if let Ok(e) = &mut engine {
                e.set_monomers(ketcher_core::monomers::LIBRARY);
            }
            // Nobody listens any more if the window was closed right away.
            let _ = tell.send(engine.as_ref().map(Engine::version).map_err(Arc::clone));
            ctx.request_repaint();
            for (id, purpose, work) in inbox {
                let new = news.lock().ok().and_then(|mut n| n.take());
                if let (Ok(e), Some(ket)) = (&mut engine, new) {
                    e.set_monomers(&ket);
                }
                let result = match &engine {
                    // A job that panics must not take the thread along: the
                    // window would wait forever for this and all later ones.
                    Ok(e) => match catch_unwind(AssertUnwindSafe(|| work(e))) {
                        Ok(done) => done,
                        Err(_) => Err(Error::Broken),
                    },
                    Err(e) => Err(Error::NoEngine(e.clone())),
                };
                if outbox.send((id, purpose, result)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Worker { monomers, jobs: Some(jobs), done, next: 0, waiting: 0, version, status: None }
    }

    pub fn set_monomers(&self, ket: String) {
        if let Ok(mut m) = self.monomers.lock() {
            *m = Some(ket);
        }
    }

    pub fn is_missing(&self) -> bool {
        matches!(self.status, Some(Err(_)))
    }
    pub fn is_busy(&self) -> bool {
        self.waiting > 0
    }

    /// Queue work. Returns its number, by which stale results can be told.
    pub fn run<E: Into<Error>>(
        &mut self,
        purpose: Purpose,
        work: impl FnOnce(&Engine) -> std::result::Result<Output, E> + Send + 'static,
    ) -> u64 {
        self.next += 1;
        let work = |e: &Engine| work(e).map_err(Into::into);
        if let Some(jobs) = &self.jobs
            && jobs.send((self.next, purpose, Box::new(work))).is_ok()
        {
            self.waiting += 1;
        }
        self.next
    }

    pub fn poll(&mut self) -> Option<(u64, Purpose, Result<Output>)> {
        if let Ok(v) = self.version.try_recv() {
            self.status = Some(v);
        }
        let out = self.done.try_recv().ok()?;
        self.waiting -= 1;
        Some(out)
    }
}
