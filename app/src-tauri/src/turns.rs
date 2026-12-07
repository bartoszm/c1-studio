//! Turns to make large previews, waited for without holding a thread.
//!
//! The image protocol answers on the blocking pool. A preview that has to be made takes a
//! turn here first, waiting as a future: a book asking for a hundred previews then holds
//! [`c1index::previews::MAKERS`] threads, not a hundred parked on the previews' gate. The
//! viewer's photo (`/large/`) is urgent: it goes before every book preview still waiting.
//!
//! A request the window gave up on cannot be dropped from the queue: Tauri's protocol
//! responder does not say when its request goes. A turn whose waiter went is passed on.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use tokio::sync::oneshot;

pub struct Turns {
    state: Mutex<State>,
}

struct State {
    free: usize,
    urgent: VecDeque<oneshot::Sender<Turn>>,
    rest: VecDeque<oneshot::Sender<Turn>>,
}

/// A turn taken: given back (to the next waiting, the urgent first) when dropped.
pub struct Turn {
    turns: Option<Arc<Turns>>,
}

impl Turns {
    /// `n` turns at once.
    pub fn new(n: usize) -> Arc<Self> {
        Arc::new(Self { state: Mutex::new(State { free: n, urgent: VecDeque::new(), rest: VecDeque::new() }) })
    }

    /// Waits for a turn; `urgent` ones before the others still waiting.
    pub async fn take(self: &Arc<Self>, urgent: bool) -> Turn {
        let rx = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.free > 0 {
                state.free -= 1;
                return Turn { turns: Some(self.clone()) };
            }
            let (tx, rx) = oneshot::channel();
            if urgent {
                state.urgent.push_back(tx)
            } else {
                state.rest.push_back(tx)
            }
            rx
        };
        // The sender is only dropped by handing the turn over.
        rx.await.unwrap_or(Turn { turns: None })
    }

    fn give_back(self: &Arc<Self>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let Some(next) = state.urgent.pop_front().or_else(|| state.rest.pop_front()) else {
                state.free += 1;
                return;
            };
            match next.send(Turn { turns: Some(self.clone()) }) {
                Ok(()) => return,
                // Its waiter went: the turn is not given back from here (the lock is held), but
                // passed to the next.
                Err(mut turn) => turn.turns = None,
            }
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(turns) = self.turns.take() {
            turns.give_back();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn free(turns: &Turns) -> usize {
        turns.state.lock().unwrap().free
    }

    fn waiting(turns: &Turns) -> usize {
        let state = turns.state.lock().unwrap();
        state.urgent.len() + state.rest.len()
    }

    #[test]
    fn waiting_is_in_order_the_urgent_first_and_a_turn_is_never_lost() {
        tauri::async_runtime::block_on(async {
            let turns = Turns::new(1);
            let held = turns.take(false).await;
            let order = Arc::new(Mutex::new(Vec::new()));
            let mut tasks = Vec::new();
            for (name, urgent) in [("book 1", false), ("book 2", false), ("viewer", true)] {
                let (mine, order) = (turns.clone(), order.clone());
                tasks.push(tauri::async_runtime::spawn(async move {
                    let _turn = mine.take(urgent).await;
                    order.lock().unwrap().push(name);
                }));
                while waiting(&turns) < tasks.len() {
                    tokio::task::yield_now().await;
                }
            }
            // A waiter that went: its turn passes on.
            let gone = tauri::async_runtime::spawn({
                let turns = turns.clone();
                async move { turns.take(false).await }
            });
            while waiting(&turns) < 4 {
                tokio::task::yield_now().await;
            }
            gone.abort();
            let _ = gone.await;
            drop(held);
            for w in tasks {
                w.await.unwrap();
            }
            assert_eq!(*order.lock().unwrap(), ["viewer", "book 1", "book 2"]);
            assert_eq!(free(&turns), 1, "every turn back");
        });
    }
}
