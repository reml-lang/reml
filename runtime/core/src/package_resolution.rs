//! オフラインの依存グラフを解決し、CLIとパッケージプロファイルで共有するロックを生成する。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::OnceLock;

use semver::{Op, Prerelease, Version, VersionReq};
use serde::{Deserialize, Serialize};

pub const LOCK_SCHEMA: &str = "reml.lock/1";
pub type Requirements = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageProfileSelection {
    pub profile_id: String,
    pub profile_version: u32,
    pub edition: String,
    pub reader_mode: String,
}

impl Default for LanguageProfileSelection {
    fn default() -> Self {
        Self::current().clone()
    }
}

impl LanguageProfileSelection {
    fn current() -> &'static Self {
        static CURRENT: OnceLock<LanguageProfileSelection> = OnceLock::new();
        CURRENT.get_or_init(|| {
            let profile = reml_contracts::canonical_language_profile::registry();
            Self {
                profile_id: profile.profile_id,
                profile_version: profile.version,
                edition: profile.edition,
                reader_mode: "default".into(),
            }
        })
    }

    pub fn validate_current(&self) -> Result<(), &'static str> {
        let current = Self::current();
        if self.profile_id != current.profile_id || self.profile_version != current.profile_version
        {
            return Err("language.profile.unsupported");
        }
        if self.reader_mode != current.reader_mode {
            return Err("language.profile.mode_invalid");
        }
        if self.edition.trim().is_empty() {
            return Err("language.profile.edition_invalid");
        }
        if self.edition != current.edition {
            return Err("language.profile.edition_unsupported");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedDependency {
    pub name: String,
    pub requirement: String,
    pub version: String,
    pub checksum: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<String>,
    #[serde(default)]
    pub language: LanguageProfileSelection,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: Requirements,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockFile {
    pub schema: String,
    #[serde(default)]
    pub language: LanguageProfileSelection,
    pub packages: Vec<ResolvedDependency>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_requirements: Option<Requirements>,
}

impl LockFile {
    pub fn requirements(&self) -> Requirements {
        self.root_requirements.clone().unwrap_or_else(|| {
            self.packages
                .iter()
                .map(|package| (package.name.clone(), package.requirement.clone()))
                .collect()
        })
    }

    pub fn canonical(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.schema != LOCK_SCHEMA {
            return Err(Error::InvalidLock);
        }
        let mut entries = BTreeMap::new();
        for entry in &self.packages {
            let version = Version::parse(&entry.version).map_err(|_| Error::InvalidLock)?;
            if !valid_package_name(&entry.name)
                || !valid_checksum(&entry.checksum)
                || VersionReq::parse(&entry.requirement).is_err()
                || entries
                    .insert(entry.name.as_str(), (entry, version))
                    .is_some()
            {
                return Err(Error::InvalidLock);
            }
        }
        let roots = self.requirements();
        let mut pending = vec![&roots];
        let mut reached = BTreeSet::new();
        while let Some(requirements) = pending.pop() {
            let parsed = parse_requirements(requirements).map_err(|_| Error::InvalidLock)?;
            for (package, requirement) in parsed {
                let (entry, version) = entries.get(package).ok_or(Error::InvalidLock)?;
                if !matches(&requirement, version) {
                    return Err(Error::InvalidLock);
                }
                if reached.insert(entry.name.as_str()) {
                    pending.push(&entry.dependencies);
                }
            }
        }
        if reached.len() != entries.len() {
            return Err(Error::InvalidLock);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct PackageIndex {
    pub packages: BTreeMap<String, Vec<Release>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub version: String,
    pub checksum: String,
    #[serde(default)]
    pub artifact: Option<String>,
    #[serde(default)]
    pub language: LanguageProfileSelection,
    #[serde(default)]
    pub dependencies: Requirements,
    #[serde(default)]
    pub yanked: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub max_candidates: usize,
    pub max_backtracks: usize,
    pub allow_prerelease: bool,
    pub allow_downgrade: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            max_candidates: 10_000,
            max_backtracks: 10_000,
            allow_prerelease: false,
            allow_downgrade: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct UpdateTarget<'a> {
    pub package: &'a str,
    pub requirement: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RequirementCause {
    pub required_by: Option<String>,
    pub requirement: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<RequirementSource>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RequirementSource {
    Update,
}

impl fmt::Display for RequirementCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.source == Some(RequirementSource::Update) {
            return write!(f, "update ({})", self.requirement);
        }
        match &self.required_by {
            Some(package) => write!(f, "{package} ({})", self.requirement),
            None => write!(f, "manifest ({})", self.requirement),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    pub package: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub reason: ChangeReason,
    pub requirements: Vec<RequirementCause>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeReason {
    Added,
    Removed,
    ExplicitUpdate,
    Constraints,
    AvailableReleases,
}

#[derive(Clone, Debug)]
pub struct Resolution {
    pub lock: LockFile,
    pub changes: Vec<Change>,
    pub search: SearchStats,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SearchStats {
    pub candidates_attempted: usize,
    pub backtracks: usize,
    pub max_candidates: usize,
    pub max_backtracks: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidPackage(String),
    InvalidRequirement(String),
    InvalidIndex(String),
    InvalidLanguage(&'static str),
    InvalidLock,
    ProfileMismatch,
    PackageNotFound(String),
    Conflict(String, Vec<RequirementCause>),
    DowngradeDenied(Change),
    LimitExceeded(&'static str),
    Timeout,
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidPackage(_) => "resolver.package.invalid",
            Self::InvalidRequirement(_) => "resolver.requirement.invalid",
            Self::InvalidIndex(_) => "resolver.offline_index.invalid",
            Self::InvalidLanguage(code) => code,
            Self::InvalidLock => "manifest.lock.invalid",
            Self::ProfileMismatch => "manifest.lock.language_profile_mismatch",
            Self::PackageNotFound(_) => "resolver.package.not_found",
            Self::Conflict(_, _) => "resolver.conflict",
            Self::DowngradeDenied(_) => "resolver.downgrade_permission_required",
            Self::LimitExceeded(_) => "resolver.limit_exceeded",
            Self::Timeout => "resolver.timeout",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())?;
        let write_requirements = |f: &mut fmt::Formatter<'_>, requirements: &[RequirementCause]| {
            for cause in requirements {
                write!(f, "; {cause}")?;
            }
            Ok(())
        };
        match self {
            Self::InvalidPackage(value)
            | Self::InvalidRequirement(value)
            | Self::InvalidIndex(value)
            | Self::PackageNotFound(value) => write!(f, ": {value}"),
            Self::Conflict(package, requirements) => {
                write!(f, ": {package}")?;
                write_requirements(f, requirements)
            }
            Self::DowngradeDenied(change) => {
                write!(
                    f,
                    ": {} {} -> {}",
                    change.package,
                    change.before.as_deref().unwrap_or_default(),
                    change.after.as_deref().unwrap_or_default()
                )?;
                write_requirements(f, &change.requirements)
            }
            Self::LimitExceeded(limit) => write!(f, ": {limit}"),
            _ => Ok(()),
        }
    }
}

fn component(name: &str) -> bool {
    !name.is_empty()
        && !matches!(name, "." | "..")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

pub fn valid_package_name(name: &str) -> bool {
    if name.len() > 128 {
        return false;
    }
    if let Some((namespace, package)) = name.split_once('/') {
        component(namespace)
            && component(package)
            && !name.bytes().any(|byte| byte.is_ascii_uppercase())
            && namespace.strip_prefix("org.").is_none_or(component)
    } else {
        component(name)
    }
}

pub fn valid_requirement(requirement: &str) -> bool {
    VersionReq::parse(requirement).is_ok()
}

pub fn valid_checksum(checksum: &str) -> bool {
    checksum
        .strip_prefix("sha256:")
        .is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

pub fn cache_artifact_path(package: &str, version: &str) -> String {
    format!(".reml/packages/{package}/{version}/package.artifact")
}

fn parse_requirements(requirements: &Requirements) -> Result<BTreeMap<&str, VersionReq>, Error> {
    requirements
        .iter()
        .map(|(name, requirement)| {
            if !valid_package_name(name) {
                return Err(Error::InvalidPackage(name.clone()));
            }
            VersionReq::parse(requirement)
                .map(|parsed| (name.as_str(), parsed))
                .map_err(|_| Error::InvalidRequirement(requirement.clone()))
        })
        .collect()
}

fn matches(requirement: &VersionReq, version: &Version) -> bool {
    if requirement.matches(version) {
        return true;
    }
    // 解決方針でプレリリースを許可した候補の通常の範囲制約も判定する。
    if version.pre.is_empty()
        || requirement.comparators.iter().any(|part| {
            !part.pre.is_empty()
                || (part.op == Op::Exact && part.minor.is_some() && part.patch.is_some())
        })
    {
        return false;
    }
    let mut stable = version.clone();
    stable.pre = Prerelease::EMPTY;
    requirement.matches(&stable)
}

#[derive(Clone)]
struct Candidate<'a> {
    version: Version,
    release: ReleaseData<'a>,
    dependencies: BTreeMap<&'a str, VersionReq>,
}

#[derive(Clone, Copy)]
enum ReleaseData<'a> {
    Indexed(&'a Release),
    Locked(&'a ResolvedDependency),
}

impl Candidate<'_> {
    fn requirements(&self) -> &Requirements {
        match self.release {
            ReleaseData::Indexed(release) => &release.dependencies,
            ReleaseData::Locked(package) => &package.dependencies,
        }
    }

    fn locked_entry(&self, name: &str, requirement: String) -> ResolvedDependency {
        let version = self.version.to_string();
        let (checksum, artifact, language) = match self.release {
            ReleaseData::Locked(package) => (
                package.checksum.clone(),
                package.artifact.clone(),
                package.language.clone(),
            ),
            ReleaseData::Indexed(release) => (
                release.checksum.clone(),
                release
                    .artifact
                    .as_ref()
                    .map(|_| cache_artifact_path(name, &version)),
                release.language.clone(),
            ),
        };
        ResolvedDependency {
            name: name.into(),
            requirement,
            version,
            checksum,
            artifact,
            language,
            dependencies: self.requirements().clone(),
        }
    }
}

struct Constraint {
    text: String,
    parsed: VersionReq,
}

type Constraints<'a> = BTreeMap<Option<&'a str>, Constraint>;

struct Frame<'a> {
    package: &'a str,
    choices: std::vec::IntoIter<Candidate<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Priority {
    UpdateTarget,
    Locked,
    New,
}

struct Search<'a> {
    index: &'a PackageIndex,
    locked: BTreeMap<&'a str, Candidate<'a>>,
    update: Option<&'a str>,
    update_requirement: Option<Constraint>,
    policy: Policy,
    constraints: BTreeMap<&'a str, Constraints<'a>>,
    pending: BTreeSet<(Priority, &'a str)>,
    selected: BTreeMap<&'a str, Candidate<'a>>,
}

impl<'a> Search<'a> {
    fn pending_key(&self, package: &'a str) -> (Priority, &'a str) {
        let priority = if self.update == Some(package) {
            Priority::UpdateTarget
        } else if self.locked.contains_key(package) {
            Priority::Locked
        } else {
            Priority::New
        };
        (priority, package)
    }

    fn requirement_causes(
        &self,
        package: &str,
        against: Option<&Version>,
    ) -> Vec<RequirementCause> {
        let violated = |constraint: &Constraint| {
            against.is_none_or(|version| !matches(&constraint.parsed, version))
        };
        let mut causes = self
            .constraints
            .get(package)
            .into_iter()
            .flat_map(|constraints| constraints.iter())
            .filter(|(_, constraint)| violated(constraint))
            .map(|(parent, constraint)| RequirementCause {
                required_by: parent.map(str::to_owned),
                requirement: constraint.text.clone(),
                source: None,
            })
            .collect::<Vec<_>>();
        if self.update == Some(package) {
            if let Some(constraint) = self
                .update_requirement
                .as_ref()
                .filter(|constraint| violated(constraint))
            {
                causes.push(RequirementCause {
                    required_by: None,
                    requirement: constraint.text.clone(),
                    source: Some(RequirementSource::Update),
                });
            }
        }
        causes
    }

    fn frame(&self, package: &'a str) -> Result<Frame<'a>, Error> {
        let current = self.locked.get(package);
        let constraints = &self.constraints[package];
        let permits = |version: &Version| {
            constraints
                .values()
                .all(|constraint| matches(&constraint.parsed, version))
                && (self.update != Some(package)
                    || self
                        .update_requirement
                        .as_ref()
                        .is_none_or(|constraint| matches(&constraint.parsed, version)))
        };
        let mut choices = Vec::new();
        if let Some(releases) = self.index.packages.get(package) {
            let mut versions = BTreeSet::new();
            for release in releases {
                let version = Version::parse(&release.version)
                    .map_err(|_| Error::InvalidIndex(format!("{package}@{}", release.version)))?;
                if !versions.insert(version.clone()) || !valid_checksum(&release.checksum) {
                    return Err(Error::InvalidIndex(format!("{package}@{version}")));
                }
                if release.yanked
                    || (!self.policy.allow_prerelease && !version.pre.is_empty())
                    || !permits(&version)
                {
                    continue;
                }
                if let Some(locked) = current.filter(|locked| locked.version == version) {
                    if let ReleaseData::Locked(entry) = locked.release {
                        if entry.checksum != release.checksum
                            || entry.dependencies != release.dependencies
                        {
                            return Err(Error::InvalidIndex(format!("{package}@{version}")));
                        }
                    }
                    choices.push(locked.clone());
                } else {
                    choices.push(Candidate {
                        version,
                        release: ReleaseData::Indexed(release),
                        dependencies: parse_requirements(&release.dependencies)?,
                    });
                }
            }
        }
        choices.sort_by(|left, right| {
            right
                .version
                .pre
                .is_empty()
                .cmp(&left.version.pre.is_empty())
                .then_with(|| right.version.cmp_precedence(&left.version))
                .then_with(|| left.version.cmp(&right.version))
        });
        if let Some(locked) =
            current.filter(|locked| self.update != Some(package) && permits(&locked.version))
        {
            choices.retain(|candidate| candidate.version != locked.version);
            choices.insert(0, locked.clone());
        }
        if choices.is_empty() {
            return Err(
                if current.is_none() && !self.index.packages.contains_key(package) {
                    Error::PackageNotFound(package.into())
                } else {
                    Error::Conflict(package.into(), self.requirement_causes(package, None))
                },
            );
        }
        Ok(Frame {
            package,
            choices: choices.into_iter(),
        })
    }

    fn select(&mut self, package: &'a str, candidate: Candidate<'a>) -> Result<(), Error> {
        self.pending.remove(&self.pending_key(package));
        for (&dependency, parsed) in &candidate.dependencies {
            self.constraints.entry(dependency).or_default().insert(
                Some(package),
                Constraint {
                    text: candidate.requirements()[dependency].clone(),
                    parsed: parsed.clone(),
                },
            );
            if !self.selected.contains_key(dependency) && dependency != package {
                self.pending.insert(self.pending_key(dependency));
            }
        }
        self.selected.insert(package, candidate);
        for (&dependency, requirement) in &self.selected[package].dependencies {
            if let Some(other) = self.selected.get(dependency) {
                if !matches(requirement, &other.version) {
                    return Err(Error::Conflict(
                        dependency.into(),
                        self.requirement_causes(dependency, None),
                    ));
                }
            }
        }
        Ok(())
    }

    fn unselect(&mut self, package: &'a str) {
        let candidate = self.selected.remove(package).expect("選択済み候補");
        self.pending.insert(self.pending_key(package));
        for dependency in candidate.dependencies.keys() {
            let constraints = self
                .constraints
                .get_mut(dependency)
                .expect("登録済み依存条件");
            constraints.remove(&Some(package));
            if constraints.is_empty() {
                self.constraints.remove(dependency);
                self.pending.remove(&self.pending_key(dependency));
            }
        }
    }

    fn search(&mut self, mut timed_out: impl FnMut() -> bool) -> Result<SearchStats, Error> {
        let mut frames: Vec<Frame<'a>> = Vec::new();
        let mut attempted = 0;
        let mut backtracks = 0;
        let mut conflict = None;
        loop {
            if timed_out() {
                return Err(Error::Timeout);
            }
            if conflict.is_none() {
                let attempt = match self.pending.first() {
                    Some(&(_, next)) => self.frame(next),
                    None => match self
                        .update
                        .filter(|package| !self.selected.contains_key(package))
                    {
                        Some(target) => Err(Error::Conflict(
                            target.into(),
                            self.requirement_causes(target, None),
                        )),
                        None => {
                            return Ok(SearchStats {
                                candidates_attempted: attempted,
                                backtracks,
                                max_candidates: self.policy.max_candidates,
                                max_backtracks: self.policy.max_backtracks,
                            })
                        }
                    },
                };
                match attempt {
                    Ok(frame) => frames.push(frame),
                    Err(error @ (Error::Conflict(..) | Error::PackageNotFound(_))) => {
                        conflict = Some(error);
                    }
                    Err(error) => return Err(error),
                }
            }
            let Some(frame) = frames.last_mut() else {
                return Err(conflict.expect("候補のない探索"));
            };
            if conflict.is_some() {
                self.unselect(frame.package);
                if frame.choices.len() != 0 {
                    if backtracks == self.policy.max_backtracks {
                        return Err(Error::LimitExceeded("max_backtracks"));
                    }
                    backtracks += 1;
                }
            }
            if let Some(candidate) = frame.choices.next() {
                if attempted == self.policy.max_candidates {
                    return Err(Error::LimitExceeded("max_candidates"));
                }
                attempted += 1;
                conflict = self.select(frame.package, candidate).err();
            } else {
                frames.pop();
            }
        }
    }

    fn changes(&self) -> Vec<Change> {
        self.locked
            .keys()
            .chain(self.selected.keys())
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|name| {
                let before = self.locked.get(name).map(|candidate| &candidate.version);
                let after = self.selected.get(name).map(|candidate| &candidate.version);
                if before == after {
                    return None;
                }
                let violated = before
                    .map(|version| self.requirement_causes(name, Some(version)))
                    .unwrap_or_default();
                let reason = match (before, after) {
                    (None, _) => ChangeReason::Added,
                    (_, None) => ChangeReason::Removed,
                    _ if !violated.is_empty() => ChangeReason::Constraints,
                    _ if Some(name) == self.update => ChangeReason::ExplicitUpdate,
                    _ => ChangeReason::AvailableReleases,
                };
                Some(Change {
                    package: name.into(),
                    before: before.map(ToString::to_string),
                    after: after.map(ToString::to_string),
                    reason,
                    requirements: if violated.is_empty() {
                        self.requirement_causes(name, None)
                    } else {
                        violated
                    },
                })
            })
            .collect()
    }
}

pub fn resolve(
    index: &PackageIndex,
    roots: &Requirements,
    language: &LanguageProfileSelection,
    existing: Option<&LockFile>,
    update: Option<UpdateTarget<'_>>,
    policy: Policy,
    timed_out: impl FnMut() -> bool,
) -> Result<Resolution, Error> {
    if policy.max_candidates == 0 || policy.max_candidates > 100_000 {
        return Err(Error::LimitExceeded("max_candidates"));
    }
    if policy.max_backtracks > 1_000_000 {
        return Err(Error::LimitExceeded("max_backtracks"));
    }
    let mut locked = BTreeMap::new();
    if let Some(lock) = existing {
        lock.validate()?;
        if &lock.language != language {
            return Err(Error::ProfileMismatch);
        }
        for entry in &lock.packages {
            let version = Version::parse(&entry.version).map_err(|_| Error::InvalidLock)?;
            if !valid_package_name(&entry.name)
                || !valid_checksum(&entry.checksum)
                || locked
                    .insert(
                        entry.name.as_str(),
                        Candidate {
                            version,
                            release: ReleaseData::Locked(entry),
                            dependencies: parse_requirements(&entry.dependencies)
                                .map_err(|_| Error::InvalidLock)?,
                        },
                    )
                    .is_some()
            {
                return Err(Error::InvalidLock);
            }
        }
    }
    let update_requirement = if let Some(target) = update {
        if !locked.contains_key(target.package) {
            return Err(Error::PackageNotFound(target.package.into()));
        }
        target
            .requirement
            .map(|requirement| {
                VersionReq::parse(requirement)
                    .map(|parsed| Constraint {
                        text: requirement.into(),
                        parsed,
                    })
                    .map_err(|_| Error::InvalidRequirement(requirement.into()))
            })
            .transpose()?
    } else {
        None
    };
    let constraints = parse_requirements(roots)?
        .into_iter()
        .map(|(name, parsed)| {
            (
                name,
                BTreeMap::from([(
                    None,
                    Constraint {
                        text: roots[name].clone(),
                        parsed,
                    },
                )]),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let mut search = Search {
        index,
        locked,
        update: update.map(|target| target.package),
        update_requirement,
        policy,
        pending: BTreeSet::new(),
        constraints,
        selected: BTreeMap::new(),
    };
    search.pending = search
        .constraints
        .keys()
        .map(|&name| search.pending_key(name))
        .collect();
    let stats = search.search(timed_out)?;
    let changes = search.changes();
    if !policy.allow_downgrade {
        if let Some(change) = changes.iter().find(|change| {
            match (
                search.locked.get(change.package.as_str()),
                search.selected.get(change.package.as_str()),
            ) {
                (Some(old), Some(new)) => new.version.cmp_precedence(&old.version).is_lt(),
                _ => false,
            }
        }) {
            return Err(Error::DowngradeDenied(change.clone()));
        }
    }
    let packages: Vec<_> = search
        .selected
        .iter()
        .map(|(&name, candidate)| {
            let requirement = search.constraints[name]
                .values()
                .next()
                .expect("依存条件")
                .text
                .clone();
            candidate.locked_entry(name, requirement)
        })
        .collect();
    for package in &packages {
        package
            .language
            .validate_current()
            .map_err(Error::InvalidLanguage)?;
    }
    let root_requirements = (packages.len() != roots.len()
        || packages
            .iter()
            .any(|package| !package.dependencies.is_empty()))
    .then(|| roots.clone());
    Ok(Resolution {
        lock: LockFile {
            schema: LOCK_SCHEMA.into(),
            language: language.clone(),
            packages,
            root_requirements,
        },
        changes,
        search: stats,
    })
}
