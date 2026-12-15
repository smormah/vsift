//! Which speech model a transcription would use, and from which tier (0.4.1,
//! story Q17).
//!
//! Every transcription resolves its model in one order (ADR 0017, note of
//! 2026-12-03): a model registered with `setup configure-model`, then the
//! managed `speech_small` group's model when it is installed and verifies,
//! then the managed core model. The order is deliberate: a person's own
//! registration is never overridden. What `0.4.0` lacked was saying so. A
//! model registered before the larger model was installed kept being used,
//! and nothing told the person; these values let `setup check` and `setup
//! install` name the model in use, its tier, and when a registration hides
//! the larger model. The rule lives here, once; the engine supplies the
//! facts and the contract presents them.

use vsift_domain::ReviewedAsrModel;

use crate::LocalAsrModelStatus;

/// Most characters of a registered model's file name kept for reporting.
///
/// File names are untrusted; 255 is the longest name the common file
/// systems allow, so a real name is never cut, and a value that broke that
/// rule still cannot grow a result without bound.
pub const MAX_REPORTED_MODEL_FILE_NAME_CHARS: usize = 255;

/// Where the speech model a transcription started now would come from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpeechModelSource {
    /// A model registered with `setup configure-model`; it comes first.
    Registered,
    /// The optional `speech_small` group's managed model (the larger model).
    ManagedSmall,
    /// The core managed model, the `base` profile.
    ManagedBase,
    /// A recognizer the embedding host supplied, with its own model; the
    /// tiers do not apply.
    Host,
    /// No model: nothing is registered and no managed model verifies.
    NotFound,
}

impl SpeechModelSource {
    /// Stable machine-readable identifier.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Registered => "registered",
            Self::ManagedSmall => "managed_small",
            Self::ManagedBase => "managed_base",
            Self::Host => "host",
            Self::NotFound => "none",
        }
    }
}

/// The model the managed tier would supply, when nothing is registered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManagedSpeechModel {
    /// The `speech_small` group's model is installed and verifies.
    Small,
    /// Only the core model verifies.
    Base,
}

/// A model registered with `setup configure-model`, as far as reporting
/// needs it: its file name, never its folder, and what the file is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegisteredSpeechModel {
    file_name: String,
    model: LocalAsrModelStatus,
}

impl RegisteredSpeechModel {
    /// A registration whose file is called `file_name` and identifies as
    /// `model`. The name is kept to its first
    /// [`MAX_REPORTED_MODEL_FILE_NAME_CHARS`] characters.
    #[must_use]
    pub fn new(file_name: &str, model: LocalAsrModelStatus) -> Self {
        Self {
            file_name: file_name
                .chars()
                .take(MAX_REPORTED_MODEL_FILE_NAME_CHARS)
                .collect(),
            model,
        }
    }

    /// The registered file's name, untrusted: a host renders it as such.
    #[must_use]
    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    /// What the registered file is.
    #[must_use]
    pub const fn model(&self) -> LocalAsrModelStatus {
        self.model
    }
}

/// The model a transcription would use, its tier, and whether a
/// registration hides the installed larger model.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpeechModelInUse {
    source: SpeechModelSource,
    /// The registration, when the source is [`SpeechModelSource::Registered`].
    registered: Option<RegisteredSpeechModel>,
    /// The larger model is installed and verifies, but the registration,
    /// of another model, comes first.
    larger_model_hidden: bool,
}

impl SpeechModelInUse {
    /// No model at all.
    pub const NOT_FOUND: Self = Self {
        source: SpeechModelSource::NotFound,
        registered: None,
        larger_model_hidden: false,
    };

    /// A host-supplied recognizer, which brings its own model.
    pub const HOST: Self = Self {
        source: SpeechModelSource::Host,
        registered: None,
        larger_model_hidden: false,
    };

    /// Applies the one order every transcription follows: the registration
    /// first, then the managed tier's model.
    ///
    /// The larger model counts as hidden only when it verifies and the
    /// registered file is not the `small` model itself: a person who
    /// registered `small` by hand uses it, so nothing is said. Any other
    /// registration, a reviewed model or not, comes first and is reported.
    #[must_use]
    pub fn resolve(
        registered: Option<RegisteredSpeechModel>,
        managed: Option<ManagedSpeechModel>,
    ) -> Self {
        match registered {
            Some(registered) => Self {
                source: SpeechModelSource::Registered,
                larger_model_hidden: managed == Some(ManagedSpeechModel::Small)
                    && registered.model.profile() != Some(ReviewedAsrModel::Small),
                registered: Some(registered),
            },
            None => Self {
                source: match managed {
                    Some(ManagedSpeechModel::Small) => SpeechModelSource::ManagedSmall,
                    Some(ManagedSpeechModel::Base) => SpeechModelSource::ManagedBase,
                    None => SpeechModelSource::NotFound,
                },
                registered: None,
                larger_model_hidden: false,
            },
        }
    }

    /// The tier the model comes from.
    #[must_use]
    pub const fn source(&self) -> SpeechModelSource {
        self.source
    }

    /// The registration a transcription uses, when one is the source.
    #[must_use]
    pub const fn registered(&self) -> Option<&RegisteredSpeechModel> {
        self.registered.as_ref()
    }

    /// The registration used in place of the installed larger model, when
    /// there is one: the warning `setup check` and `setup install` give.
    #[must_use]
    pub fn larger_model_hidden_by(&self) -> Option<&RegisteredSpeechModel> {
        self.registered
            .as_ref()
            .filter(|_| self.larger_model_hidden)
    }
}

#[cfg(test)]
mod tests {
    use vsift_domain::ReviewedAsrModel;

    use super::{
        MAX_REPORTED_MODEL_FILE_NAME_CHARS, ManagedSpeechModel, RegisteredSpeechModel,
        SpeechModelInUse, SpeechModelSource,
    };
    use crate::LocalAsrModelStatus;

    fn registered(model: LocalAsrModelStatus) -> RegisteredSpeechModel {
        RegisteredSpeechModel::new("ggml-model.bin", model)
    }

    #[test]
    fn the_three_tiers_come_in_order() {
        let base = registered(LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Base));
        for managed in [
            None,
            Some(ManagedSpeechModel::Base),
            Some(ManagedSpeechModel::Small),
        ] {
            let resolved = SpeechModelInUse::resolve(Some(base.clone()), managed);
            assert_eq!(
                resolved.source(),
                SpeechModelSource::Registered,
                "a registration comes first, whatever is managed ({managed:?})"
            );
            assert_eq!(resolved.registered(), Some(&base));
        }
        assert_eq!(
            SpeechModelInUse::resolve(None, Some(ManagedSpeechModel::Small)).source(),
            SpeechModelSource::ManagedSmall
        );
        assert_eq!(
            SpeechModelInUse::resolve(None, Some(ManagedSpeechModel::Base)).source(),
            SpeechModelSource::ManagedBase
        );
        assert_eq!(
            SpeechModelInUse::resolve(None, None),
            SpeechModelInUse::NOT_FOUND
        );
    }

    #[test]
    fn a_registration_hides_the_larger_model_unless_it_is_the_small_model() {
        for model in [
            LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Base),
            LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::BaseQ5_1),
            LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::SmallQ5_1),
            LocalAsrModelStatus::Unrecognised,
            LocalAsrModelStatus::Unreadable,
        ] {
            let resolved =
                SpeechModelInUse::resolve(Some(registered(model)), Some(ManagedSpeechModel::Small));
            assert_eq!(
                resolved.larger_model_hidden_by(),
                Some(&registered(model)),
                "{model:?}"
            );
        }
        let small = registered(LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Small));
        assert_eq!(
            SpeechModelInUse::resolve(Some(small), Some(ManagedSpeechModel::Small))
                .larger_model_hidden_by(),
            None,
            "the small model registered by hand is the larger model in use"
        );
    }

    #[test]
    fn nothing_is_hidden_when_the_larger_model_is_not_installed_or_in_use() {
        let base = registered(LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Base));
        for managed in [None, Some(ManagedSpeechModel::Base)] {
            assert_eq!(
                SpeechModelInUse::resolve(Some(base.clone()), managed).larger_model_hidden_by(),
                None
            );
        }
        assert_eq!(
            SpeechModelInUse::resolve(None, Some(ManagedSpeechModel::Small))
                .larger_model_hidden_by(),
            None
        );
        assert_eq!(SpeechModelInUse::HOST.larger_model_hidden_by(), None);
    }

    #[test]
    fn identifiers_are_stable_and_a_long_name_is_bounded() {
        assert_eq!(
            [
                SpeechModelSource::Registered,
                SpeechModelSource::ManagedSmall,
                SpeechModelSource::ManagedBase,
                SpeechModelSource::Host,
                SpeechModelSource::NotFound,
            ]
            .map(SpeechModelSource::identifier),
            [
                "registered",
                "managed_small",
                "managed_base",
                "host",
                "none"
            ]
        );
        let long = "m".repeat(MAX_REPORTED_MODEL_FILE_NAME_CHARS + 40);
        let bounded = RegisteredSpeechModel::new(&long, LocalAsrModelStatus::Unrecognised);
        assert_eq!(
            bounded.file_name().chars().count(),
            MAX_REPORTED_MODEL_FILE_NAME_CHARS
        );
    }
}
