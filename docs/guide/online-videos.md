# Online videos

VSift works on a video on your machine. From `0.3.0` it can also fetch one for you from a link, once, into the
session, and from then on everything works offline, as for a file. This page says what works with nothing extra,
what the optional part adds, how to add it and take it away, and what to keep in mind.

**The result:** an investigation of a video you only had a link to, or a clear answer why VSift could not fetch it,
with your local files untouched either way.

## What works with nothing extra

A direct `https://` link to the video file, one that ends in `.mp4`, `.mov`, `.mkv` or `.webm` or that downloads a
video when you open it, needs nothing more than VSift:

```console
vsift ingest --url <link>
```

VSift downloads it once into the session, with a limit of 4 GiB and 30 minutes (`--max-download-bytes` and
`--max-download-seconds` raise them). `--url -` reads the link from standard input, so a link with a private token
stays out of your shell history. The link is never stored: the session keeps only the host and a fingerprint of it
(`Fetched from:`).

In a terminal, VSift says that the download has started and after how long it stops it. It shows nothing more until the
video is there or the download has failed.

## What the optional part adds

**This part is a preview.** It works, but the two tools it uses have [known security issues](#security), and
VSift tells you so before it installs them.

A link to a video's **web page**, such as a video site's page, is not the video file. VSift refuses it
(`web_page`) unless a tool that can read such pages is set up: yt-dlp, with a JavaScript runtime that some sites
need to work (Deno). With it, the same command works:

```console
vsift ingest --url <the page's link>
```

VSift reads what the page offers, fetches one finished video of at most four hours, and joins separate sound and
picture when the site serves them apart. **It takes the largest picture up to 1080p** (since `0.5.0`), and a larger one
only when the site offers nothing smaller. So a 4K video arrives in a fraction of the size and time, but its smallest text
may be harder to read. To work with the full 4K picture, open the video file itself. Links that need a sign-in, links to a private or protected video, and links
to your own network never work, and a playlist or channel, a live stream and a video over four hours are refused.
Some sites do not say how long a video is. VSift fetches it all the same, and if it turns out to be over four hours, the
first command that looks into it says that the source is invalid.
An Instagram post with several photos or videos is not opened, even when one of them is a video: VSift then says `playlist`
or `extractor_broken`. Download the video and open the file.
When it fails, the answer says why
([troubleshooting](troubleshooting.md#source_fetch_failed-a-video-link-could-not-be-fetched)); your local files are
not affected.

## Security

As of 30 December 2026, the yt-dlp (2026.12.12) and the Deno (2.9.10) that VSift installs contain parts with published
security faults, and the newest release of neither tool had the fixes. We read this in public records and source
code; we did not try it.

- **yt-dlp:** a hostile site, or someone who can change your connection to it, could make yt-dlp fill your computer's
  memory ([L-326](../planning/known-limits.md#l-326)).
- **Deno,** which is used only for YouTube links: a successful attack could run code on your computer with your rights.
  The attacker would need control of YouTube's own script or of your encrypted connection to it. The records do not say
  that any of these faults has been used in an attack. VSift switches off a part of Deno where many such faults are
  (its just-in-time compilers). That lowers the risk and does not remove it
  ([L-327](../planning/known-limits.md#l-327)).

**What to do:** open only links from sites you trust. If you would rather not have the tools, don't add this part, or
[take it away](#take-it-away). Videos on your computer and direct links to a video file don't use them.

## Add it

Nothing here is installed unless you ask. If an AI assistant is setting VSift up for you, it should tell you about
this option and ask you first.

- **On Windows (x64), macOS on Apple silicon and Ubuntu 24.04 (x86-64), VSift installs and checks it for you**
  (until `0.5.0`, on Ubuntu only). It is two downloads, about 68 MB on Windows, 78 MB on macOS and 85 MB on Ubuntu:
  yt-dlp (GPL-3.0-or-later) and Deno (MIT). From the setup command:

  ```console
  vsift setup --include web-videos
  ```

  or, step by step, with a plan you read before you accept it:

  ```console
  vsift setup plan --profile desktop --include online_links --json > plan.json
  vsift setup install --plan plan.json --accept-plan <the plan digest>
  ```

  Both ways show the security note before anything is downloaded. With `vsift setup --unattended`, which asks nothing,
  the note is printed before the download starts; with `--json` it is in the `summary` that `vsift setup plan` gives.

  The core tools are installed first. If this part cannot be installed (a proxy that blocks its download, say), the
  core stays installed and ready, the result says only that online videos are not available and what to try, and
  you can run the same command again.
- **On any other system, or when you would rather use your own, you supply it.** VSift does not review a yt-dlp of
  yours. Install one yourself, and register it with its absolute path, and the JavaScript runtime it needs if you
  have one:

  ```console
  vsift setup configure yt-dlp --executable <absolute-path-to-yt-dlp>
  vsift setup configure js-runtime --executable <absolute-path-to-deno>
  vsift setup check
  ```

  Keeping a file you supplied current is yours to do. Sites change, and an old yt-dlp stops working with them.
  **Use yt-dlp 2026.10.26 or later:** its ready-made programs before that contain two components with security faults
  rated critical. A yt-dlp you registered is used instead of the one VSift installs, until you take its registration
  away, and `vsift setup check` starts it once to read its version (it does not start the one VSift installs).

`vsift setup check` has a line, "Web videos", that says whether it is available. It does not change whether your
setup for local videos is complete.

## Take it away

- **A part VSift installed:** `vsift setup remove yt_dlp` and `vsift setup remove js_runtime_deno`. Local
  investigation is as ready as before.
- **A part you supplied:** VSift only records its path and has no command that forgets it. Remove the file, or the
  registered paths with VSift's configuration folder (the [install guide](../operations/install.md#8-uninstall)
  names it); that folder also holds your other registered tools.

## What to keep in mind

- **Each site's terms apply.** Downloading a video may be against a site's terms, whoever asks for it. VSift is
  not a way round them, and it does not try to get past sign-ins or bot checks; a site that refuses is reported as
  refusing.
- **Sites change.** A page that worked can stop working until yt-dlp is updated. A newer yt-dlp comes only with a new
  release of VSift, and updating VSift does not replace the one you have. So update VSift, then run
  `vsift setup --include web-videos`: it shows what it would download and asks first. `vsift setup check` says when there
  is a newer one.
- **An organisation can leave it out.** VSift installs this part only when someone includes it, so a rollout that
  does not include `online_links` never has it, and the plan for a worker host does not offer it. A setting that
  forbids it even when asked is not in this release.
- **The link is not kept.** It is used to fetch the video from the site you named, through your network and proxy
  settings. The session keeps no copy of it, and no title, uploader or address of the video's format.
