//! Persistent per-branch cache of parsed review metadata.
//!
//! Loading a big branch means probing and parsing tens of thousands of small
//! JSON files.  The cache keeps the parsed result, keyed by `model/sha`, and
//! validates every entry against the (mtime, size) stamps of the files it was
//! derived from, so in-place rewrites of the database are still noticed.
//! Git author/committer data is keyed by SHA and never goes stale.
//!
//! The cache is strictly best-effort: any failure to read or write it just
//! means a full rescan.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::models::ReviewMetadata;

/// Bump whenever the cached format or the way entries are derived changes.
pub const CACHE_VERSION: u32 = 1;

/// Files of a review directory that contribute to a cached entry.
pub const STAMPED_FILES: [&str; 4] = [
    "review-metadata.json",
    "review-pre-verification.json",
    "verified-result.json",
    "review-fix-patches.diff",
];

/// (mtime in ns since the epoch, size in bytes) of one file, `None` if absent.
pub type FileStamp = Option<(i64, u64)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct FileStamps(pub [FileStamp; 4]);

impl FileStamps {
    pub fn of_dir(dir: &Path) -> Self {
        let mut stamps = [None; 4];
        for (stamp, name) in stamps.iter_mut().zip(STAMPED_FILES) {
            *stamp = fs::metadata(dir.join(name)).ok().and_then(|m| {
                let mtime = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
                Some((mtime.as_nanos() as i64, m.len()))
            });
        }
        FileStamps(stamps)
    }

    pub fn has_metadata(&self) -> bool {
        self.0[0].is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedReview {
    pub stamps: FileStamps,
    pub meta: ReviewMetadata,
    // `#[serde(skip)]` on ReviewMetadata, hence stored explicitly.
    pub has_pre_verification: bool,
    pub has_verified_result: bool,
    pub has_fix_patches: bool,
    pub findings_downstream_only: u32,
}

impl CachedReview {
    pub fn new(stamps: FileStamps, meta: &ReviewMetadata) -> Self {
        CachedReview {
            stamps,
            meta: meta.clone(),
            has_pre_verification: meta.has_pre_verification,
            has_verified_result: meta.has_verified_result,
            has_fix_patches: meta.has_fix_patches,
            findings_downstream_only: meta.findings_downstream_only,
        }
    }

    /// The metadata with the derived fields restored.
    pub fn to_metadata(&self) -> ReviewMetadata {
        let mut m = self.meta.clone();
        m.has_pre_verification = self.has_pre_verification;
        m.has_verified_result = self.has_verified_result;
        m.has_fix_patches = self.has_fix_patches;
        m.findings_downstream_only = self.findings_downstream_only;
        m
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchCache {
    pub version: u32,
    pub db_mode: String,
    /// `model/sha` -> parsed review
    pub reviews: HashMap<String, CachedReview>,
    /// Repository the `git` section was collected from.
    pub git_repo: Option<PathBuf>,
    /// sha -> (author, committer); `None` if the repo doesn't know the commit.
    pub git: HashMap<String, Option<(String, String)>>,
}

impl BranchCache {
    pub fn new(db_mode: &str) -> Self {
        BranchCache {
            version: CACHE_VERSION,
            db_mode: db_mode.to_string(),
            reviews: HashMap::new(),
            git_repo: None,
            git: HashMap::new(),
        }
    }

    pub fn review_key(model: &str, sha: &str) -> String {
        format!("{}/{}", model, sha)
    }

    /// Cache file of a branch, `None` if no cache directory can be determined.
    pub fn path_for(db_path: &Path, branch: &str) -> Option<PathBuf> {
        let base = match std::env::var_os("XDG_CACHE_HOME") {
            Some(d) if !d.is_empty() => PathBuf::from(d),
            _ => PathBuf::from(std::env::var_os("HOME")?).join(".cache"),
        };
        let db = fs::canonicalize(db_path).unwrap_or_else(|_| db_path.to_path_buf());
        let sanitize = |s: &str| s.replace('/', "%");
        Some(
            base.join("kreview-ui")
                .join(sanitize(&db.to_string_lossy()))
                .join(format!("{}.json", sanitize(branch))),
        )
    }

    /// Load a cache file; `None` on any problem or version/mode mismatch.
    pub fn load(path: &Path, db_mode: &str) -> Option<Self> {
        let data = fs::read(path).ok()?;
        let cache: BranchCache = serde_json::from_slice(&data).ok()?;
        (cache.version == CACHE_VERSION && cache.db_mode == db_mode).then_some(cache)
    }

    /// Atomically write the cache; errors are ignored (best-effort).
    pub fn save(&self, path: &Path) {
        let _ = self.try_save(path);
    }

    fn try_save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        let data = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        let res = fs::write(&tmp, data).and_then(|_| fs::rename(&tmp, path));
        if res.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        res
    }
}
