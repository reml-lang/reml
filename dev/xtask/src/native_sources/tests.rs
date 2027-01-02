use super::*;

#[test]
fn full_and_partial_imports_use_different_baselines() {
    let base = r#"
        origin = "repo"
        license = "BSD-3-Clause"
        revision = "revision"
        tree = "whole"
    "#;
    let full: Imported = toml::from_str(base).unwrap();
    assert_eq!(
        full.directory("libexample"),
        "libraries/native/libraries/libexample"
    );
    assert_eq!(full.baseline(), "whole");
    let partial: Imported = toml::from_str(&format!(
        "{base}\nsubset_tree = \"part\"\nvendor = \"skia\"\nlocal_tree = \"changed\""
    ))
    .unwrap();
    assert_eq!(partial.directory("reskia"), "libraries/vendor/skia/reskia");
    assert_eq!(partial.ledger("reskia"), "libraries/vendor/skia/sync.md");
    assert_eq!(partial.baseline(), "part");
    assert_eq!(partial.tree, "whole");
}

const NAME: &str = "libdraw";
const COPY: &str = "libraries/native/libraries/libdraw";
const UPSTREAM: &str = "libraries/libdraw";

fn commit(repo: &Path) -> Result<String> {
    git(repo, &["add", "-f", "."])?;
    git(
        repo,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--no-gpg-sign",
            "-qm",
            "fixture",
        ],
    )?;
    id(repo, "HEAD")
}

fn setup(parent: &Path) -> Result<Imported> {
    let native = parent.join("native");
    let root = parent.join("reml");
    for (repo, dir) in [(&native, UPSTREAM), (&root, COPY)] {
        fs::create_dir_all(repo.join(dir))?;
        git(repo, &["init", "-q", "--object-format=sha1"])?;
        fs::write(repo.join(dir).join("CMakeLists.txt"), "project(draw)\n")?;
        commit(repo)?;
    }
    git(&native, &["remote", "add", "origin", "example/native.git"])?;
    Ok(toml::from_str(&format!(
        r#"
        origin = "example/native.git"
        path = "libraries/libdraw"
        revision = "{}"
        tree = "{}"
        license = "MIT"
    "#,
        id(&native, "HEAD")?,
        id(&native, "HEAD:libraries/libdraw")?
    ))?)
}

fn registry(source: Imported) -> BTreeMap<String, Source> {
    BTreeMap::from([(NAME.to_owned(), Source::Imported(source))])
}

#[test]
fn path_must_match_the_library_and_exclude_subsets() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut source = setup(tmp.path())?;
    source.validate(NAME)?;
    for bad in [
        "",
        "libraries/libother",
        "/libraries/libdraw",
        "libraries/../libdraw",
        "libraries/libdraw/",
        "libraries/libdraw:tests",
        r"libraries\libdraw",
    ] {
        source.path = Some(bad.into());
        assert!(source.validate(NAME).is_err(), "{bad}");
    }
    source.path = Some(UPSTREAM.into());
    source.subset_tree = Some(source.tree.clone());
    assert!(source.validate(NAME).is_err());
    Ok(())
}

#[test]
fn upstream_requires_the_pinned_subtree_and_matching_checkout() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let parent = tmp.path();
    let root = parent.join("reml");
    let native = parent.join("native");
    let mut source = setup(parent)?;
    let file = native.join(UPSTREAM).join("CMakeLists.txt");
    fs::remove_file(file)?;
    let missing = commit(&native)?;
    source.check_upstream(&root, NAME, parent)?;
    source.tree = id(&native, "HEAD~1^{tree}")?;
    assert!(source.check_upstream(&root, NAME, parent).is_err());
    source.tree = id(&root, &format!("HEAD:{COPY}"))?;
    let pinned = std::mem::replace(&mut source.revision, missing);
    assert!(source.check_upstream(&root, NAME, parent).is_err());
    source.revision = pinned;
    let sources = registry(source);
    check(&root, &sources, Some(parent))?;
    git(
        &native,
        &["remote", "set-url", "origin", "other/native.git"],
    )?;
    assert!(check(&root, &sources, Some(parent)).is_err());
    fs::rename(native, parent.join(NAME))?;
    assert!(check(&root, &sources, Some(parent)).is_err());
    check(&root, &sources, None)
}

#[test]
fn local_changes_require_a_matching_tree_and_ledger() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let parent = tmp.path();
    let root = parent.join("reml");
    let mut source = setup(parent)?;
    let base = id(&root, "HEAD")?;
    assert!(patch(&root, &source, NAME, &base)?.is_empty());
    source.local_tree = Some(source.tree.clone());
    assert!(source.validate(NAME).is_err());
    source.local_tree = None;
    let sources = registry(source.clone());
    let file = root.join(COPY).join("pixels.c");
    fs::write(&file, "int test;\n")?;
    assert!(check(&root, &sources, None).is_err());
    commit(&root)?;
    assert!(check(&root, &sources, None).is_err());
    source.local_tree = Some(id(&root, &format!("HEAD:{COPY}"))?);
    assert!(patch(&root, &source, NAME, "HEAD").is_err());
    let diff = patch(&root, &source, NAME, &base)?;
    assert!(diff.starts_with(b"diff --git a/pixels.c b/pixels.c\n"));
    let sources = registry(source);
    assert!(check(&root, &sources, None).is_err());
    let ledger = root.join("libraries/native/sync/libdraw.md");
    fs::create_dir_all(ledger.parent().unwrap())?;
    fs::write(&ledger, "  \n")?;
    assert!(check(&root, &sources, None).is_err());
    fs::write(ledger, "DRAW-001")?;
    commit(&root)?;
    check(&root, &sources, Some(parent))?;
    fs::remove_file(file)?;
    assert!(check(&root, &sources, None).is_err());
    Ok(())
}

#[test]
fn legacy_and_shared_repositories_can_coexist() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let parent = tmp.path();
    let root = parent.join("reml");
    let mut sources = registry(setup(parent)?);
    let legacy = parent.join("libexample");
    let copy = root.join("libraries/native/libraries/libexample");
    fs::create_dir_all(&legacy)?;
    fs::create_dir_all(&copy)?;
    git(&legacy, &["init", "-q", "--object-format=sha1"])?;
    git(
        &legacy,
        &["remote", "add", "origin", "example/libexample.git"],
    )?;
    for dir in [&copy, &legacy] {
        fs::write(dir.join("CMakeLists.txt"), "project(example)\n")?;
    }
    commit(&root)?;
    let revision = commit(&legacy)?;
    let tree = id(&legacy, "HEAD^{tree}")?;
    sources.insert(
        "libexample".into(),
        toml::from_str(&format!(
            r#"
        origin = "example/libexample.git"
        revision = "{revision}"
        tree = "{tree}"
        license = "MIT"
    "#
        ))?,
    );
    check(&root, &sources, Some(parent))?;
    fs::remove_file(copy.join("CMakeLists.txt"))?;
    assert!(check(&root, &sources, None).is_err());
    Ok(())
}
