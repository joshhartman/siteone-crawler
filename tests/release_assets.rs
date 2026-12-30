// The package managers download archives of a release: each has to be one that the release builds.

use std::collections::BTreeSet;
use std::path::Path;

use regex::Regex;

fn workflow(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".github/workflows")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn all(pattern: &str, text: &str) -> BTreeSet<String> {
    let pattern = Regex::new(pattern).unwrap();
    pattern.captures_iter(text).map(|found| found[1].to_string()).collect()
}

#[test]
fn published_archives_are_built_by_the_release() {
    let built = all(r"artifact_suffix: ([\w-]+)", &workflow("release.yml"));
    assert!(built.contains("linux-x64") && built.contains("win-x64"), "{built:?}");
    let publish = workflow("publish.yml");
    let loops = all(r"for SUFFIX in ([\w -]+);", &publish);
    let mut used: BTreeSet<String> = loops.iter().flat_map(|l| l.split(' ')).map(str::to_string).collect();
    used.extend(all(
        r"siteone-crawler-v[^/\s]+?-((?:linux|macos|win)-[\w-]+)\.(?:tar\.gz|zip)",
        &publish,
    ));
    assert!(used.contains("linux-arm64") && used.contains("win-arm64"), "{used:?}");
    let missing: Vec<&String> = used.difference(&built).collect();
    assert!(missing.is_empty(), "not built by release.yml: {missing:?}");
}
