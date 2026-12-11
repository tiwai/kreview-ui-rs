use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::cache::{BranchCache, CachedReview, FileStamps};
use crate::config::DbMode;
use crate::models::{Branch, CommitReview, Model, ReviewMetadata, Status};

pub struct ReviewDatabase {
    pub db_path: PathBuf,
}

impl ReviewDatabase {
    pub fn new(db_path: PathBuf) -> Self {
        ReviewDatabase { db_path }
    }

    pub fn load_models(&self) -> HashMap<String, Model> {
        let mut models = HashMap::new();
        if !self.db_path.exists() {
            return models;
        }

        if let Ok(entries) = fs::read_dir(&self.db_path) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    if name != "branches" && !name.starts_with('.') {
                        let desc_file = path.join("description");
                        let description = if desc_file.exists() {
                            fs::read_to_string(&desc_file)
                                .map(|s| s.trim().to_string())
                                .unwrap_or_else(|_| name.clone())
                        } else {
                            name.clone()
                        };

                        models.insert(
                            name.clone(),
                            Model {
                                id: name,
                                description,
                                available: false,
                            },
                        );
                    }
                }
            }
        }
        models
    }

    pub fn load_branch(&self, branch_name: &str) -> Result<Branch, String> {
        let branch_dir = self.db_path.join("branches").join(branch_name);
        if !branch_dir.exists() {
            return Err(format!("Branch directory not found: {:?}", branch_dir));
        }

        // Read commit list
        let list_file = branch_dir.join("list");
        if !list_file.exists() {
            return Err(format!(
                "Branch commit list file not found: {:?}",
                list_file
            ));
        }

        let list_content = fs::read_to_string(&list_file)
            .map_err(|e| format!("Failed to read list file: {}", e))?;

        let mut commits = Vec::new();
        for line in list_content.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                if let Some(sha) = trimmed.split_whitespace().next() {
                    commits.push(sha.to_string());
                }
            }
        }

        // Available models
        let mut models = Vec::new();
        if let Ok(entries) = fs::read_dir(&branch_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    let filename = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    if !matches!(filename.as_str(), "list" | "last" | "missing")
                        && !filename.starts_with('.')
                    {
                        models.push(filename);
                    }
                }
            }
        }
        models.sort();

        Ok(Branch {
            name: branch_name.to_string(),
            commits,
            models,
        })
    }

    pub fn load_review(&self, model_id: &str, sha: &str) -> Option<ReviewMetadata> {
        if sha.len() < 2 {
            return None;
        }
        let prefix = &sha[0..2];
        let review_dir = self.db_path.join(model_id).join(prefix).join(sha);

        if !review_dir.exists() {
            return None;
        }

        Self::parse_review(model_id, &review_dir)
    }

    /// Parse the review stored in `review_dir` (no existence check of the dir itself).
    fn parse_review(model_id: &str, review_dir: &Path) -> Option<ReviewMetadata> {
        let metadata_file = review_dir.join("review-metadata.json");
        if !metadata_file.exists() {
            return None;
        }

        let content = fs::read_to_string(&metadata_file).ok()?;
        let mut metadata: ReviewMetadata = serde_json::from_str(&content).ok()?;

        // Correct/fill model ID if missing or different
        metadata.model = model_id.to_string();

        // Enforce internal consistency (e.g. issues_found == 0 => Severity::None)
        metadata.normalize();

        // Check for optional files
        metadata.has_pre_verification = review_dir.join("review-pre-verification.json").exists();
        metadata.has_verified_result = review_dir.join("verified-result.json").exists();
        metadata.has_fix_patches = review_dir.join("review-fix-patches.diff").exists();

        // Extract findings_downstream_only from pre-verification
        if metadata.has_pre_verification {
            let pre_verif_file = review_dir.join("review-pre-verification.json");
            if let Ok(pre_verif_content) = fs::read_to_string(pre_verif_file) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&pre_verif_content) {
                    if let Some(suse_upstream) = val.get("suse_upstream_verification") {
                        if let Some(downstream_only) = suse_upstream.get("findings_downstream_only")
                        {
                            metadata.findings_downstream_only =
                                downstream_only.as_u64().unwrap_or(0) as u32;
                        }
                    }
                }
            }
        }

        // Verified result is authoritative: count confirmed (non-pruned)
        // downstream-only findings there, overriding the pre-verification count.
        if metadata.has_verified_result {
            if let Ok(content) = fs::read_to_string(review_dir.join("verified-result.json")) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                    if let Some(findings) = val.get("findings").and_then(|f| f.as_array()) {
                        let n = findings
                            .iter()
                            .filter(|f| {
                                let st = f
                                    .get("upstream-status")
                                    .or_else(|| f.get("upstream_status"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let pruned = f.get("status").and_then(|v| v.as_str())
                                    == Some("pruned");
                                !pruned && st.replace('-', "_") == "downstream_only"
                            })
                            .count() as u32;
                        metadata.findings_downstream_only = n;
                    }
                }
            }
        }

        Some(metadata)
    }

    pub fn get_review_content(&self, model_id: &str, sha: &str, filename: &str) -> Option<String> {
        if sha.len() < 2 {
            return None;
        }
        let prefix = &sha[0..2];
        let file_path = self
            .db_path
            .join(model_id)
            .join(prefix)
            .join(sha)
            .join(filename);

        if !file_path.exists() {
            return None;
        }

        fs::read_to_string(file_path).ok()
    }

    #[cfg(test)]
    pub fn load_commit_reviews(
        &self,
        sha: &str,
        models: &[String],
        mode: DbMode,
    ) -> CommitReview {
        let found = models
            .iter()
            .filter_map(|m| self.load_review(m, sha).map(|r| (m.clone(), r)))
            .collect();
        Self::build_commit_review(sha, found, mode)
    }

    /// Assemble a `CommitReview` from the reviews found, given in model order.
    fn build_commit_review(
        sha: &str,
        found: Vec<(String, ReviewMetadata)>,
        mode: DbMode,
    ) -> CommitReview {
        let mut reviews = HashMap::new();
        let mut subject = String::new();
        let mut author = String::new();
        let mut suse_commit = None;
        let mut upstream_commit = None;
        let mut tree_commit = None;

        for (model_id, metadata) in found {
            if subject.is_empty() {
                subject = metadata.subject.clone();
                author = metadata.author.clone();
                suse_commit = metadata.suse_commit.clone();
                tree_commit = metadata.tree_commit.clone();
                upstream_commit = metadata.upstream_commit.clone();
            }
            reviews.insert(model_id, metadata);
        }

        // Normalize: `suse_commit` is the kernel-source commit and
        // `tree_commit` is the expanded-tree commit, whatever the mode.
        match mode {
            DbMode::Tree => tree_commit = Some(sha.to_string()),
            DbMode::Ksource => suse_commit = Some(sha.to_string()),
        }

        CommitReview {
            sha: sha.to_string(),
            subject,
            author: author.clone(),
            committer: author,
            suse_commit,
            tree_commit,
            upstream_commit,
            reviews,
            status: Status::Unread,
        }
    }

    /// SHAs of `wanted` that have a directory under `model_id`, found with one
    /// `readdir` per prefix directory instead of probing each SHA.
    fn scan_existing_reviews(&self, model_id: &str, wanted: &HashSet<&str>) -> HashSet<String> {
        let mut found = HashSet::new();
        let Ok(prefixes) = fs::read_dir(self.db_path.join(model_id)) else {
            return found;
        };
        for prefix in prefixes.flatten() {
            if prefix.file_name().len() != 2 {
                continue;
            }
            let Ok(entries) = fs::read_dir(prefix.path()) else {
                continue;
            };
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if wanted.contains(name) {
                        found.insert(name.to_string());
                    }
                }
            }
        }
        found
    }

    /// Cached equivalent of calling `load_commit_reviews` for every SHA.
    ///
    /// Entries of `cache` whose file stamps are unchanged are reused as is;
    /// everything else is parsed again.  `cache` is updated to match the
    /// result.  Returns the commits that have at least one review, plus
    /// whether the cache content changed.
    pub fn load_branch_reviews(
        &self,
        shas: &[String],
        models: &[String],
        mode: DbMode,
        cache: &mut BranchCache,
    ) -> (Vec<CommitReview>, bool) {
        let wanted: HashSet<&str> = shas.iter().map(|s| s.as_str()).collect();
        let existing: Vec<HashSet<String>> = models
            .iter()
            .map(|m| self.scan_existing_reviews(m, &wanted))
            .collect();

        let mut old = std::mem::take(&mut cache.reviews);
        let mut new = HashMap::with_capacity(old.len());
        let mut dirty = false;
        let mut commits = Vec::new();

        for sha in shas {
            if sha.len() < 2 {
                continue;
            }
            let mut found = Vec::new();
            for (model_id, exists) in models.iter().zip(&existing) {
                if !exists.contains(sha) {
                    continue;
                }
                let dir = self.db_path.join(model_id).join(&sha[0..2]).join(sha);
                let stamps = FileStamps::of_dir(&dir);
                if !stamps.has_metadata() {
                    continue;
                }
                let key = BranchCache::review_key(model_id, sha);
                let entry = match old.remove(&key) {
                    Some(e) if e.stamps == stamps => e,
                    _ => {
                        let Some(meta) = Self::parse_review(model_id, &dir) else {
                            dirty = true;
                            continue;
                        };
                        dirty = true;
                        CachedReview::new(stamps, &meta)
                    }
                };
                found.push((model_id.clone(), entry.to_metadata()));
                new.insert(key, entry);
            }
            if !found.is_empty() {
                commits.push(Self::build_commit_review(sha, found, mode));
            }
        }

        // Anything left in `old` has vanished from the branch/models.
        dirty |= !old.is_empty();
        cache.reviews = new;
        (commits, dirty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Severity;

    fn write_meta(root: &std::path::Path, sha: &str, extra: &str) {
        let dir = root.join("m1").join(&sha[..2]).join(sha);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("review-metadata.json"),
            format!(
                r#"{{"sha":"{}","subject":"s","author":"a","upstream-commit":"u1",{}"issues-found":0}}"#,
                sha, extra
            ),
        )
        .unwrap();
    }

    #[test]
    fn test_db_modes_normalize_commits() {
        let root = std::env::temp_dir().join(format!("kreview-dbmode-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write_meta(&root, "aa11", r#""tree-commit":"bb22","#);
        write_meta(&root, "cc33", r#""suse-commit":"dd44","#);
        let db = ReviewDatabase::new(root.clone());
        let models = vec!["m1".to_string()];

        let k = db.load_commit_reviews("aa11", &models, DbMode::Ksource);
        assert_eq!(k.suse_commit.as_deref(), Some("aa11"));
        assert_eq!(k.tree_commit.as_deref(), Some("bb22"));

        let t = db.load_commit_reviews("cc33", &models, DbMode::Tree);
        assert_eq!(t.suse_commit.as_deref(), Some("dd44"));
        assert_eq!(t.tree_commit.as_deref(), Some("cc33"));
        let _ = std::fs::remove_dir_all(&root);
    }

    fn tmp_root(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("kreview-cache-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    fn load_cached(
        db: &ReviewDatabase,
        shas: &[&str],
        cache: &mut BranchCache,
    ) -> (Vec<CommitReview>, bool) {
        let shas: Vec<String> = shas.iter().map(|s| s.to_string()).collect();
        let models = vec!["m1".to_string()];
        db.load_branch_reviews(&shas, &models, DbMode::Tree, cache)
    }

    #[test]
    fn test_cached_load_matches_uncached() {
        let root = tmp_root("eq");
        write_meta(&root, "aa11", r#""tree-commit":"bb22","#);
        write_meta(&root, "cc33", "");
        let db = ReviewDatabase::new(root.clone());
        let models = vec!["m1".to_string()];
        let mut cache = BranchCache::new("tree");
        let (got, dirty) = load_cached(&db, &["aa11", "cc33", "ee55"], &mut cache);
        assert!(dirty);
        assert_eq!(got.len(), 2, "commit without review is skipped");
        for c in &got {
            let want = db.load_commit_reviews(&c.sha, &models, DbMode::Tree);
            assert_eq!(c.subject, want.subject);
            assert_eq!(c.tree_commit, want.tree_commit);
            assert_eq!(c.upstream_commit, want.upstream_commit);
            assert_eq!(c.reviews["m1"].issues_found, want.reviews["m1"].issues_found);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_cache_warm_reuse_and_invalidation() {
        let root = tmp_root("inv");
        write_meta(&root, "aa11", "");
        let db = ReviewDatabase::new(root.clone());
        let mut cache = BranchCache::new("tree");
        let (_, dirty) = load_cached(&db, &["aa11"], &mut cache);
        assert!(dirty);

        // Unchanged: nothing re-parsed, cache clean.  Poison the cached subject
        // to prove the entry is reused rather than re-read.
        cache.reviews.get_mut("m1/aa11").unwrap().meta.subject = "cached".into();
        let (got, dirty) = load_cached(&db, &["aa11"], &mut cache);
        assert!(!dirty);
        assert_eq!(got[0].subject, "cached");

        // In-place rewrite with a different size is detected.
        let meta = root.join("m1/aa/aa11/review-metadata.json");
        let text = std::fs::read_to_string(&meta).unwrap().replace(r#""subject":"s""#, r#""subject":"changed""#);
        std::fs::write(&meta, text).unwrap();
        let (got, dirty) = load_cached(&db, &["aa11"], &mut cache);
        assert!(dirty);
        assert_eq!(got[0].subject, "changed");

        // A newly added verified-result.json updates the derived fields.
        let dir = root.join("m1/aa/aa11");
        std::fs::write(
            dir.join("verified-result.json"),
            r#"{"findings":[{"upstream-status":"downstream-only"},{"upstream_status":"downstream_only","status":"pruned"}]}"#,
        )
        .unwrap();
        let (got, dirty) = load_cached(&db, &["aa11"], &mut cache);
        assert!(dirty);
        let r = &got[0].reviews["m1"];
        assert!(r.has_verified_result);
        assert_eq!(r.findings_downstream_only, 1);
        // ...and the derived fields survive a cache round trip.
        let f = root.join("cache.json");
        cache.save(&f);
        let mut loaded = BranchCache::load(&f, "tree").unwrap();
        let (got, dirty) = load_cached(&db, &["aa11"], &mut loaded);
        assert!(!dirty);
        let r = &got[0].reviews["m1"];
        assert!(r.has_verified_result);
        assert_eq!(r.findings_downstream_only, 1);
        assert!(BranchCache::load(&f, "ksource").is_none());

        // Removing the review drops the entry.
        std::fs::remove_dir_all(&dir).unwrap();
        let (got, dirty) = load_cached(&db, &["aa11"], &mut loaded);
        assert!(dirty);
        assert!(got.is_empty());
        assert!(loaded.reviews.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_corrupt_cache_file_is_ignored() {
        let root = tmp_root("bad");
        std::fs::create_dir_all(&root).unwrap();
        let f = root.join("c.json");
        std::fs::write(&f, "{not json").unwrap();
        assert!(BranchCache::load(&f, "tree").is_none());
        assert!(BranchCache::load(&root.join("nonexistent.json"), "tree").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_load_branch_ignores_missing_file() {
        let root = tmp_root("missing");
        let b = root.join("branches/br");
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("list"), "aa11\n").unwrap();
        std::fs::write(b.join("missing"), "aa11\n").unwrap();
        std::fs::write(b.join("m1"), "aa11\n").unwrap();
        let branch = ReviewDatabase::new(root.clone()).load_branch("br").unwrap();
        assert_eq!(branch.models, vec!["m1".to_string()]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_load_review_user_reported_commit_e28aaf225408() {
        let db_path = std::path::PathBuf::from("/home/tiwai/tmp/kreviews/db");
        if !db_path.exists() {
            return;
        }
        // The DB is keyed by kernel-source commit now; skip if this old
        // expanded-tree sha is absent.
        if !db_path
            .join("qwen3.8-27b/e2/e28aaf2254081dadc41dee2bc1f552273747c0aa")
            .exists()
        {
            return;
        }
        let db = ReviewDatabase::new(db_path);
        let rev = db
            .load_review("qwen3.8-27b", "e28aaf2254081dadc41dee2bc1f552273747c0aa")
            .expect("Must load review for e28aaf225408");
        assert_eq!(rev.issues_found, 0);
        assert_eq!(
            rev.issue_severity_score,
            Severity::None,
            "Severity must be normalized to None when issues_found is 0"
        );
    }
}

