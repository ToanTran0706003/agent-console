use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::model::BranchPrefix;

pub const CREATURES: &[&str] = &[
    "nautilus",
    "seahorse",
    "starfish",
    "coral",
    "narwhal",
    "jellyfish",
    "octopus",
    "manta",
    "dolphin",
    "manatee",
    "cuttlefish",
    "anemone",
    "urchin",
    "triton",
    "nudibranch",
    "coelacanth",
    "oarfish",
    "beluga",
    "dugong",
    "porpoise",
    "stingray",
    "hammerhead",
    "wobbegong",
    "axolotl",
    "otter",
    "lionfish",
    "clownfish",
    "pufferfish",
    "tuna",
    "mackerel",
];

pub fn pick_creature(taken: &HashSet<String>, rng_seed: u64) -> String {
    for suffix in 1u64.. {
        let free: Vec<String> = CREATURES
            .iter()
            .map(|name| {
                if suffix == 1 {
                    (*name).to_string()
                } else {
                    format!("{name}-{suffix}")
                }
            })
            .filter(|name| !taken.contains(name))
            .collect();
        if !free.is_empty() {
            return free[(rng_seed % free.len() as u64) as usize].clone();
        }
    }
    unreachable!("a finite set cannot contain every suffixed creature name")
}

pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    for c in text.chars() {
        let c = match c {
            'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ'
            | 'ẩ' | 'ẫ' | 'ậ' | 'À' | 'Á' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Ằ' | 'Ắ' | 'Ẳ' | 'Ẵ' | 'Ặ'
            | 'Â' | 'Ầ' | 'Ấ' | 'Ẩ' | 'Ẫ' | 'Ậ' => 'a',
            'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' | 'È' | 'É' | 'Ẻ'
            | 'Ẽ' | 'Ẹ' | 'Ê' | 'Ề' | 'Ế' | 'Ể' | 'Ễ' | 'Ệ' => 'e',
            'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' | 'Ì' | 'Í' | 'Ỉ' | 'Ĩ' | 'Ị' => 'i',
            'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ'
            | 'ở' | 'ỡ' | 'ợ' | 'Ò' | 'Ó' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ồ' | 'Ố' | 'Ổ' | 'Ỗ' | 'Ộ'
            | 'Ơ' | 'Ờ' | 'Ớ' | 'Ở' | 'Ỡ' | 'Ợ' => 'o',
            'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' | 'Ù' | 'Ú' | 'Ủ'
            | 'Ũ' | 'Ụ' | 'Ư' | 'Ừ' | 'Ứ' | 'Ử' | 'Ữ' | 'Ự' => 'u',
            'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' | 'Ỳ' | 'Ý' | 'Ỷ' | 'Ỹ' | 'Ỵ' => 'y',
            'đ' | 'Đ' => 'd',
            other => other.to_ascii_lowercase(),
        };
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() == 40 {
            break;
        }
    }
    slug.trim_end_matches('-').to_string()
}

pub fn first_words(text: &str, n: usize) -> String {
    text.split_whitespace()
        .take(n)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn branch_name(prefix: &BranchPrefix, git_user: Option<&str>, slug: &str) -> String {
    let prefix = match prefix {
        BranchPrefix::None => String::new(),
        BranchPrefix::GitUsername => git_user.map(slugify).unwrap_or_default(),
        BranchPrefix::Custom(prefix) => prefix.clone(),
    };
    if prefix.is_empty() {
        slug.to_string()
    } else {
        format!("{prefix}/{slug}")
    }
}

pub fn unique_worktree_path(root: &Path, repo_name: &str, slug: &str) -> PathBuf {
    let repo = root.join(repo_name);
    let path = repo.join(slug);
    if !path.exists() {
        return path;
    }
    for suffix in 2u64.. {
        let path = repo.join(format!("{slug}-{suffix}"));
        if !path.exists() {
            return path;
        }
    }
    unreachable!("a finite directory cannot contain every suffixed worktree path")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BranchPrefix;
    use std::collections::HashSet;

    // S-CW-6
    #[test]
    fn slugify_vietnamese() {
        assert_eq!(slugify("Sửa lỗi Đơn hàng #42!"), "sua-loi-don-hang-42");
        assert_eq!(slugify("  a--b  "), "a-b");
    }
    // S-CW-6
    #[test]
    fn slugify_caps_at_40() {
        assert!(slugify(&"x".repeat(100)).len() <= 40);
        assert!(!slugify(&"ab ".repeat(30)).ends_with('-'));
    }
    #[test]
    fn slugify_empty_falls_back() {
        assert_eq!(slugify("🙂🙂"), "");
    }
    // S-CW-9
    #[test]
    fn first_words_takes_n() {
        assert_eq!(
            first_words("fix   the total rounding bug now", 4),
            "fix the total rounding"
        );
    }
    #[test]
    fn branch_name_prefixes() {
        assert_eq!(
            branch_name(&BranchPrefix::GitUsername, Some("Nguyễn Văn An"), "triton"),
            "nguyen-van-an/triton"
        );
        assert_eq!(
            branch_name(&BranchPrefix::GitUsername, None, "triton"),
            "triton"
        );
        assert_eq!(
            branch_name(&BranchPrefix::None, Some("x"), "triton"),
            "triton"
        );
        assert_eq!(
            branch_name(&BranchPrefix::Custom("feature".into()), None, "triton"),
            "feature/triton"
        );
    }
    #[test]
    fn pick_creature_avoids_taken_and_suffixes() {
        let taken: HashSet<String> = CREATURES.iter().map(|s| s.to_string()).collect();
        let n = pick_creature(&taken, 7);
        assert!(n.ends_with("-2") && CREATURES.contains(&&n[..n.len() - 2]));
        let none = HashSet::new();
        assert_eq!(pick_creature(&none, 7), pick_creature(&none, 7));
    }
    // S-CW-7
    #[test]
    fn unique_path_appends_suffix() {
        let d = tempfile::tempdir().unwrap();
        let p1 = unique_worktree_path(d.path(), "api", "triton");
        assert_eq!(p1, d.path().join("api").join("triton"));
        std::fs::create_dir_all(&p1).unwrap();
        assert_eq!(
            unique_worktree_path(d.path(), "api", "triton"),
            d.path().join("api").join("triton-2")
        );
    }
}
