# Online video: the opt-in platform qualification (#409)

Status (2026-12-30, for `0.5.0`): **real YouTube links have worked on Windows, and once in an Ubuntu 24.04
container. On macOS none was tried.** YouTube refuses hosted runners with a bot check, so what a hosted run shows is that
VSift installs yt-dlp and Deno and opens other public pages with them.

- **On Windows, through the yt-dlp 2026.12.12 and Deno 2.9.10 that VSift itself installs** (28 and 30 December 2026,
  ordinary network, development builds of `0.5.0`): YouTube videos, a YouTube Short, a TikTok video and an Instagram reel each
  opened on two machines, one of them a separate test machine. Sound and picture came apart and were joined for YouTube and for
  the Instagram reel. An Instagram post with several photos or videos does not open.
- **LinkedIn, on the same two machines:** one LinkedIn post opened on two Windows computers on 30 December 2026. Two tries on
  one of them on 28 December had failed: VSift refused the first as too long, and on the second yt-dlp, in the same version,
  could not read the page. That is two of four tries, so a LinkedIn link may or may not work.
- **YouTube on Windows, the first time:** on 2 November 2026, from an ordinary network: one NASA video, with a
  user-supplied yt-dlp 2026.08.19 and Deno 2.9.7, joined by the person's own FFmpeg (`joined: audio_video`, 97,793,603
  bytes). It was a one-off check, not a gate.
- **YouTube on macOS:** never tried.
- **YouTube on Linux:** one short video opened on 28 December 2026, in an Ubuntu 24.04 container on a Windows machine, through
  the pair VSift installs. It came as one file, so no pair was joined. The kernel was the container host's, so this is not a
  full Ubuntu machine. Hosted Ubuntu never got past the bot check (dispatch 41281919811).
- **Other real pages on hosted runners, through the yt-dlp and Deno that VSift itself installs:** seen on all three systems on
  28 December 2026. The list below had the same seven outcomes on each. An Internet Archive page of 831,074,170 bytes was
  fetched on each too, but not every time: some runs reached the time limit
  ([both](#on-three-systems-28-december-2026)).

This page names the public videos the qualification uses, with the licence of each, states what the hosted run saw, and
says what has not been seen. The record of each run is that run's artifact;
[L-209](../planning/known-limits.md#l-209) states what stays unseen. #409 stays open.

Online video on public pages is an optional component ([ADR 0028](../decisions/0028-online-sources.md)). The
ordinary tests never reach the network and use a fake yt-dlp. This qualification is the one place the page path
meets real sites, from a disposable hosted runner, dispatch-only, in the `Online links live` workflow. It uses no
token, credential, cookie or sign-in. A bot wall or a login wall is a result to record, never something to get round.

## How it runs

- **A plain dispatch** fetches one Internet Archive page through the pair VSift installs, on Ubuntu 24.04, Windows x64 and
  macOS arm64. On Windows and macOS the same page also goes through a yt-dlp that the run registers as a person's own.
  Before that, both fetch a small pinned file of the same site without yt-dlp. That step fails when the page's video could
  not arrive within the limit below at that file's speed. A fast small file does not show that the page's own file is served
  fast.
- **Limits:** each fetch has 15 minutes of VSift's own time (`--max-download-seconds 900`), and the test waits longer than
  that, so a slow site ends in VSift's typed answer. While a fetch runs, the log says every 15 seconds how many seconds have
  passed and how many bytes are on disk, and nothing else about the page. When the Internet Archive page runs out of time, the
  test fetches the page's own file directly, without yt-dlp, for a minute. It still fails, and says whether the site served
  that file slowly too or it came at least twice as fast without yt-dlp.
- **`qualify`:** dispatch `Online links live` with `qualify` set, once for a change to page fetching and at each re-pin of
  yt-dlp, beside the existing `youtube` input. On each of the three systems it installs the managed pair, then takes each
  page below through `ingest --url`. There is one record per system, kept for 90 days:
  `online-video-qualification-record-ubuntu-24.04-x64`, `-windows-x64` and `-macos-arm64`. Each holds the date, the
  system, the yt-dlp
  and runtime versions as `setup check` reports them, each page's outcome (fetched and how it was joined, or the typed
  reason), and `pair_seen`. It holds no link. The test fails only when VSift itself misbehaves (a link printed, an
  untyped failure, the refusal case giving another reason), never because a site walled the runner.
- **`candidates`:** the information phase only, nothing downloaded. It reads up to eight page links with the pinned
  yt-dlp and phase 1's selection and says whether each offers a pair, one file or a refusal
  (`tools/online-video-qualification/search_formats.py`).
- **Only `joined: audio_video` counts as a real pair.** The `youtube` input's check also passes on the typed
  `bot_check`, so a pass there proves nothing about a pair.

## The named list

Every video here is short, public, and either the project's own choice of a public-domain work or carries a licence
that allows this use. The record holds no link with a token.

| Id | Video | Where | Licence |
| --- | --- | --- | --- |
| Q1 | NASA, "Watch NASA's Perseverance Rover Land on Mars!" | `https://www.facebook.com/NASA/videos/438313177583525/` | Public domain (US government work), per [NASA's media guidelines](https://www.nasa.gov/nasa-brand-center/images-and-media/); the site's terms apply |
| Q2 | NASA, "What is #Artemis? The twin sister of Apollo" | `https://www.facebook.com/NASA/videos/645832639583660/` | The same |
| Q3 | Blender, "Blender 4.0 - Reel" (85 s) | `https://video.blender.org/videos/watch/ac71efff-5e26-440b-8c38-dd1f5b598e02` | Attribution (CC BY), as the instance states |
| Q4 | "A Year (and a half) of Continuwuity" (527 s) | `https://media.ccc.de/v/matrix-conference-2026-99063-a-year-and-a-half-of-continuwuity` | CC BY-SA 4.0, as the site states |
| Q5 | "Editing basics - watchlists" (136 s), the real-media set's RM01 | `https://commons.wikimedia.org/wiki/File:Editing_basics_-_watchlists.webm` | CC BY-SA 3.0, [the file's page](https://commons.wikimedia.org/wiki/File:Editing_basics_-_watchlists.webm) |
| Q6 | NASA video page `nhq20230118armd01` | `https://www.nasa.gov/video-detail/nhq20230118armd01` | Public domain (US government work), per NASA's media guidelines |
| R1 | Blender Showreels, a playlist page (the refusal case) | `https://video.blender.org/w/p/cQ4v4uoPbLdnhFrqsEx69m` | Attribution (CC BY), as the instance states |

The list is also the test's: `LISTED` in `crates/vsift-cli/tests/link_live.rs`. A change to one is a change to both.

## The search for a real pair of streams (2026-11-02)

Dispatch 41446335179 (Ubuntu 24.04, yt-dlp 2026.08.19, the information phase only, nothing downloaded; head
`cd6212a9`) read Q1 to Q6 with phase 1's arguments, selection and live filter, which a unit test keeps equal to
`page_acquisition.rs`. **No page offered a separate audio stream next to a video stream** over https:

| Id | Verdict | What phase 1 selected, and what the page offers |
| --- | --- | --- |
| Q1 | Refused | The extractor could not parse the page (`Cannot parse data`); no formats |
| Q2 | One file | Format `hd`, https mp4. Offered: combined https mp4 (2) and one video-only https mp4, with no audio-only stream to pair it with |
| Q3 | One file | `1080p-1`, https mp4, 19,555,969 bytes. Offered: combined https mp4 (4) and HLS (2) |
| Q4 | One file | `eng-h264-hd`, https mp4, 142,606,336 bytes. Offered: combined mp4 (2) and webm (4); audio-only only as mp3 and opus, which the selection does not take |
| Q5 | One file | `source`, https webm, 6,192,962 bytes. Offered: combined https webm (3) and one video-only mov |
| Q6 | A playlist | The generic reader found a list of entries on the page, not one video |

An earlier search (run 41442126342, head `25814685`) used arguments that differ from phase 1's: it kept
`--max-downloads` and a live filter that drops a site reporting no status, so its verdicts were defaults and are void.
Only its lists of offered formats counted, and they agree with the table above.

YouTube, the one site that does serve separate streams, met a bot wall from a hosted runner on 2026-11-01 (dispatch
41281919811); it is not searched again here.

## What the qualification run saw

Dispatch 41444797025 (2026-11-02, head `ebe5dde5`, Ubuntu 24.04), through the managed pair `yt-dlp-2026.08.19-linux-x86_64`
and `deno-2.9.7-x86_64-linux-gnu`. The record is that run's artifact `online-video-qualification-record` (90 days);
`pair_seen` is `false` (a hosted run) and `problems` is empty. An earlier dispatch (41443956829) failed on a wrong path in the test
itself, before it read any page, and is not a result.

| Id | Outcome | What it shows |
| --- | --- | --- |
| Q1 | Refused as `extractor_broken` | The extractor could not parse the page (the same text the search saw); the typed refusal is the right one |
| Q2 | Fetched, `single_file`, 139,724 bytes | A 3.28-second clip on a social site, through yt-dlp: the one file the site offers, no audio stream apart |
| Q3 | Fetched, `single_file`, 19,555,969 bytes | A PeerTube instance: a combined mp4 |
| Q4 | Fetched, `single_file`, 142,625,911 bytes | media.ccc.de: a combined mp4 |
| Q5 | Refused as `http_status` | The site answers VSift's own first request with an HTTP error, so the link never reaches yt-dlp, although yt-dlp read this same page in the search (the real-media set records that this site refuses the tool's own requests). The refusal is typed, but VSift refuses a page yt-dlp could have fetched; whether to change that is a question for the planner, not settled here |
| Q6 | Refused as `playlist` | The generic reader found a list of entries on the page, not one video |
| R1 | Refused as `playlist` | The playlist case the qualification requires, from a real page |

Seen, then: a page fetched through the managed pair on three sites and written as one file; four typed refusals
from real pages (`extractor_broken`, `http_status`, `playlist` twice); no link in any output. Not seen from a hosted runner: a pair.

## On three systems, 28 December 2026

**The list.** Dispatch 52321249485 (head `3814ff5e`) read it on Ubuntu 24.04, Windows x64 and macOS arm64, through VSift's own
yt-dlp 2026.12.12 and Deno 2.9.10. The outcomes and byte counts are the same on all three. `pair_seen` is `false` and
`problems` is empty in each record. Two pages changed since 2 November:

- **Q1** is refused as `login_required` (it was `extractor_broken`).
- **Q5** is fetched, `single_file`, 6,192,962 bytes (it was refused as `http_status`): the site now answers VSift's own first
  request. The question whether VSift should go on to yt-dlp after an HTTP error stays open.

Q2, Q3 and Q4 were fetched with the byte counts of the table above, and Q6 and R1 refused as `playlist`.

**The Internet Archive page** (831,074,170 bytes, one file), in four runs of the same day:

| Run | System | yt-dlp | Result |
| --- | --- | --- | --- |
| 52321213784 | Ubuntu | VSift's own | Fetched in under 64 s, with the install |
| 52321213784 | Windows | Registered by the run | Fetched in 112.7 s |
| 52321213784 | Windows | VSift's own | Fetched in 194.6 s, with the install |
| 52321213784 | macOS | Both, one after the other | **Failed:** no answer in 20 minutes, twice |
| 52340427919 | Ubuntu | VSift's own | **Failed:** `deadline` after 901.3 s, with about 334 MB fetched |
| 52340499493 | Ubuntu | VSift's own | Fetched in 243.7 s |
| 52340499493 | macOS | Registered, then VSift's own | Fetched in 315.3 s and 311.3 s |
| 52340499493 | Windows | Registered, then VSift's own | **Failed:** `deadline` after 15 minutes, twice, with about 270 MB and 267 MB fetched |
| 52351242542 | Ubuntu | VSift's own | Fetched in 109.3 s |

In run 52321213784 the test stopped VSift after 20 minutes, before VSift's own limit, so that log does not say how far macOS
had come. Since then each fetch has 15 minutes of VSift's own time and the log says how far it is.

**The site's speed varied from under 0.4 to more than 13 MB/s on one day; why these runs were slow is not known.**

- In the failed Windows run, the same site also served a small file slowly without yt-dlp, at 0.31 MB/s.
- In run 52351242542, the site served a small file at about 0.35 MB/s without yt-dlp, while the page arrived fast through
  yt-dlp. Which server the slow page downloads used was not recorded.

## Not run, and why

| Case | Why it was not run | The fake's test that covers it |
| --- | --- | --- |
| A private video | No public private page exists; reaching one needs a sign-in, which is never used | `what_may_not_be_fetched_is_refused_with_its_reason` (`ytdlp_info.rs`), the `private` case; `every_phrase_gives_its_typed_reason_and_is_not_echoed` (`page_acquisition.rs`) |
| A sign-in page | The same: a page that asks for a login is reached only by one with an account | The `needs_auth`, `premium_only` and `subscriber_only` cases of the same test, and the login phrases |
| A DRM-protected page | No public page is known to a hosted runner that reports DRM without a sign-in | The `Drm` phrases of `YTDLP_PHRASES` in the phrase test |
| A real pair of streams, from a hosted runner | A hosted runner meets YouTube's bot check; see below | `separate_streams_are_joined_and_an_unlisted_id_is_not_kept` and `webm_streams_are_joined_as_matroska` (`page_acquisition.rs`), the verified FFmpeg joining the fake's two streams |

## The first real pair, 2 November 2026

Before 2 November 2026, joining separate audio and video had run only on the fake yt-dlp and on a local probe with a
made-up video. The only site known to serve separate streams over https, YouTube, refuses hosted runners with a bot
check (dispatch 41281919811 on 2026-11-01), and one search of six other pages on 2026-11-02 found none that offers an
audio stream apart from a video stream.

On 2026-11-02 the maintainer allowed one run of `a_nasa_youtube_page_is_joined_through_registered_tools` from an
ordinary network, on the project's own Windows machine. The information phase came first, with the same fixed
arguments and no cookies: the plan was a pair, video 401 (https mp4, 94,403,493 bytes) and audio 140 (https m4a,
3,320,152 bytes), 97,723,645 bytes in all, inside the 200 MB ceiling set for the run. The run then joined them once
with no retry (`joined: audio_video`, 97,793,603 bytes), through the pinned `yt-dlp.exe` 2026.08.19 and Deno 2.9.7
that the person supplied (both checked against their sizes and digests first) and the person's own FFmpeg. The
session closed, and the tools and logs were deleted.

It was a one-off check, not a gate, and it is not repeated without the maintainer's word. On 28 December 2026 pairs were
joined again on Windows, with other YouTube videos and with an Instagram reel. None of this says anything about YouTube on
macOS, where it was never tried, and no pair has been joined on Linux from a real page. The hosted
`youtube` input still passes on the typed `bot_check`, which proves nothing about a pair.
