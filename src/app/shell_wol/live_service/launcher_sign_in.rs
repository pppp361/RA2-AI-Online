//! Legacy dialog inputs. Local games never accept launcher credentials.

use crate::util::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    /// Sign in as this name now, without the sign-in form.
    Auto(String),
    /// The startup ticket exchange is still running; poll without blocking UI.
    Pending,
    /// The launcher's sign-in did not work: the sign-in form, with a note.
    Failed,
    /// Nothing from the launcher: the sign-in form as usual.
    None,
}

#[derive(Default)]
pub struct LauncherSignIn;

pub const VISIT_WAIT: Duration = Duration::ZERO;

impl LauncherSignIn {
    pub(super) fn offer(&self, _lobby: &str) -> Offer { Offer::None }
    pub(super) fn pending(&self, _lobby: &str) -> bool { false }
    pub(super) fn expire(&self, _lobby: &str) {}
    pub(super) fn name(&self, _lobby: &str) -> Option<String> { None }
    pub fn credential(&self, _lobby: &str, _nickname: &str) -> Option<String> { None }
    pub fn signed_out(&self) {}
    pub fn forget(&self) {}
    pub fn forget_for(&self, _lobby: &str) -> bool { false }
    pub fn forget_name(&self, _lobby: &str, _nickname: &str) {}
}

pub fn note(launcher: bool, message: &str) -> String {
    if !launcher {
        return message.to_owned();
    }
    let note = crate::i18n::tr("VERA:LauncherSignInFailed");
    if message.trim().is_empty() {
        note
    } else {
        format!("{note}\n{message}")
    }
}

/// The note alone, for a ticket that could not be exchanged.
pub fn failed_note() -> String {
    note(true, "")
}
