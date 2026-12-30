//! ONNX Runtime's usage data is switched off in every program that holds it
//! (L-325): the OCR runner's two runs and the speaker tool's run, each really
//! started under the supervisor. The install test's runs are in
//! `tests/p13_smoke_executor.rs`.
//!
//! Both stand-ins refuse to do anything without the switch. The first test
//! shows that they do, so the others cannot pass by a stand-in that no longer
//! looks.

mod support;

#[path = "support/stage_program.rs"]
mod stage_program;

use std::{env, fs, num::NonZeroU16, path::PathBuf, process::Command, time::Duration};

use vsift_application::{EngineReading, ScreenTextImage};
use vsift_domain::{FrameDimensions, MediaTime, SpeakerCount};
use vsift_infrastructure::{
    HostIsolation, OcrRunner, ProcessCancellation, ProcessWorkingDirectory, SherpaOnnxDiarizer,
    TrustedExecutable,
};

use support::PrivateStaging;

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Built<T> = Result<T, Box<dyn std::error::Error>>;

const OCR_STAND_IN: &str = env!("CARGO_BIN_EXE_vsift-ocr-stand-in");
const SPEAKER_STAND_IN: &str = env!("CARGO_BIN_EXE_vsift-smoke-fixture");
/// How a stand-in ends when its environment is not the reviewed one.
const REFUSED: Option<i32> = Some(65);

fn stage(staging: &PrivateStaging, program: &str, stem: &str) -> Built<PathBuf> {
    let path = staging
        .path()
        .join(format!("{stem}{}", env::consts::EXE_SUFFIX));
    stage_program::stage_program(program, &path)?;
    Ok(path)
}

#[test]
fn the_stand_ins_refuse_to_run_unless_usage_data_is_switched_off() -> TestResult {
    let tools = PrivateStaging::new("vsift-onnx-tools")?;
    for (program, stem, arguments) in [
        (OCR_STAND_IN, "ocr-good", ["describe"].as_slice()),
        (SPEAKER_STAND_IN, "ocr-good-smoke", ["describe"].as_slice()),
        (SPEAKER_STAND_IN, "diarizer-good", ["any.wav"].as_slice()),
    ] {
        let path = stage(&tools, program, stem)?;
        for value in [None, Some("0"), Some("")] {
            let mut command = Command::new(&path);
            command.args(arguments).env_clear();
            if let Some(value) = value {
                command.env("ORT_DISABLE_TELEMETRY", value);
            }
            assert_eq!(command.output()?.status.code(), REFUSED, "{stem} {value:?}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn both_runs_of_the_ocr_runner_switch_usage_data_off() -> TestResult {
    let tools = PrivateStaging::new("vsift-onnx-tools")?;
    let hand_over = PrivateStaging::new("vsift-onnx-hand-over")?;
    let runner = OcrRunner::new(
        TrustedExecutable::explicit(&stage(&tools, OCR_STAND_IN, "ocr-good")?)?,
        NonZeroU16::MIN,
        HostIsolation::ProcessOnly,
    );
    let build = runner.identity(ProcessCancellation::new()).await?;
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend_from_slice(&640_u32.to_be_bytes());
    png.extend_from_slice(&360_u32.to_be_bytes());
    png.extend_from_slice(b"Total");
    let images = [ScreenTextImage {
        png: &png,
        dimensions: FrameDimensions::new(640, 360)?,
        pts: 10,
    }];
    let readings = runner
        .read(
            &ProcessWorkingDirectory::new(hand_over.path())?,
            &build,
            &images,
            ProcessCancellation::new(),
        )
        .await?;
    assert!(matches!(readings.as_slice(), [EngineReading::Lines { .. }]));
    assert_eq!(
        hand_over.directory()?.entries()?.count(),
        0,
        "the hand-over files are removed after the run"
    );
    Ok(())
}

#[tokio::test]
async fn the_speaker_tools_run_switches_usage_data_off() -> TestResult {
    let tools = PrivateStaging::new("vsift-onnx-tools")?;
    let (segmentation, embedding) = (
        tools.path().join("segmentation.onnx"),
        tools.path().join("embedding.onnx"),
    );
    fs::write(&segmentation, b"fixture")?;
    fs::write(&embedding, b"fixture")?;
    // The stand-in answers for a file of the install test's shape only: a
    // 44-byte header and three seconds of 16 kHz 16-bit samples.
    let wave = tools.path().join("tone.wav");
    let mut bytes = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    bytes.resize(44 + 16_000 * 3 * 2, 0);
    fs::write(&wave, bytes)?;
    let diarizer = SherpaOnnxDiarizer::new(
        TrustedExecutable::explicit(&stage(&tools, SPEAKER_STAND_IN, "diarizer-good")?)?,
        &segmentation,
        &embedding,
        NonZeroU16::MIN,
        HostIsolation::ProcessOnly,
    )?;
    let turns = diarizer
        .run(
            &wave,
            MediaTime::from_micros(0),
            SpeakerCount::Automatic,
            Duration::from_secs(30),
            ProcessCancellation::new(),
        )
        .await?;
    assert!(turns.is_empty(), "the stand-in ran and heard nobody");
    Ok(())
}
