// Hearing of what any program saves, told by the system when the file changes.

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::{Change, Error, Result, Things};

#[derive(PartialEq)]
enum Wake {
    Look,
    Stop,
}

/// Keeps a `watch` going.
pub struct Watch {
    _watcher: RecommendedWatcher,
    wake: Sender<Wake>,
    teller: Option<JoinHandle<()>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.wake.send(Wake::Stop);
        if let Some(teller) = self.teller.take() {
            let _ = teller.join();
        }
    }
}

/// Calls `on` with every change saved after `since`, by any program, in order.
/// Stops when the Watch is dropped.
pub fn watch(
    file: &Path,
    since: u64,
    on: impl FnMut(Vec<Change>) + Send + 'static,
) -> Result<Watch> {
    let things = Things::open(file)?;
    let name = file.file_name().unwrap_or_default();
    let name = name.to_string_lossy().into_owned();
    let folder = match file.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };

    let (wake, woken) = mpsc::channel();
    let changed = wake.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        let ours = match event {
            // Reading is left out, or looking would wake the one that looks.
            Ok(event) if event.kind.is_access() => false,
            // An event without a path may hide a change, so it counts, as an error does.
            Ok(event) => {
                event.paths.is_empty()
                    || event.paths.iter().any(|path| {
                        path.file_name()
                            .is_some_and(|file| file.to_string_lossy().starts_with(&name))
                    })
            }
            Err(_) => true,
        };
        if ours {
            let _ = changed.send(Wake::Look);
        }
    })?;
    watcher.watch(folder, RecursiveMode::NonRecursive)?;

    // What was saved before the watching began.
    let _ = wake.send(Wake::Look);
    let again = wake.clone();
    let teller = thread::spawn(move || tell(things, &woken, &again, since, on));
    Ok(Watch {
        _watcher: watcher,
        wake,
        teller: Some(teller),
    })
}

fn tell(
    mut things: Things,
    woken: &Receiver<Wake>,
    again: &Sender<Wake>,
    mut since: u64,
    mut on: impl FnMut(Vec<Change>),
) {
    while let Ok(first) = woken.recv() {
        // One look answers all that has piled up.
        if first == Wake::Stop || woken.try_iter().any(|wake| wake == Wake::Stop) {
            break;
        }
        // The file can change before the save in it can be seen; a turn waits that out.
        match things.settled(|things| things.changes_since(since)) {
            Ok(changes) => {
                if let Some(last) = changes.last() {
                    since = last.number;
                    on(changes);
                }
            }
            Err(Error::Busy) => {
                let _ = again.send(Wake::Look);
            }
            // Nothing is skipped: the next change in the file looks from the same place.
            Err(_) => {}
        }
    }
}
