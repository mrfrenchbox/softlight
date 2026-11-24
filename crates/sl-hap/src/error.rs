//! Why a HAP video or one of its frames cannot be read. Every message is
//! in French: the video player shows it to the user as it is.
//!
//! Built by every other module of the crate, on whatever thread opens the
//! video or decodes its frames (the player's decoding thread).

use std::fmt;

/// Why a video or a frame cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HapError {
    /// The file could not be read (missing, no access, disk error…).
    Io(String),
    /// Not a QuickTime (`.mov`) or MP4 file at all. The player should hand
    /// the file to ffmpeg, which knows other containers.
    NotAMovie,
    /// A QuickTime or MP4 file whose video is not HAP (H.264, ProRes…), or
    /// without any video track (`codec` is `None`). The player should hand
    /// the file to ffmpeg.
    NotHap {
        /// The four-letter code of the first video track, when there is one.
        codec: Option<String>,
    },
    /// A HAP flavour this crate does not read (HAP HDR, which ffmpeg does
    /// not read either), or a file layout it does not follow (compressed
    /// index, fragmented file, one track mixing several formats…).
    Unsupported {
        /// What is not supported, in French.
        what: String,
        /// True when ffmpeg may read the file: the player should try.
        try_ffmpeg: bool,
    },
    /// Width or height of zero, or above [`crate::MAX_DIMENSION`].
    BadSize {
        /// Width written in the file.
        width: u32,
        /// Height written in the file.
        height: u32,
    },
    /// Beyond one of the crate's limits (number of frames, size of the
    /// index, size of a frame). The text says which one.
    TooLarge(String),
    /// The file's structure is broken: inconsistent index tables, an atom
    /// that overflows its parent… The text gives the detail.
    Damaged(String),
    /// The file stops before its index or before the end of its first
    /// frame: an interrupted copy or recording. (A file cut later opens,
    /// and [`crate::VideoInfo::missing_frames`] counts what is lost.)
    Truncated,
    /// A frame number past the last frame.
    NoSuchFrame {
        /// The frame asked for, counted from 0.
        index: usize,
        /// How many frames the video has.
        count: usize,
    },
    /// One frame's HAP data cannot be decoded. The text gives the detail.
    BadFrame(String),
}

impl HapError {
    /// True when the player should try the file with ffmpeg instead of
    /// showing the error: it is not a HAP movie, or it is one whose layout
    /// this crate does not follow and ffmpeg may.
    pub fn wants_ffmpeg(&self) -> bool {
        matches!(
            self,
            Self::NotAMovie
                | Self::NotHap { .. }
                | Self::Unsupported {
                    try_ffmpeg: true,
                    ..
                }
        )
    }

    pub(crate) fn unsupported(what: &str, try_ffmpeg: bool) -> Self {
        Self::Unsupported {
            what: what.to_owned(),
            try_ffmpeg,
        }
    }

    pub(crate) fn io(error: &std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            Self::Truncated
        } else {
            Self::Io(error.to_string())
        }
    }

    pub(crate) fn damaged(detail: &str) -> Self {
        Self::Damaged(detail.to_owned())
    }

    pub(crate) fn bad_frame(detail: &str) -> Self {
        Self::BadFrame(detail.to_owned())
    }
}

impl fmt::Display for HapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "lecture de la vidéo impossible : {e}"),
            Self::NotAMovie => write!(f, "ce fichier n'est pas une vidéo QuickTime (.mov) ou MP4"),
            Self::NotHap { codec: Some(codec) } => {
                write!(f, "cette vidéo n'est pas en HAP (format « {codec} »)")
            }
            Self::NotHap { codec: None } => write!(f, "ce fichier ne contient aucune piste vidéo"),
            Self::Unsupported { what, .. } => write!(f, "{what} : pas pris en charge"),
            Self::BadSize { width, height } => write!(
                f,
                "taille d'image non prise en charge : {width} × {height} \
                 (de 1 à {max} pixels de côté)",
                max = crate::MAX_DIMENSION
            ),
            Self::TooLarge(what) => write!(f, "vidéo trop grande : {what}"),
            Self::Damaged(detail) => write!(f, "fichier vidéo abîmé : {detail}"),
            Self::Truncated => write!(
                f,
                "fichier vidéo incomplet : la fin manque (copie ou enregistrement interrompu ?)"
            ),
            Self::NoSuchFrame { index, count } => write!(
                f,
                "image n° {index} demandée, mais la vidéo n'a que {count} image(s)"
            ),
            Self::BadFrame(detail) => write!(f, "image HAP illisible : {detail}"),
        }
    }
}

impl std::error::Error for HapError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_that_are_not_hap_go_to_ffmpeg() {
        assert!(HapError::NotAMovie.wants_ffmpeg());
        assert!(
            HapError::NotHap {
                codec: Some("avc1".into())
            }
            .wants_ffmpeg()
        );
        assert!(HapError::NotHap { codec: None }.wants_ffmpeg());
        assert!(!HapError::Truncated.wants_ffmpeg());
        assert!(!HapError::damaged("x").wants_ffmpeg());
        // ffmpeg reads the layouts this crate leaves aside, not HAP HDR.
        let layout = HapError::unsupported("un index compressé", true);
        assert!(layout.wants_ffmpeg());
        assert!(!HapError::unsupported("le HAP HDR", false).wants_ffmpeg());
        assert_eq!(
            layout.to_string(),
            "un index compressé : pas pris en charge"
        );
    }

    #[test]
    fn messages_are_french_and_name_the_detail() {
        let text = HapError::NotHap {
            codec: Some("avc1".into()),
        }
        .to_string();
        assert_eq!(text, "cette vidéo n'est pas en HAP (format « avc1 »)");
        let text = HapError::BadSize {
            width: 9000,
            height: 10,
        }
        .to_string();
        assert!(
            text.contains("9000 × 10") && text.contains("8192"),
            "{text}"
        );
        let text = HapError::NoSuchFrame {
            index: 12,
            count: 10,
        }
        .to_string();
        assert!(text.contains("12") && text.contains("10"), "{text}");
    }

    #[test]
    fn an_early_end_of_file_reads_as_a_truncated_video() {
        let eof = std::io::Error::from(std::io::ErrorKind::UnexpectedEof);
        assert_eq!(HapError::io(&eof), HapError::Truncated);
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(matches!(HapError::io(&denied), HapError::Io(_)));
    }
}
