//! The decoders `FFmpeg` and `FFprobe` may open for a source: every one known
//! here except `libaribb24` (L-227; ADR 0012, note of 2026-12-24).
//!
//! `libaribb24` has two published records and no fix, and the builds `VSift`
//! installs on Linux and Windows link it. `FFmpeg` opens a decoder for every
//! subtitle stream while it reads an input's stream information, whatever the
//! command maps, so a file could reach that library if `FFmpeg` ever preferred
//! it to `libaribcaption`. `-codec_whitelist` is checked before a decoder's own
//! code runs, and it has no way to exclude one name, so the list names the
//! others.
//!
//! **It must not be narrower.** `FFprobe` opens a decoder for every stream and
//! fails when one is refused, so a decoder missing here is a file `VSift` can no
//! longer read. A person's own `FFmpeg` can have decoders this list has never
//! heard of; [`with_refused_decoders`] adds those for one more run.
//!
//! The option carries no stream specifier on purpose: `:s` would not cover a
//! Matroska track that declares another type with a caption codec.

use std::collections::BTreeSet;

/// The decoder no run may open.
const BLOCKED_DECODER: &str = "libaribb24";

/// The most decoders one second run adds: as many as a source has streams.
const MAX_ADDED_DECODERS: usize = super::MAX_STREAMS;

/// The longest decoder name taken from `FFmpeg`'s log.
const MAX_DECODER_NAME_BYTES: usize = 64;

/// The value of `-codec_whitelist` for every input `VSift` opens.
///
/// `FFmpeg` compares whole names, case included, with a decoder's run-time name
/// (`FFCodec.p.name`), which is not always the name it is declared by. The
/// groups together are the 609 decoders that `libavcodec/allcodecs.c` declares
/// at `6e8d120833`, the commit of this rehearsal's Linux and Windows builds, less
/// [`BLOCKED_DECODER`]. The P06 smokes and the macOS managed smoke compare the
/// list with what each pinned build's `-decoders` prints.
pub(crate) const ALLOWED_DECODERS: &str = concat!(
    // Decoders whose run-time name is the declared one: 519 were matched with
    // the `-decoders` output of an FFmpeg 9.0 build, and the other 11 (such as
    // `libopenh264`, which that build lacks) were read from their source files.
    "aac,aac_fixed,aac_latm,aasc,ac3,ac3_fixed,adpcm_4xm,adpcm_adx,adpcm_afc,",
    "adpcm_agm,adpcm_aica,adpcm_argo,adpcm_circus,adpcm_ct,adpcm_dtk,adpcm_ea,",
    "adpcm_ea_maxis_xa,adpcm_ea_r1,adpcm_ea_r2,adpcm_ea_r3,adpcm_ea_xas,",
    "adpcm_ima_acorn,adpcm_ima_alp,adpcm_ima_amv,adpcm_ima_apc,adpcm_ima_apm,",
    "adpcm_ima_citrix,adpcm_ima_cunning,adpcm_ima_dat4,adpcm_ima_dk3,adpcm_ima_dk4,",
    "adpcm_ima_ea_eacs,adpcm_ima_ea_sead,adpcm_ima_escape,adpcm_ima_hvqm2,",
    "adpcm_ima_hvqm4,adpcm_ima_iss,adpcm_ima_magix,adpcm_ima_moflex,adpcm_ima_mtf,",
    "adpcm_ima_oki,adpcm_ima_pda,adpcm_ima_qt,adpcm_ima_rad,adpcm_ima_smjpeg,",
    "adpcm_ima_ssi,adpcm_ima_wav,adpcm_ima_ws,adpcm_ima_xbox,adpcm_ms,adpcm_mtaf,",
    "adpcm_n64,adpcm_psx,adpcm_psxc,adpcm_rhetorex,adpcm_sanyo,adpcm_sbpro_2,",
    "adpcm_sbpro_3,adpcm_sbpro_4,adpcm_swf,adpcm_thp,adpcm_thp_le,adpcm_vima,",
    "adpcm_xa,adpcm_xmd,adpcm_yamaha,adpcm_zork,agm,ahx,aic,alac,alias_pix,",
    "als,amrnb,amrwb,amv,anm,ansi,anull,apac,ape,apng,aptx,aptx_hd,apv,",
    "arbc,argo,ass,asv1,asv2,atrac1,atrac3,atrac3al,atrac9,aura,aura2,av1,",
    "av1_amf,av1_cuvid,av1_qsv,avrn,avrp,avs,avui,bethsoftvid,bfi,",
    "binkaudio_dct,binkaudio_rdft,bintext,bitpacked,bmp,bmv_audio,bmv_video,",
    "bonk,brender_pix,c93,cavs,cbd2_dpcm,cdgraphics,cdtoons,cdxl,cfhd,cinepak,",
    "clearvideo,cljr,cllc,comfortnoise,cook,cpia,cri,cyuv,dca,dds,derf_dpcm,",
    "dfa,dfpwm,dirac,dnxhd,dolby_e,dpx,dsd_lsbf,dsd_lsbf_planar,dsd_msbf,",
    "dsd_msbf_planar,dsicinaudio,dsicinvideo,dss_sp,dst,dvaudio,dvbsub,dvdsub,",
    "dvvideo,dxa,dxtory,dxv,eac3,eacmv,eamad,eatgq,eatgv,eatqi,escape124,",
    "escape130,evrc,exr,fastaudio,ffv1,ffvhuff,fic,fits,flac,flashsv,",
    "flashsv2,flic,flv,fmvc,fraps,frwu,ftr,g2m,g723_1,g728,g729,gdv,gem,",
    "gif,gremlin_dpcm,gsm,gsm_ms,h261,h263,h263i,h263p,h264,h264_amf,",
    "h264_cuvid,h264_qsv,hap,hca,hcom,hdr,hevc,hevc_amf,hevc_cuvid,hevc_qsv,",
    "hq_hqa,hqx,huffyuv,hymt,iac,idf,ilbc,imc,imm4,imm5,imm6,indeo2,indeo3,",
    "indeo4,indeo5,interplay_dpcm,ipu,jacosub,jpeg2000,jpegls,jv,kgv1,kmvc,",
    "lagarith,lead,libaribcaption,libastcenc,libcodec2,libdav1d,libdavs2,",
    "libfdk_aac,libgsm,libgsm_ms,libilbc,libjxl,libjxl_anim,liblc3,libmpeghdec,",
    "libopencore_amrnb,libopencore_amrwb,libopenh264,libopus,librsvg,libspeex,",
    "libsvtjpegxs,libuavs3d,libvorbis,libxevd,loco,lscr,m101,mace3,mace6,",
    "magicyuv,mdec,media100,metasound,microdvd,mimic,misc4,mjpeg,mjpeg_cuvid,",
    "mjpeg_qsv,mjpegb,mlp,mmvideo,mobiclip,motionpixels,mp1,mp1float,mp2,",
    "mp2float,mp3,mp3adu,mp3adufloat,mp3float,mp3on4,mp3on4float,mpc7,mpc8,",
    "mpeg1_cuvid,mpeg1video,mpeg2_cuvid,mpeg2_qsv,mpeg2video,mpeg4,mpeg4_cuvid,",
    "mpegvideo,mpl2,msa1,mscc,msmpeg4v1,msmpeg4v2,msnsiren,msp2,msrle,mss1,",
    "mss2,msvideo1,mszh,mts2,mv30,mvc1,mvc2,mvdv,mvha,mwsc,mxpeg,nellymoser,",
    "notchlc,nuv,on2avc,opus,osq,paf_audio,paf_video,pam,pbm,pcm_alaw,",
    "pcm_bluray,pcm_dvd,pcm_dvda,pcm_f16le,pcm_f24le,pcm_f32be,pcm_f32le,",
    "pcm_f64be,pcm_f64le,pcm_lxf,pcm_mulaw,pcm_s16be,pcm_s16be_planar,pcm_s16le,",
    "pcm_s16le_planar,pcm_s24be,pcm_s24daud,pcm_s24le,pcm_s24le_planar,pcm_s32be,",
    "pcm_s32le,pcm_s32le_planar,pcm_s64be,pcm_s64le,pcm_s8,pcm_s8_planar,pcm_sga,",
    "pcm_u16be,pcm_u16le,pcm_u24be,pcm_u24le,pcm_u32be,pcm_u32le,pcm_u8,",
    "pcm_vidc,pcx,pdv,pfm,pgm,pgmyuv,pgssub,pgx,phm,photocd,pictor,pixlet,",
    "pjs,png,ppm,prores,prores_raw,prosumer,psd,ptx,qcelp,qdm2,qdmc,qdraw,",
    "qoa,qoi,qpeg,qtrle,r10k,r210,ralf,rasc,rawvideo,realtext,rka,rl2,",
    "roq_dpcm,rpza,rscc,rtv1,rv10,rv20,rv30,rv40,rv60,rw2,s302m,sami,sanm,",
    "sbc,scpr,screenpresso,sdx2_dpcm,sga,sgi,sgirle,sheervideo,shorten,",
    "simbiosis_imx,sipr,siren,smackaud,smc,smvjpeg,snow,sol_dpcm,sp5x,speedhq,",
    "speex,srgc,srt,ssa,stl,subrip,subviewer,subviewer1,sunrast,svq1,svq3,",
    "tak,targa,targa_y216,tdsc,text,theora,thp,tiertexseqvideo,tiff,tmv,",
    "truehd,truemotion1,truemotion2,truemotion2rt,truespeech,tscc2,tta,twinvq,",
    "txd,utvideo,v210,v210x,vb,vble,vbn,vc1,vc1_cuvid,vc1_qsv,vc1image,vcr1,",
    "vmdaudio,vmdvideo,vmix,vmnc,vnull,vorbis,vp3,vp4,vp5,vp6,vp6a,vp6f,",
    "vp7,vp8,vp8_cuvid,vp8_qsv,vp9,vp9_amf,vp9_cuvid,vp9_qsv,vplayer,vqc,vvc,",
    "vvc_qsv,wady_dpcm,wavarc,wavpack,wbmp,wcmv,webp,webp_anim,webvtt,",
    "wmalossless,wmapro,wmav1,wmav2,wmavoice,wmv1,wmv2,wmv3,wmv3image,wnv1,",
    "wrapped_avframe,ws_snd1,xan_dpcm,xan_wc3,xan_wc4,xbin,xbm,xface,xl,xma1,",
    "xma2,xpm,xsub,xwd,y41p,ylc,yop,yuv4,zerocodec,zlib,zmbv,",
    // Decoders whose run-time name differs from the declared one (`ccaption` is
    // `cc_dec`), each read from its own `.p.name`.
    "012v,4xm,8bps,8svx_exp,8svx_fib,acelp.kelvin,atrac3plus,atrac3plusal,",
    "binkvideo,camstudio,camtasia,cc_dec,g722,g726,g726le,hnm4video,idcinvideo,",
    "iff,interplayacm,interplayvideo,libaom-av1,libvpx,libvpx-vp9,",
    "libzvbi_teletextdec,mov_text,msmpeg4,real_144,real_288,roqvideo,smackvid,",
    "ultimotion,vqavideo,wavesynth,",
    // Decoders of one platform's own interface, whose names are built by a macro
    // in audiotoolboxdec.c (`_at`), mediacodecdec.c, mmaldec.c, ohdec.c
    // (`_ohcodec`), rkmppdec.c and v4l2_m2m_dec.c.
    "aac_at,aac_mediacodec,ac3_at,adpcm_ima_qt_at,alac_at,amr_nb_at,",
    "amrnb_mediacodec,amrwb_mediacodec,av1_mediacodec,eac3_at,gsm_ms_at,",
    "h263_v4l2m2m,h264_mediacodec,h264_mmal,h264_ohcodec,h264_rkmpp,h264_v4l2m2m,",
    "hevc_mediacodec,hevc_ohcodec,hevc_rkmpp,hevc_v4l2m2m,ilbc_at,mp1_at,mp2_at,",
    "mp3_at,mp3_mediacodec,mpeg1_v4l2m2m,mpeg2_mediacodec,mpeg2_mmal,",
    "mpeg2_v4l2m2m,mpeg4_mediacodec,mpeg4_mmal,mpeg4_v4l2m2m,pcm_alaw_at,",
    "pcm_mulaw_at,qdm2_at,qdmc_at,vc1_mmal,vc1_v4l2m2m,vp8_mediacodec,vp8_rkmpp,",
    "vp8_v4l2m2m,vp9_mediacodec,vp9_rkmpp,vp9_v4l2m2m,",
    // The name `libxevd` had up to FFmpeg 9.0, from that build's `-decoders`.
    "evc"
);

/// The list for one more run, when `diagnostics` of a failed run say `FFmpeg`
/// refused decoders this list does not name; `None` when there is nothing to
/// add.
///
/// One run names every such decoder, because `FFmpeg` goes on to the next
/// stream after a refusal. The text can hold words from the file itself, so a
/// name is taken only if it has a decoder name's characters, and never
/// [`BLOCKED_DECODER`]. A made-up name costs one run and allows nothing: it
/// names no decoder.
pub(super) fn with_refused_decoders(diagnostics: &[u8]) -> Option<String> {
    const BEFORE: &str = "Codec (";
    const AFTER: &str = ") not on whitelist";
    let text = String::from_utf8_lossy(diagnostics);
    let known: BTreeSet<&str> = ALLOWED_DECODERS.split(',').collect();
    let mut added = BTreeSet::new();
    for (start, _) in text.match_indices(BEFORE) {
        let rest = &text[start + BEFORE.len()..];
        let Some((name, _)) = rest.split_once(AFTER) else {
            break;
        };
        if is_decoder_name(name) && name != BLOCKED_DECODER && !known.contains(name) {
            added.insert(name);
        }
        if added.len() == MAX_ADDED_DECODERS {
            break;
        }
    }
    if added.is_empty() {
        return None;
    }
    let mut list = ALLOWED_DECODERS.to_owned();
    for name in added {
        list.push(',');
        list.push_str(name);
    }
    Some(list)
}

fn is_decoder_name(name: &str) -> bool {
    (1..=MAX_DECODER_NAME_BYTES).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `FFmpeg` logs for one refused decoder: the default logger cuts the
    /// line, which holds the whole list, at 1,024 bytes.
    fn refusal(name: &str) -> String {
        let mut line =
            format!("[{name} @ 0x55d0c0] Codec ({name}) not on whitelist '{ALLOWED_DECODERS}'");
        line.truncate(1_023);
        line.push('\n');
        line
    }

    #[test]
    fn the_list_names_every_known_decoder_once_and_never_the_blocked_one() {
        let names: Vec<&str> = ALLOWED_DECODERS.split(',').collect();
        let distinct: BTreeSet<&str> = names.iter().copied().collect();
        // 609 declared at 6e8d120833, less the blocked one, and one old name.
        assert_eq!(names.len(), 609);
        assert_eq!(distinct.len(), names.len(), "a name is listed twice");
        assert!(names.iter().all(|name| is_decoder_name(name)));
        assert!(!distinct.contains(BLOCKED_DECODER));
        assert!(!ALLOWED_DECODERS.contains(BLOCKED_DECODER));
    }

    #[test]
    fn the_list_names_the_decoders_of_the_reviewed_codecs_and_the_other_caption_library() {
        let names: BTreeSet<&str> = ALLOWED_DECODERS.split(',').collect();
        for name in [
            "h264",
            "hevc",
            "vp8",
            "libvpx",
            "vp9",
            "libvpx-vp9",
            "av1",
            "libdav1d",
            "libaom-av1",
            "mpeg4",
            "aac",
            "pcm_s16le",
            "pcm_f32le",
            "mp3",
            "mp3float",
            "opus",
            "libopus",
            "vorbis",
            "flac",
            "ac3",
            "prores",
            "mjpeg",
            "png",
            "mov_text",
            "subrip",
            "srt",
            "libaribcaption",
        ] {
            assert!(names.contains(name), "{name}");
        }
    }

    #[test]
    fn one_run_names_every_refused_decoder_and_all_are_added_at_once() {
        let log = [
            refusal("next_video"),
            refusal("next.audio-2"),
            refusal("next_video"),
        ]
        .concat();
        let list = with_refused_decoders(log.as_bytes());
        assert_eq!(
            list.as_deref()
                .and_then(|list| list.strip_prefix(ALLOWED_DECODERS)),
            Some(",next.audio-2,next_video")
        );
    }

    #[test]
    fn the_blocked_decoder_is_never_added() {
        assert_eq!(
            with_refused_decoders(refusal(BLOCKED_DECODER).as_bytes()),
            None
        );
        let log = [refusal(BLOCKED_DECODER), refusal("next_video")].concat();
        let list = with_refused_decoders(log.as_bytes());
        assert!(
            list.is_some_and(|list| list.split(',').all(|name| name != BLOCKED_DECODER)),
            "the second list must still leave the blocked decoder out"
        );
    }

    #[test]
    fn nothing_is_added_for_a_known_name_or_text_that_is_not_a_decoder_name() {
        let long = "x".repeat(MAX_DECODER_NAME_BYTES + 1);
        for name in [
            "h264",
            "",
            "a b",
            "next,libaribb24",
            "next\nvideo",
            "n\u{e9}xt",
            long.as_str(),
        ] {
            assert_eq!(
                with_refused_decoders(format!("Codec ({name}) not on whitelist 'x'").as_bytes()),
                None,
                "{name:?}"
            );
        }
        assert_eq!(with_refused_decoders(b"Codec (next_video"), None);
        assert_eq!(with_refused_decoders(b"\xff\xfe Invalid data"), None);
    }

    #[test]
    fn an_unfinished_message_does_not_hide_the_one_after_it() {
        let log = format!("title: Codec (\n{}", refusal("next_video"));
        assert!(with_refused_decoders(log.as_bytes()).is_some());
    }

    #[test]
    fn the_names_added_are_capped() {
        let log = (0..MAX_ADDED_DECODERS + 8)
            .map(|index| format!("Codec (made_up_{index}) not on whitelist 'x'\n"))
            .collect::<Vec<_>>()
            .concat();
        let added = with_refused_decoders(log.as_bytes())
            .map(|list| list.split(',').count() - ALLOWED_DECODERS.split(',').count());
        assert_eq!(added, Some(MAX_ADDED_DECODERS));
    }
}
