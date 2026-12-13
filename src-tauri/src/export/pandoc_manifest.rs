pub const PANDOC_PINNED_VERSION: &str = "3.14";
pub const PANDOC_MIN_VERSION: (u32, u32, u32) = (3, 1, 2);
pub const PANDOC_MIN_VERSION_STR: &str = "3.1.2";
pub const PANDOC_SOURCE_URL: &str = "https://github.com/jgm/pandoc/releases/tag/3.14";
pub const PANDOC_LICENSE_TEXT: &str =
    include_str!("../../../THIRD_PARTY_LICENSES/PANDOC-GPL-2.0.txt");
pub const PANDOC_NOTICE_TEXT: &str =
    include_str!("../../../THIRD_PARTY_LICENSES/PANDOC-NOTICE.txt");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PandocArchiveKind {
    TarGz,
    Zip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PandocReleaseAsset {
    pub version: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub size_bytes: u64,
    pub archive_kind: PandocArchiveKind,
}

/// Returns the pinned upstream Pandoc release asset for the current target platform, if supported.
pub fn pinned_release_asset() -> Option<PandocReleaseAsset> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Some(PandocReleaseAsset {
            version: PANDOC_PINNED_VERSION,
            url: "https://github.com/jgm/pandoc/releases/download/3.14/pandoc-3.14-linux-amd64.tar.gz",
            sha256: "c5f4720cdefb3f7bdc5d07202ef579feef0d1370773c873804dd8fdaa8c4f1b8",
            size_bytes: 36_635_549,
            archive_kind: PandocArchiveKind::TarGz,
        })
    }

    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        Some(PandocReleaseAsset {
            version: PANDOC_PINNED_VERSION,
            url: "https://github.com/jgm/pandoc/releases/download/3.14/pandoc-3.14-windows-x86_64.zip",
            sha256: "0144b96e8c7b023fd382ec5ef5bdc475e873f1019d6fa72502492df2c9a94a3b",
            size_bytes: 43_614_099,
            archive_kind: PandocArchiveKind::Zip,
        })
    }

    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64")
    )))]
    {
        None
    }
}
