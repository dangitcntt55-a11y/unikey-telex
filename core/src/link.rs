//! How UniKeyGame and its text service (TSF) agree on who handles a key.
//!
//! Both see every key: first the hook of UniKeyGame, then the text service inside the program
//! that receives it. If both changed the text it would be doubled, so:
//!
//! - the text service says "I am ready in this program" (`owner`);
//! - the hook accepts at the beginning of a word, writes it down (`driver`), and sends a marker
//!   key just before that word;
//! - the text service works after it has received the marker, while `driver` is itself.
//!
//! The marker is needed because the program may be late: keys that the hook has already treated
//! can still be waiting there. It produces no character, and the text service eats it.
//!
//! If anything is missing (no DLL, the program crashed, the service was switched off) the hook
//! sees no owner and types itself. Without UniKeyGame the text service does nothing at all.
//!
//! The view is shared memory. The hook never waits for the other side.

use crate::learned::Words;
use std::sync::atomic::{AtomicI32, AtomicI64, Ordering::SeqCst};

#[repr(C)]
#[derive(Default)]
pub struct LinkView {
    /// Main window of UniKeyGame, 0 if it is not running
    pub window: AtomicI32,
    /// See the constants below
    pub state: AtomicI32,
    /// Process << 32 | thread of the text service with the focus
    pub owner: AtomicI64,
    /// The owner accepted by the hook, 0: the hook types
    pub driver: AtomicI64,
    /// Number of the last hand-over, in the scan code of the marker
    pub turn: AtomicI32,
    /// Last marker received by a text service
    pub answered: AtomicI32,
    /// Keys given since a marker without an answer. Used by the hook only, like what follows
    unanswered: AtomicI32,
    /// ms, time of the last marker
    given_at: AtomicI32,
    /// This owner did not answer: the hook types
    refused: AtomicI64,
    /// Written by the text service, for the report about an error: words that the program ended
    /// itself, and words that could not be shown
    pub ended_by_program: AtomicI32,
    pub failed: AtomicI32,
    pub words: Words,
    /// What the text service must do when it receives the marker COMMAND: convert this number of
    /// characters, or REVERT. It writes DONE when it has worked
    pub command: AtomicI32,
    /// Changed by the hook when the mouse was used: the caret may be anywhere
    pub clicks: AtomicI32,
}

/// A virtual key that is not assigned.
pub const MARKER: u8 = 0xE8;

/// In the scan code of the marker, in place of a number of hand-over (1 to 100).
pub const COMMAND: u16 = 120;
pub const REVERT: i32 = -1;
pub const DONE: i32 = 0;

/// UniKeyGame wants to use the text service.
pub const ENABLED: i32 = 1;
pub const VIETNAMESE: i32 = 2;
pub const SPELL_CHECK: i32 = 4;

/// Keys that may stay without an answer: the program can be late...
const PATIENCE: i32 = 40;
/// ...but it is not after this time (ms), and this number of keys.
const LONG: i32 = 1500;
const FEW: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    /// The hook must type
    Hook,
    /// The key belongs to the text service
    Service,
    /// Same, but the marker with this number must be sent before the key
    Start(u16),
    /// The hook must type, because the text service does not answer in this program
    Silent,
}

pub fn owner_id(process: u32, thread: u32) -> i64 {
    ((process as i64) << 32) | thread as i64
}

impl LinkView {
    /// Side of the hook, for each key. `enabled`: the service may be used in this program.
    /// `may_start`: this key can begin a word of the text service. `now`: ms.
    pub fn give_key(&self, enabled: bool, foreground_process: u32, may_start: bool, now: u32) -> Answer {
        let owner = self.owner.load(SeqCst);
        if owner != self.refused.load(SeqCst) {
            self.refused.store(0, SeqCst);
        }
        let mut ready = enabled
            && owner != 0
            && owner != self.refused.load(SeqCst)
            && (owner >> 32) as u32 == foreground_process;
        let mut answer = Answer::Hook;
        if ready && self.driver.load(SeqCst) == owner {
            if self.answered.load(SeqCst) == self.turn.load(SeqCst) {
                return Answer::Service;
            }
            let keys = self.unanswered.load(SeqCst) + 1;
            self.unanswered.store(keys, SeqCst);
            let waited = (now as i32).wrapping_sub(self.given_at.load(SeqCst));
            if keys < PATIENCE && !(keys >= FEW && waited > LONG) {
                return Answer::Service;
            }
            self.refused.store(owner, SeqCst);
            ready = false;
            answer = Answer::Silent;
        }
        if ready && may_start {
            let turn = self.turn.load(SeqCst) % 100 + 1;
            self.unanswered.store(0, SeqCst);
            self.given_at.store(now as i32, SeqCst);
            self.turn.store(turn, SeqCst);
            self.driver.store(owner, SeqCst);
            return Answer::Start(turn as u16);
        }
        // If the hook types, nobody else may
        self.driver.store(0, SeqCst);
        answer
    }

    /// Side of the hook, before the marker COMMAND. False if no text service would do it.
    pub fn give_command(&self, foreground_process: u32, command: i32) -> bool {
        let owner = self.owner.load(SeqCst);
        let ready = owner != 0 && owner != self.refused.load(SeqCst) && (owner >> 32) as u32 == foreground_process;
        if ready {
            self.command.store(command, SeqCst);
        }
        ready
    }

    /// The marker could not be sent.
    pub fn take_back(&self) {
        self.driver.store(0, SeqCst);
    }

    /// Side of the text service: it has the focus, and a place to type.
    pub fn claim(&self, me: i64) {
        self.owner.store(me, SeqCst);
    }

    /// Another program may have the focus already: its claim is not erased.
    pub fn release(&self, me: i64) {
        let _ = self.owner.compare_exchange(me, 0, SeqCst, SeqCst);
    }

    /// Side of UniKeyGame, when it starts and ends.
    pub fn serve(&self, window: i32) {
        self.driver.store(0, SeqCst);
        if window == 0 {
            self.state.store(0, SeqCst);
        }
        self.window.store(window, SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_needs_a_service() {
        let (v, me) = (LinkView::default(), owner_id(10, 1));
        assert!(!v.give_command(0, 5) && !v.give_command(10, 5));
        v.claim(me);
        assert!(!v.give_command(11, 5), "another program is active");
        assert_eq!(v.command.load(SeqCst), DONE);
        assert!(v.give_command(10, 5));
        assert_eq!(v.command.load(SeqCst), 5);
        v.refused.store(me, SeqCst);
        assert!(!v.give_command(10, 7), "it does not answer");
    }

    #[test]
    fn a_program_that_never_answers() {
        let (v, me) = (LinkView::default(), owner_id(10, 1));
        v.claim(me);
        assert_eq!(v.give_key(true, 10, true, 0), Answer::Start(1));
        for _ in 0..PATIENCE - 1 {
            assert_eq!(v.give_key(true, 10, false, 100), Answer::Service);
        }
        assert_eq!(v.give_key(true, 10, false, 100), Answer::Silent);
        assert_eq!(v.give_key(true, 10, true, 100), Answer::Hook, "it is not tried again");

        // somebody who types slowly does not have to lose so many letters
        v.release(me);
        v.give_key(true, 10, true, 0);
        v.claim(me);
        assert!(matches!(v.give_key(true, 10, true, 5000), Answer::Start(_)));
        assert_eq!(v.give_key(true, 10, false, 6000), Answer::Service);
        assert_eq!(v.give_key(true, 10, false, 6300), Answer::Service);
        assert_eq!(v.give_key(true, 10, false, 6600), Answer::Silent);
    }
}
