//! The runner's output: one JSON object a line, versioned, bounded.
//!
//! `VSift` reads this protocol as untrusted provider output (ADR 0030): every line
//! is one of the records below, every number is bounded, and a reading always
//! ends with an `image` or an `error` record, so a cut-off stream is visible.
//!
//! Protocol 2 (runner 0.2.0, ADR 0030 note of 2026-12-18) adds to each `line`
//! record the SHA-256 of its line image and where its reading came from when
//! the recogniser did not run on it, and to each `image` record the earlier
//! image whose reading it took when its pixels were the same.

use serde::Serialize;

use crate::pipeline::{FrameLine, FrameReading, Origin};

/// The protocol's version, written in the first record.
pub const PROTOCOL: u32 = 2;

/// The first record: which engine build is answering. The digests are of the
/// files this run hashed before it loaded them, so `VSift` can refuse a run by
/// a build other than the one `describe` reported. Protocol 1 has carried them
/// since before its first release (ADR 0030 decision 8).
#[derive(Debug, Serialize)]
pub struct Hello<'a> {
    /// Always `runner`.
    pub record: &'static str,
    /// [`PROTOCOL`].
    pub protocol: u32,
    /// The runner's own version.
    pub runner_version: &'a str,
    /// The ONNX Runtime library's version label, as `describe` names it.
    pub runtime_version: &'a str,
    /// SHA-256 of that library.
    pub runtime_sha256: &'a str,
    /// SHA-256 of the detection model.
    pub detector_sha256: &'a str,
    /// SHA-256 of the recognition model.
    pub recognizer_sha256: &'a str,
}

/// A line of text read off image `image` (its index on the command line).
#[derive(Debug, Serialize)]
pub struct LineRecord<'a> {
    /// Always `line`.
    pub record: &'static str,
    /// The image's index, from 0.
    pub image: usize,
    /// The box's left edge, in the image's pixels.
    pub x: usize,
    /// The box's top edge.
    pub y: usize,
    /// The box's width.
    pub width: usize,
    /// The box's height.
    pub height: usize,
    /// The text read.
    pub text: &'a str,
    /// True when the text was cut at the runner's line length bound.
    pub text_cut: bool,
    /// The recogniser's mean character probability, rounded to four places.
    pub confidence: f64,
    /// SHA-256 of the line image the text was read from (its size and pixels).
    pub crop_sha256: String,
    /// Where the reading came from when the recogniser did not run on this line.
    pub reused_from: Option<ReusedFrom>,
    /// The rule that took that reading, `identical` or `similar`; `null`
    /// exactly when `reused_from` is.
    pub reuse: Option<&'static str>,
}

/// The reading a line took instead of being recognised again.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReusedFrom {
    /// The line image of that index was recognised earlier in this run.
    Image(usize),
    /// The carried line of that index (the `--carry` file's order).
    Carry(usize),
}

impl From<Origin> for ReusedFrom {
    fn from(origin: Origin) -> Self {
        match origin {
            Origin::Image(image) => Self::Image(image),
            Origin::Carry(line) => Self::Carry(line),
        }
    }
}

/// The end of one image's lines.
#[derive(Debug, Serialize)]
pub struct ImageRecord {
    /// Always `image`.
    pub record: &'static str,
    /// The image's index, from 0.
    pub image: usize,
    /// The image's width.
    pub width: usize,
    /// The image's height.
    pub height: usize,
    /// How many `line` records the image gave.
    pub lines: usize,
    /// True when the image held more lines than the bound and the rest were not written.
    pub truncated: bool,
    /// The earlier image of this run whose pixels were the same and whose reading
    /// this image took, without detecting again.
    pub reused_from: Option<usize>,
    /// How many lines of the image took a reading by the rule `similar`, written
    /// or not ([`FrameReading::similar`]). An image that takes an earlier image's
    /// whole reading takes its count too.
    pub lines_similar: usize,
}

/// An image the runner could not read, or a failure that ends the run.
#[derive(Debug, Serialize)]
pub struct ErrorRecord {
    /// Always `error`.
    pub record: &'static str,
    /// The image's index, or none for a failure of the whole run.
    pub image: Option<usize>,
    /// A fixed code: see [`crate::RunnerFailure::code`].
    pub code: &'static str,
}

/// The records of one image's reading, in order: its lines, then its `image` record.
#[must_use]
pub fn reading_records(
    image: usize,
    width: usize,
    height: usize,
    reading: &FrameReading,
    reused_from: Option<usize>,
) -> Vec<String> {
    let mut records: Vec<String> = reading
        .lines
        .iter()
        .map(|line| line_record(image, line))
        .collect();
    records.push(to_line(&ImageRecord {
        record: "image",
        image,
        width,
        height,
        lines: reading.lines.len(),
        truncated: reading.truncated,
        reused_from,
        lines_similar: reading.similar,
    }));
    records
}

fn line_record(image: usize, line: &FrameLine) -> String {
    to_line(&LineRecord {
        record: "line",
        image,
        x: line.line.rect.x,
        y: line.line.rect.y,
        width: line.line.rect.width,
        height: line.line.rect.height,
        text: &line.line.text,
        text_cut: line.cut,
        confidence: rounded_confidence(line.line.confidence),
        crop_sha256: hex(&line.digest),
        reused_from: line.reused_from.map(|reused| ReusedFrom::from(reused.from)),
        reuse: line.reused_from.map(|reused| reused.rule.name()),
    })
}

/// A confidence as the protocol writes it: clamped to 0 to 1, rounded to four places.
#[must_use]
pub fn rounded_confidence(confidence: f32) -> f64 {
    (f64::from(confidence.clamp(0.0, 1.0)) * 10_000.0).round() / 10_000.0
}

/// Lowercase hexadecimal, as the protocol writes digests.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}

/// One record as a JSON line without its newline. Serialising these plain records
/// cannot fail; an impossible failure is written as an `error` record, never dropped.
#[must_use]
pub fn to_line(record: &impl Serialize) -> String {
    serde_json::to_string(record).unwrap_or_else(|_| {
        String::from(r#"{"record":"error","image":null,"code":"output_failed"}"#)
    })
}

#[cfg(test)]
mod tests {
    use super::{ErrorRecord, Hello, reading_records, to_line};
    use crate::{
        image::Rect,
        pipeline::{FrameLine, FrameReading, LineReuse, Origin, Reused},
        recognition::ReadLine,
    };

    #[test]
    fn a_reading_is_its_lines_then_its_image_record() {
        let reading = FrameReading {
            lines: vec![FrameLine {
                line: ReadLine {
                    rect: Rect {
                        x: 4,
                        y: 5,
                        width: 60,
                        height: 12,
                    },
                    text: String::from("Total \"4,731\""),
                    confidence: 0.987_654,
                },
                cut: false,
                digest: [0xab; 32],
                reused_from: None,
            }],
            truncated: true,
            similar: 3,
        };
        let records = reading_records(2, 1280, 720, &reading, None);
        let digest = "ab".repeat(32);
        assert_eq!(
            records,
            vec![
                format!(r#"{{"record":"line","image":2,"x":4,"y":5,"width":60,"height":12,"text":"Total \"4,731\"","text_cut":false,"confidence":0.9877,"crop_sha256":"{digest}","reused_from":null,"reuse":null}}"#),
                r#"{"record":"image","image":2,"width":1280,"height":720,"lines":1,"truncated":true,"reused_from":null,"lines_similar":3}"#.to_owned(),
            ]
        );
    }

    #[test]
    fn a_reused_reading_names_where_it_came_from() {
        let line = |reused_from| FrameLine {
            line: ReadLine {
                rect: Rect {
                    x: 0,
                    y: 0,
                    width: 8,
                    height: 8,
                },
                text: String::from("x"),
                confidence: 0.5,
            },
            cut: false,
            digest: [0; 32],
            reused_from,
        };
        let reading = FrameReading {
            lines: vec![
                line(Some(Reused {
                    from: Origin::Image(0),
                    rule: LineReuse::Identical,
                })),
                line(Some(Reused {
                    from: Origin::Carry(3),
                    rule: LineReuse::Similar,
                })),
            ],
            truncated: false,
            similar: 1,
        };
        let records = reading_records(1, 8, 8, &reading, Some(0));
        assert!(records.first().is_some_and(|record| {
            record.ends_with(r#""reused_from":{"image":0},"reuse":"identical"}"#)
        }));
        assert!(records.get(1).is_some_and(|record| {
            record.ends_with(r#""reused_from":{"carry":3},"reuse":"similar"}"#)
        }));
        assert!(
            records
                .get(2)
                .is_some_and(|record| record.ends_with(r#""reused_from":0,"lines_similar":1}"#))
        );
    }

    #[test]
    fn the_hello_and_error_records_are_fixed() {
        assert_eq!(
            to_line(&Hello {
                record: "runner",
                protocol: 2,
                runner_version: "0.2.0",
                runtime_version: "1.31.0",
                runtime_sha256: "aa",
                detector_sha256: "bb",
                recognizer_sha256: "cc",
            }),
            r#"{"record":"runner","protocol":2,"runner_version":"0.2.0","runtime_version":"1.31.0","runtime_sha256":"aa","detector_sha256":"bb","recognizer_sha256":"cc"}"#
        );
        assert_eq!(
            to_line(&ErrorRecord {
                record: "error",
                image: Some(0),
                code: "image_invalid"
            }),
            r#"{"record":"error","image":0,"code":"image_invalid"}"#
        );
    }
}
