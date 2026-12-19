//! One formatting worker per application. The pending slot always holds the
//! latest request. JS runtimes never leave their owner thread.
use super::{Arc, Duration, Engine, Ordering, Output, Style, Work, invalid, mpsc, transaction};
use std::sync::Mutex;

struct Task {
    work: Work,
    save: bool,
    reply: mpsc::Sender<Result<Output, String>>,
    wake: egui::Context,
}
type Slot = Arc<Mutex<Option<Task>>>;
pub(super) struct Worker {
    slot: Slot,
    signal: mpsc::SyncSender<()>,
}
impl Worker {
    pub(super) fn start() -> Result<Self, String> {
        let slot = Slot::default();
        let inbox = slot.clone();
        let (signal, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("format".into())
            .stack_size(12 * 1024 * 1024)
            .spawn(move || serve(&inbox, &rx))
            .map_err(|e| e.to_string())?;
        Ok(Self { slot, signal })
    }
    pub(super) fn schedule(
        &self,
        work: Work,
        save: bool,
        reply: mpsc::Sender<Result<Output, String>>,
        wake: egui::Context,
    ) -> Result<(), String> {
        *self.slot.lock().map_err(|_| invalid())? = Some(Task {
            work,
            save,
            reply,
            wake,
        });
        match self.signal.try_send(()) {
            Ok(()) | Err(mpsc::TrySendError::Full(())) => Ok(()),
            Err(mpsc::TrySendError::Disconnected(())) => Err(invalid()),
        }
    }
}
struct Last {
    id: u64,
    source: Arc<String>,
    text: String,
    lang: &'static str,
    dialect: &'static str,
    style: Style,
    eol: super::EndOfLine,
}
#[derive(Default)]
pub(super) struct Session {
    pub(super) code: Option<Engine>,
    pub(super) html: Option<Engine>,
    last: Option<Last>,
}
impl Session {
    pub(super) fn run(&mut self, mut task: Work, save: bool) -> Result<Output, String> {
        task.style.resolve(task.path.as_deref(), task.custom);
        if task
            .path
            .as_ref()
            .is_some_and(|p| std::fs::metadata(p).is_ok_and(|m| m.permissions().readonly()))
        {
            return Err(tr!("Read only", "Salt okunur").to_owned());
        }
        let cacheable = task.external.is_none()
            && (save || task.selection.iter().all(|(r, _)| r.is_empty()))
            && task.source.len() <= 262_144;
        if cacheable
            && let Some(last) = &self.last
            && last.id == task.id
            && last.lang == task.lang
            && last.style == task.style
            && last.dialect == task.dialect
            && last.eol == task.eol
            && last.source == task.source
        {
            return Ok(Output {
                text: last.text.clone(),
                selection: transaction::restore(&task.source, &last.text, &task.selection),
            });
        }
        let output = task.run(save, self)?;
        if cacheable && output.text.len() <= 524_288 {
            self.last = Some(Last {
                id: task.id,
                source: task.source,
                text: output.text.clone(),
                lang: task.lang,
                dialect: task.dialect,
                style: task.style,
                eol: task.eol,
            });
        } else {
            self.last = None;
        }
        Ok(output)
    }
}
fn serve(inbox: &Slot, rx: &mpsc::Receiver<()>) {
    let mut session = Session::default();
    loop {
        match rx.recv_timeout(Duration::from_secs(45)) {
            Ok(()) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                session = Session::default();
                if rx.recv().is_err() {
                    break;
                }
            }
        }
        let Some(task) = inbox.lock().ok().and_then(|mut item| item.take()) else {
            continue;
        };
        if task.work.cancel.load(Ordering::Relaxed) {
            continue;
        }
        let result = session.run(task.work, task.save);
        if result.is_err() {
            session = Session::default();
        }
        if task.reply.send(result).is_ok() {
            task.wake.request_repaint();
        }
    }
}
