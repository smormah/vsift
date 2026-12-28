//! Every `FFmpeg` and `FFprobe` command `VSift` builds for a source forces its
//! input: `-protocol_whitelist file`, the closed list of decoders, then `-f`
//! with the source's own demuxer (`mov` or `matroska`), before `-i`.
//!
//! Why it matters: `FFmpeg` picks a demuxer by probing the file when `-f` is
//! absent, and the reviewed build links demuxers `VSift` never reviewed (the
//! `vapoursynth` one, added with the `0.2.4` re-pin, loads a script library at
//! run time; L-227 and the re-pin's component review rest on the same
//! arguments). A hostile file must not be able to choose its own demuxer, nor
//! reach `libaribb24`, the caption library the decoder list leaves out (L-227):
//! `FFmpeg` opens a decoder for every subtitle stream of an input, whatever the
//! command maps. The list itself is tested where it is written
//! (`src/ffmpeg_media/decoder_list.rs`).
//!
//! Why it reads the source. Four of the adapter's five commands are assembled inline in
//! the async methods that also run the provider (`probe`, `frame`,
//! `visual_samples`, `decode_pcm` in `ffmpeg_media.rs`; `evidence_request` in
//! `ffmpeg_media/evidence.rs`), so there is no builder to call without running
//! `FFmpeg`. The test reads the adapter's production code (each file up to its
//! `#[cfg(test)]` module) and holds every `"-i"` to the rule; it also counts
//! them, so a new command fails here until this test names it. The page join
//! (`page_acquisition.rs`) builds both of its inputs in one loop.

use std::{fs, path::Path};

use vsift_infrastructure::SourceContainer;

const MEDIA: &str = include_str!("../src/ffmpeg_media.rs");
const EVIDENCE: &str = include_str!("../src/ffmpeg_media/evidence.rs");
const PAGES: &str = include_str!("../src/page_acquisition.rs");
/// The decoder list, as the one place that adds it for the adapter writes it.
const DECODER_LIST: &str = "\"-codec_whitelist\", ALLOWED_DECODERS";

/// The production part of a source file, with every run of whitespace made one space.
fn production(source: &str) -> Result<String, String> {
    let end = source
        .find("\n#[cfg(test)]")
        .ok_or("the file has no test module marker")?;
    Ok(source[..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" "))
}

/// For each `"-i"`, the text of its command from the request that starts it.
fn commands(code: &str) -> Result<Vec<&str>, String> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(offset) = code[from..].find("\"-i\"") {
        let input = from + offset;
        let start = code[..input]
            .rfind("Self::request(")
            .ok_or("an input with no request before it")?;
        found.push(&code[start..input]);
        from = input + 4;
    }
    Ok(found)
}

/// The rule for one command; `Err` names what is wrong.
fn forces_its_input(command: &str) -> Result<(), String> {
    const WHITELIST: &str = "\"-protocol_whitelist\", \"file\"";
    const DEMUXER: &str = "\"-f\", source.container().demuxer()";
    const RESTRICTION: &str = "restrict_input(request, source)";
    let whitelist = command
        .find(WHITELIST)
        .ok_or("no -protocol_whitelist file")?;
    let first_format = command.find("\"-f\"").ok_or("no -f before -i")?;
    if !command[first_format..].starts_with(DEMUXER) {
        return Err("the first -f is not the source's demuxer".into());
    }
    if whitelist > first_format {
        return Err("-protocol_whitelist comes after -f".into());
    }
    let restriction = command
        .find(RESTRICTION)
        .ok_or("the input is not restricted to the listed decoders")?;
    if restriction > first_format {
        return Err("the decoder list comes after -f".into());
    }
    if command[first_format + 1..].contains("\"-f\"") {
        return Err("another -f between the demuxer and -i".into());
    }
    Ok(())
}

#[test]
fn every_source_input_is_forced_to_file_and_its_own_demuxer() -> Result<(), String> {
    let media = production(MEDIA)?;
    let evidence = production(EVIDENCE)?;
    let media_commands = commands(&media)?;
    let evidence_commands = commands(&evidence)?;
    // probe, frame, visual_samples and decode_pcm; evidence_request.
    assert_eq!(media_commands.len(), 4, "the inputs of ffmpeg_media.rs");
    assert_eq!(evidence_commands.len(), 1, "the inputs of evidence.rs");
    for command in media_commands.iter().chain(&evidence_commands) {
        forces_its_input(command).map_err(|problem| format!("{problem}: {command}"))?;
    }
    Ok(())
}

/// The files under `folder` whose production code names an input, by path from
/// `crates/`. Files that hold only tests are left out by their names.
fn files_with_an_input(
    folder: &Path,
    crates: &Path,
    found: &mut Vec<String>,
) -> Result<(), String> {
    for entry in fs::read_dir(folder).map_err(|error| error.to_string())? {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.is_dir() {
            files_with_an_input(&path, crates, found)?;
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("");
        let is_rust = path.extension().is_some_and(|extension| extension == "rs");
        if !is_rust || stem == "tests" || stem.ends_with("_tests") {
            continue;
        }
        let code = fs::read_to_string(&path).map_err(|error| error.to_string())?;
        let end = code.find("\n#[cfg(test)]\nmod ").unwrap_or(code.len());
        if code[..end].contains("\"-i\"") {
            let relative = path
                .strip_prefix(crates)
                .map_err(|error| error.to_string())?;
            found.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// No other production code opens an input, in any crate: a command added in a
/// new file fails here until it is held to the rule too.
#[test]
fn no_other_file_opens_an_input() -> Result<(), String> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("no crates folder")?;
    let mut found = Vec::new();
    for entry in fs::read_dir(crates).map_err(|error| error.to_string())? {
        let sources = entry.map_err(|error| error.to_string())?.path().join("src");
        if sources.is_dir() {
            files_with_an_input(&sources, crates, &mut found)?;
        }
    }
    found.sort();
    assert_eq!(
        found,
        [
            "vsift-infrastructure/src/ffmpeg_media.rs",
            "vsift-infrastructure/src/ffmpeg_media/evidence.rs",
            "vsift-infrastructure/src/page_acquisition.rs",
        ]
    );
    Ok(())
}

/// The shared restriction adds the decoder list for every container, before the
/// choice that is made for a MOV file only.
#[test]
fn the_shared_restriction_adds_the_decoder_list_unconditionally() -> Result<(), String> {
    let media = production(MEDIA)?;
    let start = media
        .find("fn restrict_input(")
        .ok_or("no restrict_input")?;
    let body = &media[start..];
    let list = body.find(DECODER_LIST).ok_or("no decoder list")?;
    let choice = body.find(" if ").ok_or("no container choice")?;
    assert!(list < choice, "the list must not depend on the container");
    assert_eq!(media.matches("-codec_whitelist").count(), 1);
    Ok(())
}

/// The page join has one input in its code, inside the loop over both files.
#[test]
fn both_inputs_of_the_page_join_are_forced_too() -> Result<(), String> {
    let pages = production(PAGES)?;
    assert_eq!(pages.matches("\"-i\"").count(), 1, "the inputs of the join");
    let input = pages.find("\"-i\"").ok_or("no input")?;
    let each = pages[..input]
        .rfind("for input in [video, audio] {")
        .ok_or("the inputs are not built in one loop")?;
    let command = &pages[each..input];
    let mut from = 0;
    for expected in [
        "\"-protocol_whitelist\", \"file\"",
        DECODER_LIST,
        "\"-f\", input.container.demuxer()",
        "if input.container == SourceContainer::IsoMedia",
    ] {
        from += command[from..]
            .find(expected)
            .ok_or_else(|| format!("no {expected} in its place: {command}"))?;
    }
    Ok(())
}

#[test]
fn the_rule_refuses_a_command_without_the_forced_input() {
    let good = "Self::request(x)? .with_arguments([\"-protocol_whitelist\", \"file\"]) \
                restrict_input(request, source) \
                .with_arguments([\"-f\", source.container().demuxer(), ";
    assert_eq!(forces_its_input(good), Ok(()));
    let no_decoder_list = good.replace("restrict_input(request, source)", "");
    assert!(forces_its_input(&no_decoder_list).is_err());
    let no_format = "Self::request(x)? .with_arguments([\"-protocol_whitelist\", \"file\"]) \
                     restrict_input(request, source) ";
    assert!(forces_its_input(no_format).is_err());
    let no_whitelist = "Self::request(x)? restrict_input(request, source) .with_arguments([\"-f\", source.container().demuxer(), ";
    assert!(forces_its_input(no_whitelist).is_err());
    let other_format = "Self::request(x)? .with_arguments([\"-protocol_whitelist\", \"file\"]) \
                        restrict_input(request, source) \
                        .with_arguments([\"-f\", \"vapoursynth\", ";
    assert!(forces_its_input(other_format).is_err());
    let overridden = "Self::request(x)? .with_arguments([\"-protocol_whitelist\", \"file\"]) \
                      restrict_input(request, source) \
                      .with_arguments([\"-f\", source.container().demuxer(), \"-f\", \"lavfi\", ";
    assert!(forces_its_input(overridden).is_err());
}

#[test]
fn the_source_demuxers_are_mov_and_matroska_only() {
    // Exhaustive: a new container fails to compile here until it is reviewed.
    for container in [SourceContainer::IsoMedia, SourceContainer::Matroska] {
        let expected = match container {
            SourceContainer::IsoMedia => "mov",
            SourceContainer::Matroska => "matroska",
        };
        assert_eq!(container.demuxer(), expected);
    }
}
