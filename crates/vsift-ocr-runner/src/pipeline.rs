//! The whole reading of one frame: detect, cut out, recognise, decode, filter.
//!
//! Inference itself is behind [`Inference`], so that everything around the
//! models is tested without them, and so that the runtime is replaceable.
//!
//! A line image is recognised at most once a run ([`LineCache`]): the
//! recogniser reads one line an inference call ([`BATCH_SIZE`] is 1), so its
//! answer depends only on that line image's size and pixels, and a line image
//! of the same size and bytes as one already recognised, or as one `VSift`
//! carried over from its previous run, takes that reading instead of running
//! the recogniser again. The key is the SHA-256 of the size and the bytes,
//! never a weaker hash, so the reading is the one a fresh recognition would
//! give (ADR 0030, note of 2026-12-18).
//!
//! Asked for `--reuse similar`, a line image that is not identical to any read
//! may also take the reading of the previous image's line of the same box size
//! at most [`LINE_SHIFT`] pixels away, when the crop that reading was
//! recognised on looks unchanged ([`crate::similarity`]). That reading can be
//! wrong, so it is never kept under the new line image's key: identical reuse
//! stays exact in either mode.

use std::{collections::HashMap, fmt};

use sha2::{Digest, Sha256};

use crate::{
    detection::{DetectionError, DetectionSettings, detected_boxes, detection_input},
    image::{Rect, RgbImage},
    recognition::{
        BATCH_SIZE, Dictionary, ReadLine, RecognitionError, decode_batch, line_image,
        recognition_input,
    },
    similarity::{LINE_SHIFT, shift, unchanged},
    tensor::Tensor,
};

// Reuse is lossless only while each line is recognised on its own: a batch pads
// its lines to the widest, so a line's reading would depend on its neighbours.
const _: () = assert!(
    BATCH_SIZE == 1,
    "line reuse needs one line an inference call"
);

/// Lines below this confidence are dropped, as in the measured pipeline.
pub const MIN_CONFIDENCE: f32 = 0.5;
/// Most characters kept of one line; a longer line is cut and marked.
pub const MAX_LINE_CHARACTERS: usize = 512;

/// The two models a frame passes through.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Model {
    /// The text detector.
    Detector,
    /// The text recogniser.
    Recognizer,
}

/// A failure of the inference backend, with a short, fixed description.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InferenceError {
    /// Which model failed.
    pub model: Model,
}

impl fmt::Display for InferenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self.model {
            Model::Detector => "the text detector failed to run",
            Model::Recognizer => "the text recogniser failed to run",
        })
    }
}

impl std::error::Error for InferenceError {}

/// Runs a model on one input tensor and returns its single output tensor.
pub trait Inference {
    /// Runs `model` on `input`.
    ///
    /// # Errors
    ///
    /// [`InferenceError`] when the runtime cannot run the model on this input.
    fn run(&mut self, model: Model, input: &Tensor) -> Result<Tensor, InferenceError>;
}

/// Why a frame could not be read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadError {
    /// Detection failed.
    Detection(DetectionError),
    /// Recognition failed.
    Recognition(RecognitionError),
    /// The runtime failed.
    Inference(InferenceError),
}

impl fmt::Display for ReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Detection(error) => error.fmt(formatter),
            Self::Recognition(error) => error.fmt(formatter),
            Self::Inference(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for ReadError {}

/// Which earlier readings a line image may take instead of being recognised.
///
/// A closed set: a further rule is a new protocol value, never a flag.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineReuse {
    /// Only a line image of the same size and bytes, so the reading is the one
    /// a fresh recognition would give.
    Identical,
    /// Also the previous image's line that looks unchanged
    /// ([`crate::similarity`]); the reading may then be wrong.
    Similar,
}

impl LineReuse {
    /// The rule a protocol name stands for.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "identical" => Some(Self::Identical),
            "similar" => Some(Self::Similar),
            _ => None,
        }
    }

    /// The protocol name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Identical => "identical",
            Self::Similar => "similar",
        }
    }
}

/// Where a line's reading came from when the recogniser did not run on it,
/// and by which rule.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reused {
    /// The image or carried line the reading was recognised for.
    pub from: Origin,
    /// The rule that took it.
    pub rule: LineReuse,
}

/// Which reading a line took when its line image was not recognised again.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    /// The reading of a line image recognised on this run's image of that index.
    Image(usize),
    /// The reading of the carried line of that index ([`Carried`]).
    Carry(usize),
}

/// A reading `VSift` carries over from its previous run: the SHA-256 of the line
/// image it was recognised on, and its text and confidence as that run wrote them.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    /// [`line_digest`] of the line image.
    pub digest: [u8; 32],
    /// The text, as written (cut at [`MAX_LINE_CHARACTERS`] when `cut`).
    pub text: String,
    /// True when the text was cut.
    pub cut: bool,
    /// The confidence, as written.
    pub confidence: f32,
}

/// The SHA-256 of a line image's width and height (each as eight little-endian
/// bytes) and its pixels: the key a reading is reused by.
#[must_use]
pub fn line_digest(image: &RgbImage) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(
        u64::try_from(image.width())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    hasher.update(
        u64::try_from(image.height())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    hasher.update(image.pixels());
    hasher.finalize().into()
}

#[derive(Clone, Debug)]
struct Cached {
    text: String,
    cut: bool,
    confidence: f32,
    origin: Origin,
}

/// A line of the image read last, held for `similar` reuse: its box, the crop
/// its reading was recognised on, and that reading.
#[derive(Clone, Debug)]
struct Held {
    rect: Rect,
    source_crop: RgbImage,
    reading: Cached,
}

/// The readings of one run, by line image: every line recognised so far, and
/// the lines `VSift` carried over; under [`LineReuse::Similar`] also the lines
/// of the image read last. Never shared between runs.
#[derive(Debug)]
pub struct LineCache {
    reuse: LineReuse,
    readings: HashMap<[u8; 32], Cached>,
    held: Vec<Held>,
}

impl Default for LineCache {
    fn default() -> Self {
        Self::new(LineReuse::Identical, &[])
    }
}

impl LineCache {
    /// A cache for `reuse` holding `carried`, each under its digest; a later
    /// duplicate digest keeps the first.
    #[must_use]
    pub fn new(reuse: LineReuse, carried: &[Carried]) -> Self {
        let mut readings = HashMap::with_capacity(carried.len());
        for (index, line) in carried.iter().enumerate() {
            readings.entry(line.digest).or_insert_with(|| Cached {
                text: line.text.clone(),
                cut: line.cut,
                confidence: line.confidence,
                origin: Origin::Carry(index),
            });
        }
        Self {
            reuse,
            readings,
            held: Vec::new(),
        }
    }

    /// The held line nearest `rect` of its size, at most [`LINE_SHIFT`] away,
    /// when `crop` looks unchanged from the crop it was recognised on; the
    /// first of equally near lines. Only the nearest is compared.
    fn similar(&self, rect: Rect, crop: &RgbImage) -> Option<&Held> {
        if self.reuse != LineReuse::Similar {
            return None;
        }
        self.held
            .iter()
            .filter(|held| held.rect.width == rect.width && held.rect.height == rect.height)
            .map(|held| (shift(held.rect, rect), held))
            .filter(|(distance, _)| *distance <= LINE_SHIFT)
            .min_by_key(|(distance, _)| *distance)
            .map(|(_, held)| held)
            .filter(|held| unchanged(&held.source_crop, crop))
    }
}

/// A line read off a frame, with whether its text was cut at [`MAX_LINE_CHARACTERS`].
#[derive(Clone, Debug, PartialEq)]
pub struct FrameLine {
    /// The line.
    pub line: ReadLine,
    /// True when the text was longer than [`MAX_LINE_CHARACTERS`] and was cut.
    pub cut: bool,
    /// [`line_digest`] of its line image.
    pub digest: [u8; 32],
    /// Where its reading came from, and by which rule, when it was taken
    /// from an earlier image or a carried line instead of being recognised.
    pub reused_from: Option<Reused>,
}

/// What one frame gave: its lines in reading order, and whether more were found than kept.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameReading {
    /// The lines kept, at most the caller's limit.
    pub lines: Vec<FrameLine>,
    /// True when the frame held more lines than the limit.
    pub truncated: bool,
    /// How many of the frame's lines took a reading by [`LineReuse::Similar`],
    /// the dropped ones included: a line past the limit, or whose reading was
    /// unsure or empty, is in no other count, though its text may have changed.
    pub similar: usize,
}

/// Reads `frame`: its text lines in reading order, at most `max_lines`, with
/// nothing reused.
///
/// # Errors
///
/// [`ReadError`] when a step fails; nothing partial is returned for the frame.
pub fn read_frame(
    inference: &mut impl Inference,
    frame: &RgbImage,
    dictionary: &Dictionary,
    settings: &DetectionSettings,
    max_lines: usize,
) -> Result<FrameReading, ReadError> {
    read_frame_reusing(
        inference,
        frame,
        dictionary,
        settings,
        max_lines,
        &mut LineCache::default(),
        0,
    )
}

/// Reads `frame`, image `image` of its run, as [`read_frame`] does, except that
/// a line image already in `cache` takes that reading, and under
/// [`LineReuse::Similar`] a line that looks unchanged from the image read last
/// takes that line's reading; each line the recogniser reads is added to
/// `cache` under this image, and the frame's lines are held for the next.
///
/// # Errors
///
/// [`ReadError`] when a step fails; nothing partial is returned for the frame.
/// The lines recognised before the failure stay in `cache`: each is a whole
/// recognition of its own line image.
pub fn read_frame_reusing(
    inference: &mut impl Inference,
    frame: &RgbImage,
    dictionary: &Dictionary,
    settings: &DetectionSettings,
    max_lines: usize,
    cache: &mut LineCache,
    image: usize,
) -> Result<FrameReading, ReadError> {
    let (input, scale) = detection_input(frame, settings).map_err(ReadError::Detection)?;
    let map = inference
        .run(Model::Detector, &input)
        .map_err(ReadError::Inference)?;
    let boxes = detected_boxes(&map, &scale, settings).map_err(ReadError::Detection)?;
    let mut lines = Vec::new();
    let mut found = 0_usize;
    let mut by_similarity = 0_usize;
    let mut held = Vec::new();
    for detected in &boxes {
        let line = line_image(frame, detected).map_err(ReadError::Recognition)?;
        let digest = line_digest(&line);
        // The upright crop, compared as the measurement compared it; only
        // `similar` needs it.
        let crop = if cache.reuse == LineReuse::Similar {
            Some(
                frame
                    .cropped(detected.rect)
                    .map_err(|_| ReadError::Recognition(RecognitionError::InvalidBox))?,
            )
        } else {
            None
        };
        let identical = cache.readings.get(&digest).cloned();
        // Compared only when no identical reading exists.
        let similar = match (&identical, &crop) {
            (None, Some(crop)) => cache.similar(detected.rect, crop).cloned(),
            _ => None,
        };
        let (reading, rule) = if let Some(cached) = identical {
            (cached, LineReuse::Identical)
        } else if let Some(source) = &similar {
            // Not kept under `digest`: a similar reading is not this line
            // image's own, and identical reuse must stay exact. Counted here,
            // before any line is dropped.
            by_similarity += 1;
            (source.reading.clone(), LineReuse::Similar)
        } else {
            let tensor = recognition_input(&[&line]).map_err(ReadError::Recognition)?;
            let output = inference
                .run(Model::Recognizer, &tensor)
                .map_err(ReadError::Inference)?;
            let (text, confidence) = decode_batch(&output, 1, dictionary)
                .map_err(ReadError::Recognition)?
                .into_iter()
                .next()
                .ok_or(ReadError::Recognition(RecognitionError::InvalidOutput))?;
            let fresh = Cached {
                text,
                cut: false,
                confidence,
                origin: Origin::Image(image),
            };
            cache.readings.insert(digest, fresh.clone());
            (fresh, LineReuse::Identical)
        };
        let reused_from = match reading.origin {
            Origin::Image(origin) if origin == image => None,
            from => Some(Reused { from, rule }),
        };
        if let Some(crop) = crop {
            // A line held for the next image keeps the crop its reading was
            // recognised on, so small changes cannot add up frame by frame.
            let source_crop = match (rule, similar) {
                (LineReuse::Similar, Some(source)) => source.source_crop,
                _ => crop,
            };
            held.push(Held {
                rect: detected.rect,
                source_crop,
                reading: reading.clone(),
            });
        }
        if reading.confidence < MIN_CONFIDENCE || reading.text.trim().is_empty() {
            continue;
        }
        found += 1;
        if lines.len() == max_lines {
            continue;
        }
        let cut = reading.cut || reading.text.chars().count() > MAX_LINE_CHARACTERS;
        let text = if reading.text.chars().count() > MAX_LINE_CHARACTERS {
            reading.text.chars().take(MAX_LINE_CHARACTERS).collect()
        } else {
            reading.text
        };
        lines.push(FrameLine {
            line: ReadLine {
                rect: detected.rect,
                text,
                confidence: reading.confidence,
            },
            cut,
            digest,
            reused_from,
        });
    }
    if cache.reuse == LineReuse::Similar {
        cache.held = held;
    }
    Ok(FrameReading {
        truncated: found > lines.len(),
        lines,
        similar: by_similarity,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use proptest::prelude::{ProptestConfig, prop_assert, prop_assert_eq, proptest};

    use super::{
        Carried, FrameReading, Inference, InferenceError, LineCache, LineReuse, Model, Origin,
        Reused, read_frame, read_frame_reusing,
    };
    use crate::{
        detection::DetectionSettings, image::RgbImage, recognition::Dictionary, tensor::Tensor,
    };

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// A stand-in runtime: a detector that marks fixed blocks of the map as text, and a
    /// recogniser that answers each line in turn from a script.
    pub(crate) struct Scripted {
        pub(crate) blocks: Vec<(usize, usize, usize, usize)>,
        pub(crate) lines: Vec<(Vec<usize>, f32)>,
        pub(crate) next: usize,
        pub(crate) fail: Option<Model>,
    }

    impl Inference for Scripted {
        fn run(&mut self, model: Model, input: &Tensor) -> Result<Tensor, InferenceError> {
            if self.fail == Some(model) {
                return Err(InferenceError { model });
            }
            match model {
                Model::Detector => text_map(&self.blocks, input),
                Model::Recognizer => {
                    let batch = input.shape().first().copied().unwrap_or(0);
                    let classes = 5;
                    let steps = 4;
                    let mut data = Vec::new();
                    for _ in 0..batch {
                        let (indices, probability) = self
                            .lines
                            .get(self.next)
                            .cloned()
                            .unwrap_or((Vec::new(), 0.0));
                        self.next += 1;
                        for step in 0..steps {
                            let mut row = vec![0.0; classes];
                            let index = indices.get(step).copied().unwrap_or(0);
                            if let Some(slot) = row.get_mut(index) {
                                *slot = if index == 0 { 1.0 } else { probability };
                            }
                            data.extend(row);
                        }
                    }
                    Tensor::new(vec![batch, steps, classes], data)
                        .map_err(|_| InferenceError { model })
                }
            }
        }
    }

    /// A detection map that marks `blocks` (left, top, right, bottom) as text.
    fn text_map(
        blocks: &[(usize, usize, usize, usize)],
        input: &Tensor,
    ) -> Result<Tensor, InferenceError> {
        let model = Model::Detector;
        let [_, _, height, width] = input.shape() else {
            return Err(InferenceError { model });
        };
        let mut data = vec![0.0_f32; height * width];
        for &(left, top, right, bottom) in blocks {
            for y in top..=bottom.min(height - 1) {
                for x in left..=right.min(width - 1) {
                    if let Some(slot) = data.get_mut(y * width + x) {
                        *slot = 0.95;
                    }
                }
            }
        }
        Tensor::new(vec![1, 1, *height, *width], data).map_err(|_| InferenceError { model })
    }

    /// A runtime whose recogniser answers from its input alone, as the real one
    /// does: each step's class is taken from a fold of the input's bits, so equal
    /// line images read the same and others most likely do not. It counts the
    /// recogniser's runs.
    struct Deterministic {
        blocks: Vec<(usize, usize, usize, usize)>,
        recognised: usize,
    }

    impl Inference for Deterministic {
        fn run(&mut self, model: Model, input: &Tensor) -> Result<Tensor, InferenceError> {
            match model {
                Model::Detector => text_map(&self.blocks, input),
                Model::Recognizer => {
                    self.recognised += 1;
                    let seed = input.data().iter().fold(0_u32, |folded, value| {
                        folded.wrapping_mul(31).wrapping_add(value.to_bits())
                    });
                    let (steps, classes) = (4, 5);
                    let mut data = Vec::with_capacity(steps * classes);
                    for step in 0..steps {
                        let class = 1 + usize::try_from((seed >> (step * 3)) % 3).unwrap_or(0);
                        let mut row = vec![0.0; classes];
                        if let Some(slot) = row.get_mut(class) {
                            *slot = 0.9;
                        }
                        data.extend(row);
                    }
                    Tensor::new(vec![1, steps, classes], data).map_err(|_| InferenceError { model })
                }
            }
        }
    }

    /// Three line blocks, the first two of the same size.
    pub(crate) const BLOCKS: [(usize, usize, usize, usize); 3] = [
        (100, 100, 300, 120),
        (100, 200, 300, 220),
        (100, 300, 500, 330),
    ];

    /// A frame of grey 200 whose blocks are filled with `fills`.
    pub(crate) fn painted(fills: [u8; 3]) -> Result<RgbImage, Box<dyn std::error::Error>> {
        let side = 736;
        let mut pixels = vec![200_u8; side * side * 3];
        for (&(left, top, right, bottom), fill) in BLOCKS.iter().zip(fills) {
            for y in top..=bottom {
                for x in left..=right {
                    for channel in 0..3 {
                        if let Some(slot) = pixels.get_mut((y * side + x) * 3 + channel) {
                            *slot = fill;
                        }
                    }
                }
            }
        }
        Ok(RgbImage::new(side, side, pixels)?)
    }

    fn reading_with(
        runtime: &mut Deterministic,
        frame: &RgbImage,
        cache: &mut LineCache,
        image: usize,
    ) -> Result<FrameReading, Box<dyn std::error::Error>> {
        let dictionary = Dictionary::from_lines("a\nb\nc\n")?;
        Ok(read_frame_reusing(
            runtime,
            frame,
            &dictionary,
            &DetectionSettings::PP_OCR_V5,
            256,
            cache,
            image,
        )?)
    }

    fn texts(reading: &FrameReading) -> Vec<(String, u32, bool)> {
        reading
            .lines
            .iter()
            .map(|line| {
                (
                    line.line.text.clone(),
                    line.line.confidence.to_bits(),
                    line.cut,
                )
            })
            .collect()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// The reuse rule: a line image already read takes a reading equal to
        /// the one a fresh recognition gives, whether it was read earlier in the
        /// run or carried over from the run before, and the recogniser does not
        /// run on it again.
        #[test]
        fn a_reused_reading_equals_a_fresh_one(fills in proptest::array::uniform3(0_u8..=255)) {
            let frame = painted(fills).map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
            let fail = |error: Box<dyn std::error::Error>| proptest::test_runner::TestCaseError::fail(error.to_string());
            let mut fresh_runtime = Deterministic { blocks: BLOCKS.to_vec(), recognised: 0 };
            let fresh = reading_with(&mut fresh_runtime, &frame, &mut LineCache::default(), 0).map_err(fail)?;

            let mut runtime = Deterministic { blocks: BLOCKS.to_vec(), recognised: 0 };
            let mut cache = LineCache::default();
            let first = reading_with(&mut runtime, &frame, &mut cache, 0).map_err(fail)?;
            let recognised = runtime.recognised;
            let again = reading_with(&mut runtime, &frame, &mut cache, 1).map_err(fail)?;
            prop_assert_eq!(texts(&first), texts(&fresh));
            prop_assert_eq!(texts(&again), texts(&fresh));
            prop_assert_eq!(runtime.recognised, recognised);
            let from_first = Some(Reused { from: Origin::Image(0), rule: LineReuse::Identical });
            prop_assert!(again.lines.iter().all(|line| line.reused_from == from_first));

            let carried: Vec<Carried> = first.lines.iter().map(|line| Carried {
                digest: line.digest,
                text: line.line.text.clone(),
                cut: line.cut,
                confidence: line.line.confidence,
            }).collect();
            let mut next_run = Deterministic { blocks: BLOCKS.to_vec(), recognised: 0 };
            let carried_reading = reading_with(&mut next_run, &frame, &mut LineCache::new(LineReuse::Identical, &carried), 0).map_err(fail)?;
            prop_assert_eq!(texts(&carried_reading), texts(&fresh));
            prop_assert_eq!(next_run.recognised, 0);
            let from_carry = |reused: Option<Reused>| reused.is_some_and(|reused| matches!(reused.from, Origin::Carry(_)) && reused.rule == LineReuse::Identical);
            prop_assert!(carried_reading.lines.iter().all(|line| from_carry(line.reused_from)));
        }
    }

    proptest! {
        // Each case reads up to four frames twice or three times; a few cases
        // keep the gate quick, and the frames step by under and over the
        // 32-level bound so that both rules are taken.
        #![proptest_config(ProptestConfig::with_cases(8))]

        /// Identical reuse is unchanged by asking for similar reuse: every line
        /// that was recognised or taken by `identical` reads as a fresh
        /// recognition of its own line image does, over any run of frames.
        #[test]
        fn identical_reuse_is_exact_in_either_mode(base in proptest::array::uniform3(0_u8..=255), steps in proptest::collection::vec(proptest::array::uniform3(0_u8..48), 1..4)) {
            let fail = |error: Box<dyn std::error::Error>| proptest::test_runner::TestCaseError::fail(error.to_string());
            let frames = stepped(base, &steps);
            for reuse in [LineReuse::Identical, LineReuse::Similar] {
                let readings = run_of(reuse, &[], &frames).map_err(fail)?;
                for (fills, reading) in frames.iter().zip(&readings) {
                    let fresh = fresh_texts(*fills).map_err(fail)?;
                    for (line, own) in reading.lines.iter().zip(&fresh) {
                        if line.reused_from.is_none_or(|reused| reused.rule == LineReuse::Identical) {
                            prop_assert_eq!(&line.line.text, own);
                        }
                    }
                }
            }
        }

        /// Similar reuse never applies under `identical`: no line names it, and
        /// every line reads as a fresh recognition does.
        #[test]
        fn similar_reuse_never_applies_under_identical(base in proptest::array::uniform3(0_u8..=255), steps in proptest::collection::vec(proptest::array::uniform3(0_u8..48), 1..4)) {
            let fail = |error: Box<dyn std::error::Error>| proptest::test_runner::TestCaseError::fail(error.to_string());
            let frames = stepped(base, &steps);
            let readings = run_of(LineReuse::Identical, &[], &frames).map_err(fail)?;
            for (fills, reading) in frames.iter().zip(&readings) {
                let fresh = fresh_texts(*fills).map_err(fail)?;
                let texts: Vec<String> = reading.lines.iter().map(|line| line.line.text.clone()).collect();
                prop_assert_eq!(texts, fresh);
                prop_assert_eq!(reading.similar, 0);
                prop_assert!(reading.lines.iter().all(|line| line.reused_from.is_none_or(|reused| reused.rule == LineReuse::Identical)));
            }
        }

        /// A reused reading always names an earlier image of the run or a
        /// carried line as its source, never its own image or a later one.
        #[test]
        fn a_reuse_names_an_earlier_image_or_a_carried_line(
            carried_fills in proptest::array::uniform3(0_u8..=255),
            base in proptest::array::uniform3(0_u8..=255),
            steps in proptest::collection::vec(proptest::array::uniform3(0_u8..48), 1..4),
        ) {
            let fail = |error: Box<dyn std::error::Error>| proptest::test_runner::TestCaseError::fail(error.to_string());
            let frames = stepped(base, &steps);
            let carried = carried_from(carried_fills).map_err(fail)?;
            for reuse in [LineReuse::Identical, LineReuse::Similar] {
                let readings = run_of(reuse, &carried, &frames).map_err(fail)?;
                for (image, reading) in readings.iter().enumerate() {
                    for line in &reading.lines {
                        match line.reused_from.map(|reused| reused.from) {
                            None => {}
                            Some(Origin::Image(earlier)) => prop_assert!(earlier < image),
                            Some(Origin::Carry(place)) => prop_assert!(place < carried.len()),
                        }
                    }
                }
            }
        }
    }

    /// The fills of a run of frames: `base`, then each frame `steps` levels on
    /// from the one before (wrapping), so neighbours differ by less or more
    /// than the 32 levels that change a pixel.
    fn stepped(base: [u8; 3], steps: &[[u8; 3]]) -> Vec<[u8; 3]> {
        let mut frames = vec![base];
        let mut fills = base;
        for step in steps {
            for (fill, by) in fills.iter_mut().zip(step) {
                *fill = fill.wrapping_add(*by);
            }
            frames.push(fills);
        }
        frames
    }

    /// `frames` (each [`painted`] with its fills) read in order as one run.
    fn run_of(
        reuse: LineReuse,
        carried: &[Carried],
        frames: &[[u8; 3]],
    ) -> Result<Vec<FrameReading>, Box<dyn std::error::Error>> {
        let mut runtime = Deterministic {
            blocks: BLOCKS.to_vec(),
            recognised: 0,
        };
        let mut cache = LineCache::new(reuse, carried);
        let mut readings = Vec::with_capacity(frames.len());
        for (image, fills) in frames.iter().enumerate() {
            readings.push(reading_with(
                &mut runtime,
                &painted(*fills)?,
                &mut cache,
                image,
            )?);
        }
        Ok(readings)
    }

    /// The texts a fresh recognition gives each line of the frame painted with `fills`.
    fn fresh_texts(fills: [u8; 3]) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let mut runtime = Deterministic {
            blocks: BLOCKS.to_vec(),
            recognised: 0,
        };
        let reading = reading_with(&mut runtime, &painted(fills)?, &mut LineCache::default(), 0)?;
        Ok(reading
            .lines
            .into_iter()
            .map(|line| line.line.text)
            .collect())
    }

    /// The lines of the frame painted with `fills`, as `VSift` would carry them.
    fn carried_from(fills: [u8; 3]) -> Result<Vec<Carried>, Box<dyn std::error::Error>> {
        let mut runtime = Deterministic {
            blocks: BLOCKS.to_vec(),
            recognised: 0,
        };
        let reading = reading_with(&mut runtime, &painted(fills)?, &mut LineCache::default(), 0)?;
        Ok(reading
            .lines
            .into_iter()
            .map(|line| Carried {
                digest: line.digest,
                text: line.line.text,
                cut: line.cut,
                confidence: line.line.confidence,
            })
            .collect())
    }

    #[test]
    fn a_line_that_looks_unchanged_takes_the_reading_only_when_asked() -> TestResult {
        // The first block moves 10 levels, under the 32 that change a pixel.
        let frames = [[40, 41, 90], [50, 41, 90]];
        let similar = run_of(LineReuse::Similar, &[], &frames)?;
        let rules: Vec<Option<Reused>> = similar
            .get(1)
            .map(|reading| reading.lines.iter().map(|line| line.reused_from).collect())
            .unwrap_or_default();
        let taken = Some(Reused {
            from: Origin::Image(0),
            rule: LineReuse::Similar,
        });
        let identical = Some(Reused {
            from: Origin::Image(0),
            rule: LineReuse::Identical,
        });
        assert_eq!(rules, vec![taken, identical, identical]);
        assert_eq!(
            similar
                .get(1)
                .and_then(|reading| reading.lines.first())
                .map(|line| &line.line.text),
            similar
                .first()
                .and_then(|reading| reading.lines.first())
                .map(|line| &line.line.text)
        );
        let exact = run_of(LineReuse::Identical, &[], &frames)?;
        assert_eq!(
            exact
                .get(1)
                .and_then(|reading| reading.lines.first())
                .map(|line| line.reused_from),
            Some(None),
            "under identical the changed line is recognised again"
        );
        Ok(())
    }

    /// The two frames read as one run under `similar`, each fresh line answered
    /// from `answers` in turn, at most `max_lines` kept.
    fn scripted_pair(
        frames: [[u8; 3]; 2],
        answers: Vec<(Vec<usize>, f32)>,
        max_lines: usize,
    ) -> Result<[FrameReading; 2], Box<dyn std::error::Error>> {
        let dictionary = Dictionary::from_lines("a\nb\nc\n")?;
        let mut runtime = Scripted {
            blocks: BLOCKS.to_vec(),
            lines: answers,
            next: 0,
            fail: None,
        };
        let mut cache = LineCache::new(LineReuse::Similar, &[]);
        let mut read = |fills, image| -> Result<FrameReading, Box<dyn std::error::Error>> {
            Ok(read_frame_reusing(
                &mut runtime,
                &painted(fills)?,
                &dictionary,
                &DetectionSettings::PP_OCR_V5,
                max_lines,
                &mut cache,
                image,
            )?)
        };
        let [first, second] = frames;
        Ok([read(first, 0)?, read(second, 1)?])
    }

    fn rules(reading: &FrameReading) -> Vec<Option<LineReuse>> {
        reading
            .lines
            .iter()
            .map(|line| line.reused_from.map(|reused| reused.rule))
            .collect()
    }

    #[test]
    fn a_line_that_looks_like_a_dropped_one_is_counted_and_not_written() -> TestResult {
        // The first line is read unsurely and the second as nothing. Both
        // change a little in the next frame, so both are dropped there too.
        let answers = vec![(vec![1], 0.3), (vec![0], 0.0), (vec![2], 0.9)];
        let [first, second] = scripted_pair([[40, 41, 90], [50, 51, 90]], answers, 10)?;
        assert_eq!((first.lines.len(), first.similar), (1, 0));
        assert_eq!(rules(&second), vec![Some(LineReuse::Identical)]);
        assert_eq!(second.similar, 2);
        assert!(!second.truncated);
        Ok(())
    }

    #[test]
    fn a_similar_line_past_the_limit_is_counted_and_not_written() -> TestResult {
        let answers = vec![(vec![1], 0.9), (vec![2], 0.9), (vec![3], 0.9)];
        let [first, second] = scripted_pair([[40, 41, 90], [40, 51, 90]], answers.clone(), 1)?;
        assert_eq!((first.truncated, first.similar), (true, 0));
        assert_eq!(rules(&second), vec![Some(LineReuse::Identical)]);
        assert_eq!((second.truncated, second.similar), (true, 1));
        // With room for it, the same line is written and counted once.
        let [_, second] = scripted_pair([[40, 41, 90], [40, 51, 90]], answers, 10)?;
        assert_eq!(
            rules(&second),
            vec![
                Some(LineReuse::Identical),
                Some(LineReuse::Similar),
                Some(LineReuse::Identical)
            ]
        );
        assert_eq!(second.similar, 1);
        Ok(())
    }

    #[test]
    fn small_changes_do_not_add_up_and_a_similar_reading_is_never_kept_as_identical() -> TestResult
    {
        // 40 to 60 to 80: each step is under 32 levels, the whole is not.
        let frames = [[40, 41, 90], [60, 41, 90], [80, 41, 90], [60, 41, 90]];
        let readings = run_of(LineReuse::Similar, &[], &frames)?;
        let first_line: Vec<Option<Reused>> = readings
            .iter()
            .map(|reading| reading.lines.first().and_then(|line| line.reused_from))
            .collect();
        assert_eq!(
            first_line,
            vec![
                None,
                Some(Reused {
                    from: Origin::Image(0),
                    rule: LineReuse::Similar
                }),
                None,
                // The second frame's line image again: its similar reading was
                // not kept under its key, so it is compared again, now with the
                // crop recognised on the third frame (20 levels away).
                Some(Reused {
                    from: Origin::Image(2),
                    rule: LineReuse::Similar
                }),
            ]
        );
        Ok(())
    }

    #[test]
    fn equal_line_images_in_one_frame_are_recognised_once() -> TestResult {
        let frame = painted([40, 40, 90])?;
        let mut runtime = Deterministic {
            blocks: BLOCKS.to_vec(),
            recognised: 0,
        };
        let reading = reading_with(&mut runtime, &frame, &mut LineCache::default(), 0)?;
        assert_eq!(reading.lines.len(), 3);
        assert_eq!(runtime.recognised, 2);
        assert!(reading.lines.iter().all(|line| line.reused_from.is_none()));
        assert_eq!(
            reading.lines.first().map(|line| line.digest),
            reading.lines.get(1).map(|line| line.digest)
        );
        Ok(())
    }

    #[test]
    fn a_different_line_image_is_recognised_again() -> TestResult {
        let mut runtime = Deterministic {
            blocks: BLOCKS.to_vec(),
            recognised: 0,
        };
        let mut cache = LineCache::default();
        reading_with(&mut runtime, &painted([40, 41, 90])?, &mut cache, 0)?;
        let before = runtime.recognised;
        let reading = reading_with(&mut runtime, &painted([40, 42, 90])?, &mut cache, 1)?;
        assert_eq!(runtime.recognised, before + 1);
        let origins: Vec<Option<Origin>> = reading
            .lines
            .iter()
            .map(|line| line.reused_from.map(|reused| reused.from))
            .collect();
        assert_eq!(
            origins,
            vec![Some(Origin::Image(0)), None, Some(Origin::Image(0))]
        );
        Ok(())
    }

    fn frame() -> Result<RgbImage, Box<dyn std::error::Error>> {
        Ok(RgbImage::new(736, 736, vec![200; 736 * 736 * 3])?)
    }

    fn read(
        scripted: &mut Scripted,
        max_lines: usize,
    ) -> Result<FrameReading, Box<dyn std::error::Error>> {
        let dictionary = Dictionary::from_lines("a\nb\nc\n")?;
        Ok(read_frame(
            scripted,
            &frame()?,
            &dictionary,
            &DetectionSettings::PP_OCR_V5,
            max_lines,
        )?)
    }

    #[test]
    fn a_frame_is_read_line_by_line_in_reading_order() -> TestResult {
        let mut scripted = Scripted {
            blocks: vec![(100, 100, 300, 120), (100, 200, 500, 230)],
            lines: vec![(vec![1, 2], 0.9), (vec![3, 3, 0, 3], 0.8)],
            next: 0,
            fail: None,
        };
        let reading = read(&mut scripted, 10)?;
        let texts: Vec<&str> = reading
            .lines
            .iter()
            .map(|line| line.line.text.as_str())
            .collect();
        // The narrower line is read first in its batch, but reading order is kept.
        assert_eq!(texts, vec!["ab", "cc"]);
        assert!(!reading.truncated);
        assert!(reading.lines.iter().all(|line| !line.cut));
        Ok(())
    }

    #[test]
    fn unsure_and_empty_lines_are_dropped_and_a_limit_is_reported() -> TestResult {
        let mut scripted = Scripted {
            blocks: vec![
                (100, 100, 300, 120),
                (100, 200, 500, 230),
                (100, 300, 400, 330),
            ],
            lines: vec![(vec![1], 0.3), (vec![0], 0.0), (vec![2], 0.9)],
            next: 0,
            fail: None,
        };
        let reading = read(&mut scripted, 10)?;
        assert_eq!(reading.lines.len(), 1);
        let mut limited = Scripted {
            blocks: vec![(100, 100, 300, 120), (100, 200, 500, 230)],
            lines: vec![(vec![1], 0.9), (vec![2], 0.9)],
            next: 0,
            fail: None,
        };
        let reading = read(&mut limited, 1)?;
        assert_eq!(reading.lines.len(), 1);
        assert!(reading.truncated);
        Ok(())
    }

    #[test]
    fn a_runtime_failure_fails_the_frame() {
        for model in [Model::Detector, Model::Recognizer] {
            let mut scripted = Scripted {
                blocks: vec![(100, 100, 300, 120)],
                lines: vec![(vec![1], 0.9)],
                next: 0,
                fail: Some(model),
            };
            assert!(read(&mut scripted, 10).is_err());
        }
    }
}
