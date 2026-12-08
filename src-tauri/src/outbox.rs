//! Messages the app sends into a terminal session for the user: reviews and replies in a
//! comment's thread. The app types for the user only when that can't mix with what the
//! user is doing: the agent has started, no turn is running, and nothing the user typed
//! is still unsent. Otherwise the message waits, and the user can have it put in the
//! input box to send themselves. See the design doc, "How a review is sent into the
//! terminal". This module is the decision logic; `commands` does the writing.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use crate::attention;
use crate::error::{AppError, AppResult};
use crate::reviews::message_ref;
use crate::sessions::{AppEvent, Emitter};
use crate::store::Store;
use crate::terminal::TerminalWriter;

/// How long a pasted and submitted message may take to show up as the user's prompt
/// before the send counts as failed.
pub const CONFIRM_TIMEOUT: Duration = Duration::from_secs(8);

/// Between pasting a message and pressing Enter, so the paste has landed.
pub const PASTE_SETTLE: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outgoing {
    pub id: String,
    /// `review` or `reply`, for the user.
    pub kind: &'static str,
    #[serde(skip)]
    pub text: String,
}

/// Why the first waiting message hasn't gone, for the user.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Hold {
    /// The agent hasn't started (or is showing its trust dialog).
    Starting,
    /// A turn is running.
    Busy,
    /// The user has typed something they haven't sent.
    Typing,
    /// A message was just sent and hasn't shown up yet.
    Sending,
}

/// One session's outgoing messages and what the app knows about its input box.
#[derive(Default)]
pub struct Outbox {
    ready: bool,
    busy: bool,
    dirty: bool,
    queue: VecDeque<Outgoing>,
    in_flight: Option<(Outgoing, Instant)>,
}

impl Outbox {
    pub fn push(&mut self, message: Outgoing) {
        self.queue.push_back(message);
    }

    /// The agent's state, from its hooks: started, and whether a turn is running.
    pub fn set_agent(&mut self, ready: bool, busy: bool) {
        self.ready = ready;
        self.busy = busy;
    }

    /// The user's keystrokes on their way to the terminal.
    pub fn on_input(&mut self, data: &str) {
        match classify(data) {
            Input::Text => self.dirty = true,
            Input::Submit => self.dirty = false,
            // Ctrl+C empties the input when no turn is running (and interrupts one when
            // it is, which may leave text behind).
            Input::Clear if !self.busy => self.dirty = false,
            Input::Clear | Input::Other => {}
        }
    }

    /// A prompt was submitted (the user's or one of ours). Returns ours if this is it.
    pub fn on_prompt(&mut self, prompt: &str) -> Option<Outgoing> {
        self.dirty = false;
        let ours = self
            .in_flight
            .as_ref()
            .is_some_and(|(m, _)| message_ref(&m.text) == message_ref(prompt));
        if ours { self.in_flight.take().map(|(m, _)| m) } else { None }
    }

    /// The next message to send now, if it can go. It's in flight until [`Self::on_prompt`]
    /// confirms it or [`Self::overdue`] gives up on it.
    pub fn take_next(&mut self, now: Instant) -> Option<Outgoing> {
        if self.hold().is_some() {
            return None;
        }
        let next = self.queue.pop_front()?;
        self.in_flight = Some((next.clone(), now));
        Some(next)
    }

    /// Why the first waiting message can't go now (None if it can or none waits).
    pub fn hold(&self) -> Option<Hold> {
        if self.in_flight.is_some() {
            Some(Hold::Sending)
        } else if self.queue.is_empty() {
            None
        } else if !self.ready {
            Some(Hold::Starting)
        } else if self.busy {
            Some(Hold::Busy)
        } else if self.dirty {
            Some(Hold::Typing)
        } else {
            None
        }
    }

    /// Puts the message in flight back at the front of the queue, if the agent or the
    /// input changed before it was pasted. Returns whether one was put back.
    pub fn requeue_if_held(&mut self) -> bool {
        let clear = self.ready && !self.busy && !self.dirty;
        if clear {
            return false;
        }
        match self.in_flight.take() {
            Some((m, _)) => {
                self.queue.push_front(m);
                true
            }
            None => false,
        }
    }

    /// The user's typing reached the input between pasting and Enter: pressing Enter
    /// would send their text with it.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// The message in flight, if its prompt hasn't shown up in time; it's dropped.
    pub fn overdue(&mut self, now: Instant) -> Option<Outgoing> {
        let late = self
            .in_flight
            .as_ref()
            .is_some_and(|(_, at)| now.duration_since(*at) >= CONFIRM_TIMEOUT);
        if late { self.in_flight.take().map(|(m, _)| m) } else { None }
    }

    /// Takes a message off the queue (or out of flight) for the user to send themselves.
    pub fn take(&mut self, id: &str) -> Option<Outgoing> {
        if self.in_flight.as_ref().is_some_and(|(m, _)| m.id == id) {
            return self.in_flight.take().map(|(m, _)| m);
        }
        let at = self.queue.iter().position(|m| m.id == id)?;
        self.queue.remove(at)
    }

    /// Messages not yet confirmed, oldest first.
    pub fn waiting(&self) -> Vec<Outgoing> {
        self.in_flight.iter().map(|(m, _)| m.clone()).chain(self.queue.iter().cloned()).collect()
    }
}

#[derive(Debug, PartialEq)]
enum Input {
    /// Puts text in the input box: typing, a paste, history recall (up/down).
    Text,
    /// Enter.
    Submit,
    /// Ctrl+C.
    Clear,
    /// Moves the cursor or reports something (focus, mouse, the terminal's replies).
    Other,
}

/// What a chunk of input from the terminal does to the input box. Unknown escape
/// sequences count as harmless; anything else that isn't Enter counts as text, so the
/// app errs towards waiting.
fn classify(data: &str) -> Input {
    const UP_DOWN: &[&str] = &["\x1b[A", "\x1b[B", "\x1bOA", "\x1bOB"];
    if data.starts_with("\x1b[200~") || UP_DOWN.contains(&data) {
        Input::Text
    } else if data.starts_with('\x1b') {
        Input::Other
    } else if data == "\x03" {
        Input::Clear
    } else if data.ends_with('\r') {
        // Enter, perhaps after text typed in the same chunk.
        Input::Submit
    } else {
        Input::Text
    }
}

/// The bytes that paste `text` into the terminal as one bracketed paste (no Enter).
/// Line breaks become carriage returns, as a terminal sends them, and the paste's end
/// marker is taken out of the text so it can't end the paste early.
pub fn paste_bytes(text: &str) -> Vec<u8> {
    let body = text
        .replace("\x1b[201~", "")
        .replace("\r\n", "\r")
        .replace('\n', "\r");
    let body = body.trim_end_matches('\r');
    format!("\x1b[200~{body}\x1b[201~").into_bytes()
}

/// Every session's outbox, and the writing: pastes a message when its outbox lets it
/// go, presses Enter once the paste has landed, and reports a send that never shows up
/// as an attention item. Outboxes outlive the terminal, so a message waiting when the
/// agent exits goes when it's started again.
#[derive(Clone)]
pub struct Courier {
    boxes: Arc<Mutex<HashMap<String, Outbox>>>,
    writer: TerminalWriter,
    store: Arc<Mutex<Store>>,
    emit: Emitter,
}

impl Courier {
    pub fn new(store: Arc<Mutex<Store>>, writer: TerminalWriter, emit: Emitter) -> Courier {
        Courier { boxes: Arc::default(), writer, store, emit }
    }

    pub fn push(&self, session_id: &str, message: Outgoing) {
        self.with(session_id, |o| o.push(message));
        self.pump(session_id);
    }

    /// The agent's state changed (from its hooks).
    pub fn set_agent(&self, session_id: &str, ready: bool, busy: bool) {
        self.with(session_id, |o| o.set_agent(ready, busy));
        self.pump(session_id);
    }

    pub fn on_input(&self, session_id: &str, data: &str) {
        self.with(session_id, |o| o.on_input(data));
        self.pump(session_id);
    }

    /// A prompt was submitted in the terminal.
    pub fn on_prompt(&self, session_id: &str, prompt: &str) {
        self.with(session_id, |o| o.on_prompt(prompt));
        self.report(session_id);
    }

    /// Puts a waiting message in the input box for the user to send (no Enter).
    pub fn put_in_input(&self, session_id: &str, id: &str) -> AppResult<()> {
        let message = self
            .with(session_id, |o| o.take(id))
            .flatten()
            .ok_or_else(|| AppError::Invalid("that message isn't waiting any more".into()))?;
        let written = self.writer.write(session_id, &paste_bytes(&message.text));
        if written.is_err() {
            self.with(session_id, |o| o.push(message));
        }
        self.report(session_id);
        written
    }

    pub fn waiting(&self, session_id: &str) -> Value {
        self.with(session_id, |o| state(o)).unwrap_or(Value::Null)
    }

    /// Sends the next message if it can go now.
    fn pump(&self, session_id: &str) {
        let next = self.with(session_id, |o| o.take_next(Instant::now())).flatten();
        self.report(session_id);
        let Some(message) = next else { return };
        let this = self.clone();
        let id = session_id.to_string();
        std::thread::spawn(move || this.deliver(&id, message));
    }

    fn deliver(&self, session_id: &str, message: Outgoing) {
        // Lets a just-started agent draw its input box, and the user's keys arrive.
        std::thread::sleep(PASTE_SETTLE);
        if self.with(session_id, |o| o.requeue_if_held()).unwrap_or(true) {
            return self.report(session_id);
        }
        let pasted = self.writer.write(session_id, &paste_bytes(&message.text));
        std::thread::sleep(PASTE_SETTLE);
        // Keys the user pressed meanwhile are in the input with the paste: Enter would
        // send them too.
        let typed = self.with(session_id, |o| o.is_dirty()).unwrap_or(true);
        let problem = match pasted {
            Err(e) => Some(format!("The {} couldn't be sent to the terminal: {e}", message.kind)),
            Ok(()) if typed => Some(format!(
                "The {} is in the terminal's input box with what you typed. Send it from there.",
                message.kind
            )),
            Ok(()) => self.writer.write(session_id, b"\r").err().map(|e| {
                format!("The {} is in the terminal's input box but couldn't be sent: {e}", message.kind)
            }),
        };
        if let Some(problem) = problem {
            self.with(session_id, |o| o.take(&message.id));
            return self.fail(session_id, &problem);
        }
        std::thread::sleep(CONFIRM_TIMEOUT);
        if self.with(session_id, |o| o.overdue(Instant::now())).flatten().is_some() {
            self.fail(
                session_id,
                &format!(
                    "The {} was pasted into the terminal but didn't send. Check its input box.",
                    message.kind
                ),
            );
        }
        self.pump(session_id);
    }

    fn fail(&self, session_id: &str, summary: &str) {
        let items = self
            .store
            .lock()
            .map_err(|_| AppError::Invalid("store unavailable".into()))
            .and_then(|s| attention::error(&s, session_id, summary));
        match items {
            Ok(items) => {
                for item in items {
                    (self.emit)(AppEvent {
                        name: "attention-changed",
                        payload: json!({ "item": item, "sessionId": session_id }),
                    });
                }
            }
            Err(e) => eprintln!("[session {session_id}] {summary} (not saved: {e})"),
        }
        self.report(session_id);
    }

    /// Tells the frontend what's waiting (`terminal-outbox`).
    fn report(&self, session_id: &str) {
        let payload = self.waiting(session_id);
        (self.emit)(AppEvent {
            name: "terminal-outbox",
            payload: json!({ "sessionId": session_id, "outbox": payload }),
        });
    }

    fn with<T>(&self, session_id: &str, f: impl FnOnce(&mut Outbox) -> T) -> Option<T> {
        let mut boxes = self.boxes.lock().ok()?;
        Some(f(boxes.entry(session_id.to_string()).or_default()))
    }
}

fn state(o: &Outbox) -> Value {
    json!({ "waiting": o.waiting(), "hold": o.hold() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(id: &str, text: &str) -> Outgoing {
        Outgoing { id: id.into(), kind: "review", text: text.into() }
    }

    #[test]
    fn a_message_goes_only_when_the_agent_is_ready_idle_and_the_input_clean() {
        let now = Instant::now();
        let mut o = Outbox::default();
        assert_eq!(o.hold(), None, "nothing waits");
        o.push(msg("r1", "review one\n"));
        assert_eq!(o.hold(), Some(Hold::Starting));
        assert!(o.take_next(now).is_none());

        o.set_agent(true, true);
        assert_eq!(o.hold(), Some(Hold::Busy));
        o.set_agent(true, false);
        o.on_input("h");
        assert_eq!(o.hold(), Some(Hold::Typing));
        o.on_input("\r");
        assert_eq!(o.hold(), None);

        let sent = o.take_next(now).unwrap();
        assert_eq!(sent.id, "r1");
        assert_eq!(o.hold(), Some(Hold::Sending));
        assert_eq!(o.waiting(), std::slice::from_ref(&sent));
        // The terminal reports the paste without its wrapper's line break.
        assert!(o.on_prompt("someone else's").is_none());
        assert_eq!(o.on_prompt("review one"), Some(sent));
        assert!(o.waiting().is_empty());
    }

    #[test]
    fn keystrokes_are_sorted_into_text_submit_and_harmless() {
        for text in ["a", "hello", "\x7f", "\x1b[200~pasted\x1b[201~", "\x1b[A", "\x1bOB"] {
            assert_eq!(classify(text), Input::Text, "{text:?}");
        }
        for other in ["\x1b[C", "\x1b[D", "\x1b[I", "\x1b[O", "\x1b", "\x1b[<0;10;5M", "\x1b]11;rgb:0/0/0\x1b\\"] {
            assert_eq!(classify(other), Input::Other, "{other:?}");
        }
        assert_eq!(classify("\r"), Input::Submit);
        assert_eq!(classify("ok\r"), Input::Submit);
        assert_eq!(classify("\x03"), Input::Clear);
    }

    #[test]
    fn ctrl_c_clears_the_input_only_between_turns() {
        let mut o = Outbox::default();
        o.set_agent(true, true);
        o.on_input("x");
        o.on_input("\x03");
        assert!(o.is_dirty(), "it interrupted a turn instead");
        o.set_agent(true, false);
        o.on_input("\x03");
        assert!(!o.is_dirty());
    }

    #[test]
    fn an_unconfirmed_send_is_given_up_after_a_while() {
        let start = Instant::now();
        let mut o = Outbox::default();
        o.set_agent(true, false);
        o.push(msg("r1", "a"));
        o.push(msg("r2", "b"));
        o.take_next(start).unwrap();
        assert!(o.take_next(start).is_none(), "one at a time");
        assert!(o.overdue(start + Duration::from_secs(1)).is_none());
        assert_eq!(o.overdue(start + CONFIRM_TIMEOUT).map(|m| m.id), Some("r1".into()));
        assert_eq!(o.take_next(start + CONFIRM_TIMEOUT).map(|m| m.id), Some("r2".into()));
    }

    #[test]
    fn a_message_goes_back_if_things_changed_before_it_was_pasted() {
        let now = Instant::now();
        let mut o = Outbox::default();
        o.set_agent(true, false);
        o.push(msg("r1", "a"));
        o.take_next(now).unwrap();
        assert!(!o.requeue_if_held(), "still clear");
        o.on_input("x");
        assert!(o.requeue_if_held());
        assert_eq!(o.hold(), Some(Hold::Typing));
        assert_eq!(o.waiting().len(), 1);
    }

    #[test]
    fn the_user_can_take_a_waiting_message() {
        let mut o = Outbox::default();
        o.push(msg("r1", "a"));
        o.push(msg("r2", "b"));
        assert_eq!(o.take("r2").map(|m| m.id), Some("r2".into()));
        assert!(o.take("r2").is_none());
        assert_eq!(o.waiting().len(), 1);
    }

    #[test]
    fn a_paste_is_one_bracketed_block_with_terminal_line_breaks() {
        let bytes = paste_bytes("line 1\nline 2\r\nend \x1b[201~marker\n");
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            "\x1b[200~line 1\rline 2\rend marker\x1b[201~"
        );
    }
}
