//! How `VSift` starts a program that holds ONNX Runtime.
//!
//! Microsoft's official ONNX Runtime 1.31.0 for Linux and macOS, which the OCR
//! runner ships with, collects usage data for Microsoft by default (its
//! `docs/Privacy.md` and `onnxruntime/core/platform/telemetry_1ds.cc` at
//! `v1.31.0`; known limit L-325). On Linux a reading was seen to queue the
//! runner's full path, which normally holds the user's account name. `VSift` starts its providers with an empty
//! environment, so a setting of the user's own never reaches the library:
//! only `VSift` can switch this off. The library reads the variable before it
//! makes its uploader, its device id or its folder in the user's home, so with
//! it set none of them is made.
//!
//! The speaker-diarization tool's older ONNX Runtime has no uploader. It gets
//! the variable too, so that a later pin cannot bring one in unseen.
//!
//! This module's tests keep a list of every place where `VSift` starts a
//! program, and fail on one that is not on it.

use crate::{ProcessRequest, ProcessRequestError};

/// The library's own switch. It takes `1`, `true`, `yes`, `on` or `y`.
const USAGE_DATA_OFF: (&str, &str) = ("ORT_DISABLE_TELEMETRY", "1");

/// `request` with ONNX Runtime's usage data switched off in the program it
/// starts. Every start of a program that holds the library goes through here.
///
/// # Errors
///
/// Returns the request's own refusal of an environment entry; the fixed name
/// and value are valid, so none is expected.
pub(crate) fn without_onnx_usage_data(
    request: ProcessRequest,
) -> Result<ProcessRequest, ProcessRequestError> {
    let (name, value) = USAGE_DATA_OFF;
    request.with_environment(name, value)
}

#[cfg(test)]
mod tests;
