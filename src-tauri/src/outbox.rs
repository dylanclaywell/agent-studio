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
    /// The terminal is in another session's conversation.
    Blocked,
}

/// One session's outgoing messages and what the app knows about its input box.
#[derive(Default)]
pub struct Outbox {
    ready: bool,
    busy: bool,
    /// Characters typed into the input box and not sent or erased.
    typed: usize,
    /// The input changed in a way `typed` can't follow, until Enter or Ctrl+C.
    unknown: bool,
    /// The terminal is in another session's conversation: nothing goes in.
    blocked: bool,
    queue: VecDeque<Outgoing>,
    in_flight: Option<(Outgoing, Instant)>,
}

impl Outbox {
    pub fn push(&mut self, message: Outgoing) {
        self.queue.push_back(message);
    }

    /// Whether the terminal is in another session's conversation.
    pub fn set_blocked(&mut self, blocked: bool) {
        self.blocked = blocked;
    }

    pub fn is_blocked(&self) -> bool {
        self.blocked
    }

    /// The agent's state, from its hooks: started, and whether a turn is running.
    pub fn set_agent(&mut self, ready: bool, busy: bool) {
        self.ready = ready;
        self.busy = busy;
    }

    /// The user's keystrokes on their way to the terminal.
    pub fn on_input(&mut self, data: &str) {
        match classify(data) {
            Input::Type(n) => self.typed += n,
            Input::Erase(n) => self.typed = self.typed.saturating_sub(n),
            Input::Unknown => self.unknown = true,
            Input::Submit => self.clear_input(),
            // Ctrl+C empties the input when no turn is running (and interrupts one when
            // it is, which may leave text behind).
            Input::Clear if !self.busy => self.clear_input(),
            Input::Clear | Input::Other => {}
        }
    }

    /// The user says the input is empty after all, for a message held as `Typing`: covers
    /// the edits the count gives up on. Returns whether it was held for that.
    pub fn send_anyway(&mut self) -> bool {
        let typing = self.hold() == Some(Hold::Typing);
        if typing {
            self.clear_input();
        }
        typing
    }

    fn clear_input(&mut self) {
        self.typed = 0;
        self.unknown = false;
    }

    /// A prompt was submitted (the user's or one of ours). Returns ours if this is it.
    pub fn on_prompt(&mut self, prompt: &str) -> Option<Outgoing> {
        self.clear_input();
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
        } else if self.blocked {
            Some(Hold::Blocked)
        } else if !self.ready {
            Some(Hold::Starting)
        } else if self.busy {
            Some(Hold::Busy)
        } else if self.is_dirty() {
            Some(Hold::Typing)
        } else {
            None
        }
    }

    /// Puts the message in flight back at the front of the queue, if the agent or the
    /// input changed before it was pasted. Returns whether one was put back.
    pub fn requeue_if_held(&mut self) -> bool {
        let clear = self.ready && !self.busy && !self.is_dirty() && !self.blocked;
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
        self.unknown || self.typed > 0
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
    /// Types this many characters.
    Type(usize),
    /// Backspace, this many times.
    Erase(usize),
    /// Changes the input in a way the count can't follow: a paste, history recall,
    /// Tab completion, a cursor move (after which Backspace may erase nothing), a word
    /// or line delete.
    Unknown,
    /// Enter.
    Submit,
    /// Ctrl+C.
    Clear,
    /// Doesn't change the input: focus, mouse, the terminal's replies, Escape.
    Other,
}

/// What a chunk of input from the terminal does to the input box. Where it can't
/// tell, it says `Unknown`, so the app errs towards waiting. A count too high only
/// makes a message wait; a count too low would paste onto the user's text.
fn classify(data: &str) -> Input {
    if let Some(rest) = data.strip_prefix('\x1b') {
        return classify_escape(rest);
    }
    if data == "\x03" {
        Input::Clear
    } else if data.ends_with('\r') {
        // Enter, perhaps after text typed in the same chunk.
        Input::Submit
    } else if !data.is_empty() && data.chars().all(|c| c == '\x7f') {
        Input::Erase(data.chars().count())
    } else if !data.is_empty() && data.chars().all(|c| !c.is_control()) {
        Input::Type(data.chars().count())
    } else {
        // Tab, Ctrl+A/E/W/U/K, Ctrl+H, a line feed, or a mix of typing and erasing.
        Input::Unknown
    }
}

/// An escape sequence, without its leading Escape.
fn classify_escape(rest: &str) -> Input {
    // A key sent as CSI (`[`) or SS3 (`O`): arrows, Home/End, Delete, Page Up/Down and
    // the like, with or without modifiers. The final byte says which key.
    let key = rest.strip_prefix('[').or_else(|| rest.strip_prefix('O').filter(|k| !k.is_empty()));
    match key {
        // Bracketed paste.
        Some(k) if k.starts_with("200~") => Input::Unknown,
        // Mouse reports and terminal replies (cursor position, device attributes).
        Some(k) if k.starts_with('<') || k.starts_with('?') || k.starts_with('>') || k.starts_with('M') => {
            Input::Other
        }
        Some(k) => match k.chars().last() {
            Some('A' | 'B' | 'C' | 'D' | 'H' | 'F' | '~') => Input::Unknown,
            // Focus in/out, Shift+Tab, function keys and the rest.
            _ => Input::Other,
        },
        // Escape on its own, OSC and DCS replies.
        None if rest.is_empty() || (rest.len() > 1 && (rest.starts_with(']') || rest.starts_with('P'))) => {
            Input::Other
        }
        // Alt with a key: Alt+Backspace, word moves, Alt+Enter.
        None => Input::Unknown,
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

    /// The terminal is in (or has left) another session's conversation: while it is,
    /// nothing is sent to it.
    pub fn set_blocked(&self, session_id: &str, blocked: bool) {
        self.with(session_id, |o| o.set_blocked(blocked));
        self.pump(session_id);
    }

    pub fn is_blocked(&self, session_id: &str) -> bool {
        self.with(session_id, |o| o.is_blocked()).unwrap_or(false)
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

    /// Sends a message held as `Typing`, on the user's word that the input is empty.
    pub fn send_anyway(&self, session_id: &str) {
        self.with(session_id, |o| o.send_anyway());
        self.pump(session_id);
    }

    /// Puts a waiting message in the input box for the user to send (no Enter).
    pub fn put_in_input(&self, session_id: &str, id: &str) -> AppResult<()> {
        if self.is_blocked(session_id) {
            return Err(AppError::Invalid("the terminal is in another session's conversation".into()));
        }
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
    fn keystrokes_are_sorted_into_typing_erasing_unknown_submit_and_harmless() {
        assert_eq!(classify("a"), Input::Type(1));
        assert_eq!(classify("héllo"), Input::Type(5), "characters, not bytes");
        assert_eq!(classify("\x7f"), Input::Erase(1));
        assert_eq!(classify("\x7f\x7f"), Input::Erase(2));
        for unknown in ["\x1b[200~pasted\x1b[201~", "\x1b[A", "\x1bOB", "\x1b[C", "\x1b[D", "\t", "a\x7f", "", "\x1bP"] {
            assert_eq!(classify(unknown), Input::Unknown, "{unknown:?}");
        }
        let others = [
            "\x1b[I", "\x1b[O", "\x1b", "\x1b[Z", "\x1b[<0;10;5M", "\x1b[12;40R", "\x1b[?62;22c",
            "\x1b]11;rgb:0/0/0\x1b\\",
        ];
        for other in others {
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
    fn typing_then_erasing_it_leaves_the_input_clean() {
        let mut o = Outbox::default();
        o.set_agent(true, false);
        o.push(msg("r1", "a"));
        o.on_input("h");
        o.on_input("é");
        assert_eq!(o.hold(), Some(Hold::Typing));
        o.on_input("\x7f");
        assert_eq!(o.hold(), Some(Hold::Typing), "one character left");
        o.on_input("\x7f");
        assert_eq!(o.hold(), None);
    }

    #[test]
    fn backspace_on_an_empty_input_leaves_it_clean() {
        let mut o = Outbox::default();
        o.set_agent(true, false);
        o.push(msg("r1", "a"));
        o.on_input("\x7f");
        o.on_input("\x7f");
        assert_eq!(o.hold(), None);
        // The count doesn't go below zero, so the next character still holds.
        o.on_input("x");
        assert_eq!(o.hold(), Some(Hold::Typing));
    }

    #[test]
    fn backspace_after_a_cursor_move_still_holds() {
        let mut o = Outbox::default();
        o.set_agent(true, false);
        o.push(msg("r1", "a"));
        o.on_input("x");
        // Home: Backspace at the start of the line erases nothing.
        o.on_input("\x1b[H");
        o.on_input("\x7f");
        assert_eq!(o.hold(), Some(Hold::Typing));
        o.on_input("\x03");
        assert_eq!(o.hold(), None, "Ctrl+C between turns empties it");
    }

    #[test]
    fn edits_the_count_cant_follow_hold_until_enter() {
        let edits = [
            "\x1b[200~pasted\x1b[201~",
            "\x1b[A", "\x1bOB", "\t",
            "\x1b[D", "\x1bOC", "\x1b[1;5D", "\x1b[H", "\x1b[F", "\x1b[1~", "\x1b[4~", "\x1b[3~",
            "\x01", "\x05", "\x17", "\x15", "\x0b", "\x08", "\x1b\x7f", "\x1bb", "\x1b\r", "\n",
        ];
        for edit in edits {
            let mut o = Outbox::default();
            o.set_agent(true, false);
            o.push(msg("r1", "a"));
            o.on_input(edit);
            o.on_input("\x7f");
            assert_eq!(o.hold(), Some(Hold::Typing), "{edit:?}");
            o.on_input("\r");
            assert_eq!(o.hold(), None, "{edit:?}");
        }
    }

    #[test]
    fn send_anyway_lets_a_message_held_for_typing_go() {
        let now = Instant::now();
        let mut o = Outbox::default();
        o.push(msg("r1", "a"));
        o.set_agent(true, true);
        o.on_input("\x1b[H");
        assert!(!o.send_anyway(), "held because a turn is running");
        o.set_agent(true, false);
        assert_eq!(o.hold(), Some(Hold::Typing));
        assert!(o.send_anyway());
        assert_eq!(o.take_next(now).map(|m| m.id), Some("r1".into()));
        assert!(!o.send_anyway(), "held for sending");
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
    fn messages_survive_the_terminal_switching_conversations() {
        use crate::hooks::HookTracker;
        // Recorded: start in A, `/clear` into B, `/resume` back to A, `/exit`.
        let inputs: Vec<Value> = include_str!("../tests/fixtures/hooks/clear-and-resume.jsonl")
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let at = |event: &str, n: usize| {
            inputs.iter().enumerate().filter(|(_, i)| i["hook_event_name"] == event).nth(n).unwrap().0
        };
        let (clear_end, clear_start, prompt_in_b) = (at("SessionEnd", 0), at("SessionStart", 1), at("UserPromptSubmit", 1));
        let mut t = HookTracker::for_conversation(inputs[0]["session_id"].as_str().unwrap());
        let mut o = Outbox::default();
        let now = Instant::now();
        let mut feed = |o: &mut Outbox, range: std::ops::Range<usize>| {
            for input in &inputs[range] {
                t.on_hook(input, &|| false);
                o.set_agent(t.ready(), t.in_turn());
            }
        };

        feed(&mut o, 0..clear_end);
        o.push(msg("r1", "say hi again"));
        o.push(msg("r2", "queued"));
        // In flight when the user types `/clear`.
        let sent = o.take_next(now).unwrap();
        feed(&mut o, clear_end..clear_start);
        assert_eq!(o.waiting().len(), 2, "kept while the terminal switches");
        feed(&mut o, clear_start..prompt_in_b);
        assert!(o.hold() == Some(Hold::Sending), "the new conversation can take it");
        // Its prompt shows up in the new conversation and confirms it.
        assert_eq!(o.on_prompt(inputs[prompt_in_b]["prompt"].as_str().unwrap()), Some(sent));
        feed(&mut o, prompt_in_b..inputs.len());
        assert_eq!(o.waiting().iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["r2"]);
    }

    #[test]
    fn nothing_goes_while_the_terminal_is_in_another_sessions_conversation() {
        let now = Instant::now();
        let mut o = Outbox::default();
        o.set_agent(true, false);
        o.push(msg("r1", "a"));
        o.take_next(now).unwrap();
        o.set_blocked(true);
        assert!(o.requeue_if_held(), "in flight when it switched");
        assert_eq!(o.hold(), Some(Hold::Blocked));
        assert!(o.take_next(now).is_none());
        o.set_blocked(false);
        assert_eq!(o.take_next(now).map(|m| m.id), Some("r1".into()));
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
