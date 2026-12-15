//! The warning that the larger speech model is installed but not in use
//! (0.4.1, story Q17).
//!
//! A model registered with `setup configure-model` comes before the managed
//! `speech_small` group's model, by design. Up to `0.4.0` nothing said so:
//! after installing the larger model, transcriptions kept using an older
//! registration. `setup check` (in `local_asr`) and `setup install` (in its
//! data) now carry one typed object, the same in both, naming the
//! registered file by its name only, never its folder, with the step that
//! switches. The step uses only the command that exists: registering a
//! model in place of the earlier one. `VSift` has no command that removes a
//! registration (known limit L-263).

use serde::Serialize;
use vsift_application::{
    MAX_REPORTED_MODEL_FILE_NAME_CHARS, RegisteredSpeechModel, SpeechModelInUse,
};
use vsift_domain::ReviewedAsrModel;

use crate::text::terminal_safe_text;

/// Most bytes one character takes once rendered: `<U+10FFFF>`.
const MAX_RENDERED_CHARACTER_BYTES: usize = 10;

/// A registered model's file name as public output carries it: every
/// control character as U+FFFD and every hidden character as `<U+XXXX>`
/// notation ([`terminal_safe_text`]'s rule), then at most
/// [`MAX_REPORTED_MODEL_FILE_NAME_CHARS`] characters.
///
/// File names are untrusted input. Up to `0.3.0` `setup configure-model`
/// accepted any file, and a Linux name may hold an escape, a line break or
/// a bidirectional override. JSON would escape them, but a consumer that
/// prints the value would get them back raw, so the name is rendered here,
/// once, and the human text shows the same value. The bound applies after
/// rendering, in whole characters and whole notations, so the schema's
/// `maxLength` of 255 holds even when notation makes the text longer.
#[must_use]
pub fn reported_model_file_name(raw: &str) -> String {
    let mut reported = String::with_capacity(raw.len().min(MAX_REPORTED_MODEL_FILE_NAME_CHARS));
    let mut characters = 0_usize;
    let mut buffer = [0_u8; 4];
    for character in raw.chars() {
        let piece = terminal_safe_text(
            character.encode_utf8(&mut buffer),
            MAX_RENDERED_CHARACTER_BYTES,
        );
        let piece_characters = piece.chars().count();
        if characters + piece_characters > MAX_REPORTED_MODEL_FILE_NAME_CHARS {
            break;
        }
        reported.push_str(&piece);
        characters += piece_characters;
    }
    reported
}

/// What to do when the larger model is installed but a registration comes
/// first: the JSON `next_step` and the human text's step alike. At most 240
/// bytes, like every `next_step`.
pub const LARGER_MODEL_NOT_IN_USE_NEXT_STEP: &str = "A model registered with setup \
     configure-model comes before the larger speech model. To use the larger model, register a \
     small model file in its place: setup configure-model --file <full-path-to-ggml-small.bin>.";

/// The fixed-prose envelope warning of a `setup install` result that
/// installed the larger model, or found it current, while a registration
/// comes first. The status is unchanged; the typed detail is the data's
/// `larger_model_not_in_use`.
pub const LARGER_MODEL_NOT_IN_USE_WARNING: &str = "larger_model_not_in_use: the larger speech \
     model is installed, but transcriptions use the model registered with setup configure-model, \
     which comes first; data.larger_model_not_in_use names that model and the step that switches.";

/// The `larger_model_not_in_use` object of `setup check`'s `local_asr` and
/// of a `setup install` result's data.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct LargerModelNotInUseResponse {
    /// The registered file's name, never its folder, rendered by
    /// [`reported_model_file_name`].
    registered_file_name: String,
    /// What the registered file is: `known_pinned`, `unrecognised` or
    /// `unreadable`.
    registered_status: &'static str,
    /// Its reviewed profile, when it is one.
    registered_profile: Option<&'static str>,
    /// Why the larger model is not used: always `registered_model_first`.
    reason: &'static str,
    next_step: &'static str,
}

impl LargerModelNotInUseResponse {
    /// The object for the registration `registered`.
    pub(crate) fn new(registered: &RegisteredSpeechModel) -> Self {
        Self {
            registered_file_name: reported_model_file_name(registered.file_name()),
            registered_status: registered.model().identifier(),
            registered_profile: registered
                .model()
                .profile()
                .map(ReviewedAsrModel::identifier),
            reason: "registered_model_first",
            next_step: LARGER_MODEL_NOT_IN_USE_NEXT_STEP,
        }
    }

    /// The object for `in_use`, when a registration hides the larger model.
    pub(crate) fn of(in_use: &SpeechModelInUse) -> Option<Self> {
        in_use.larger_model_hidden_by().map(Self::new)
    }
}

#[cfg(test)]
mod tests {
    use vsift_application::MAX_REPORTED_MODEL_FILE_NAME_CHARS;

    use super::{
        LARGER_MODEL_NOT_IN_USE_NEXT_STEP, LARGER_MODEL_NOT_IN_USE_WARNING,
        reported_model_file_name,
    };

    #[test]
    fn a_hostile_file_name_is_rendered_before_it_is_reported() {
        assert_eq!(
            reported_model_file_name("a\u{1b}[31mb\u{7}c\u{202e}d\ne.bin"),
            "a\u{fffd}[31mb\u{fffd}c<U+202E>d\u{fffd}e.bin"
        );
        assert_eq!(reported_model_file_name("ggml-base.bin"), "ggml-base.bin");
    }

    #[test]
    fn the_bound_applies_after_rendering_and_keeps_whole_notations() {
        let hidden = "\u{202e}".repeat(MAX_REPORTED_MODEL_FILE_NAME_CHARS);
        let reported = reported_model_file_name(&hidden);
        assert!(reported.chars().count() <= MAX_REPORTED_MODEL_FILE_NAME_CHARS);
        assert!(reported.ends_with("<U+202E>"));
        let wide = "\u{6a21}".repeat(MAX_REPORTED_MODEL_FILE_NAME_CHARS + 10);
        assert_eq!(
            reported_model_file_name(&wide).chars().count(),
            MAX_REPORTED_MODEL_FILE_NAME_CHARS
        );
    }

    #[test]
    fn the_step_fits_a_next_step_and_names_only_an_existing_command() {
        assert!(LARGER_MODEL_NOT_IN_USE_NEXT_STEP.len() <= 240);
        assert!(LARGER_MODEL_NOT_IN_USE_NEXT_STEP.contains("setup configure-model --file"));
        assert!(LARGER_MODEL_NOT_IN_USE_WARNING.contains("data.larger_model_not_in_use"));
    }
}
