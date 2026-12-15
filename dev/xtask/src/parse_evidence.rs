//! std.parse の公開宣言と、実行試験で確認済みの操作・根拠を独立に再現する。
use reml_contracts::stdlib::v3::{authored_contract, StdlibContractV3, SurfaceDeclaration};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Eq, PartialEq)]
struct Surface {
    key: String,
    operation: String,
    route: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Fixture {
    id: String,
    stage: String,
    engines: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Mapping {
    fixture_id: String,
    operation: String,
    outcome: String,
}

fn parse_csv_line(line: &str) -> Result<Vec<String>, String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => {
                fields.push(field);
                field = String::new();
            }
            _ => field.push(ch),
        }
    }
    if quoted {
        return Err(format!("unterminated quoted CSV field: {line}"));
    }
    fields.push(field);
    Ok(fields)
}

fn csv(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn read_rows(path: &Path, expected_header: &[&str]) -> Result<Vec<Vec<String>>, String> {
    let input = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut lines = input.lines();
    let header = lines
        .next()
        .ok_or_else(|| format!("empty CSV: {}", path.display()))?;
    let actual = parse_csv_line(header)?;
    let expected = expected_header
        .iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>();
    if actual != expected {
        return Err(format!(
            "header mismatch in {}: expected={expected:?} actual={actual:?}",
            path.display()
        ));
    }
    lines
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            let row = parse_csv_line(line)?;
            if row.len() != expected.len() {
                return Err(format!(
                    "column count mismatch in {}:{}",
                    path.display(),
                    index + 2
                ));
            }
            Ok(row)
        })
        .collect()
}

fn load_surfaces(path: &Path) -> Result<Vec<Surface>, String> {
    let rows = read_rows(path, &["surface_key", "operation", "contract_route"])?;
    let mut ids = BTreeSet::new();
    let mut surfaces = Vec::new();
    for row in rows {
        if row[0] != format!("value:{}", row[1]) || !ids.insert(row[1].clone()) {
            return Err(format!("不正な操作または重複: {}", row[1]));
        }
        surfaces.push(Surface {
            key: row[0].clone(),
            operation: row[1].clone(),
            route: row[2].clone(),
        });
    }
    Ok(surfaces)
}

fn safe_repo_path(root: &Path, value: &str) -> Result<(), String> {
    let relative = Path::new(value);
    if relative.is_absolute()
        || relative
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err(format!(
            "path must be repository-relative without '..': {value}"
        ));
    }
    if !root.join(relative).is_file() {
        return Err(format!("provenance path does not exist: {value}"));
    }
    Ok(())
}

fn load_fixtures(root: &Path, path: &Path) -> Result<Vec<Fixture>, String> {
    let rows = read_rows(
        path,
        &[
            "fixture_id",
            "source_path",
            "runner_path",
            "oracle_path",
            "evidence_stage",
            "engines",
            "owner",
        ],
    )?;
    let mut ids = BTreeSet::new();
    let mut fixtures = Vec::new();
    for row in rows {
        if !ids.insert(row[0].clone()) {
            return Err(format!("duplicate fixture_id: {}", row[0]));
        }
        for value in [&row[1], &row[2], &row[3]] {
            safe_repo_path(root, value)?;
        }
        if row[4] != "public_e2e" {
            return Err(format!("unknown evidence stage: {}", row[4]));
        }
        let engines = row[5].split(';').map(str::to_string).collect::<Vec<_>>();
        if engines.is_empty()
            || engines
                .iter()
                .any(|engine| !matches!(engine.as_str(), "mir" | "native_aot"))
        {
            return Err(format!("invalid engine list for {}: {}", row[0], row[5]));
        }
        if engines.iter().collect::<BTreeSet<_>>().len() != engines.len() {
            return Err(format!("duplicate engine for fixture {}", row[0]));
        }
        fixtures.push(Fixture {
            id: row[0].clone(),
            stage: row[4].clone(),
            engines,
        });
    }
    Ok(fixtures)
}

fn load_mappings(path: &Path) -> Result<Vec<Mapping>, String> {
    let rows = read_rows(path, &["fixture_id", "operation", "outcome"])?;
    Ok(rows
        .into_iter()
        .map(|row| Mapping {
            fixture_id: row[0].clone(),
            operation: row[1].clone(),
            outcome: row[2].clone(),
        })
        .collect())
}

fn build(
    root: &Path,
    surface_path: &Path,
    catalog_path: &Path,
    mapping_path: &Path,
) -> Result<(String, BTreeMap<String, usize>), String> {
    let surfaces = load_surfaces(surface_path)?;
    let fixtures = load_fixtures(root, catalog_path)?;
    let mappings = load_mappings(mapping_path)?;
    let surface_ops = surfaces
        .iter()
        .map(|surface| surface.operation.clone())
        .collect::<BTreeSet<_>>();
    let fixture_by_id = fixtures
        .iter()
        .map(|fixture| (fixture.id.clone(), fixture))
        .collect::<BTreeMap<_, _>>();

    let mut mapping_keys = BTreeSet::new();
    let mut used_fixtures = BTreeSet::new();
    let mut operation_fixtures: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut operation_engines: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut evidence_keys = BTreeSet::new();
    let mut evidence_count = 0usize;
    for mapping in &mappings {
        let fixture = fixture_by_id
            .get(&mapping.fixture_id)
            .ok_or_else(|| format!("unknown fixture in mapping: {}", mapping.fixture_id))?;
        if !surface_ops.contains(&mapping.operation) {
            return Err(format!("unknown surface in mapping: {}", mapping.operation));
        }
        if mapping.outcome != "pass" {
            return Err(format!("unknown outcome: {}", mapping.outcome));
        }
        if !mapping_keys.insert((mapping.fixture_id.clone(), mapping.operation.clone())) {
            return Err(format!(
                "duplicate fixture-operation mapping: {} / {}",
                mapping.fixture_id, mapping.operation
            ));
        }
        used_fixtures.insert(mapping.fixture_id.clone());
        operation_fixtures
            .entry(mapping.operation.clone())
            .or_default()
            .push(mapping.fixture_id.clone());
        for engine in &fixture.engines {
            let key = (
                mapping.operation.clone(),
                engine.clone(),
                fixture.stage.clone(),
                mapping.fixture_id.clone(),
            );
            if !evidence_keys.insert(key) {
                return Err(format!(
                    "duplicate evidence row: {} / {} / {}",
                    mapping.operation, engine, mapping.fixture_id
                ));
            }
            operation_engines
                .entry(mapping.operation.clone())
                .or_default()
                .insert(engine.clone());
            evidence_count += 1;
        }
    }
    let all_fixtures = fixture_by_id.keys().cloned().collect::<BTreeSet<_>>();
    let orphans = all_fixtures
        .difference(&used_fixtures)
        .cloned()
        .collect::<Vec<_>>();
    if !orphans.is_empty() {
        return Err(format!("orphan fixtures: {orphans:?}"));
    }

    // 凍結時の記載順を保つ。操作と試験の組の重複は上で拒否している。
    let mut rows = vec!["surface_key,operation,contract_route,fixture_ids,mir_public_e2e,native_aot_public_e2e,evidence_count".to_string()];
    let mut covered = 0usize;
    for surface in &surfaces {
        let fixture_ids = operation_fixtures
            .get(&surface.operation)
            .map(|ids| ids.join(";"))
            .unwrap_or_default();
        let engines = operation_engines.get(&surface.operation);
        let mir = engines.is_some_and(|items| items.contains("mir"));
        let native = engines.is_some_and(|items| items.contains("native_aot"));
        if mir || native {
            covered += 1;
        }
        let count = mappings
            .iter()
            .filter(|mapping| mapping.operation == surface.operation)
            .map(|mapping| fixture_by_id[&mapping.fixture_id].engines.len())
            .sum::<usize>();
        rows.push(
            [
                surface.key.as_str(),
                surface.operation.as_str(),
                surface.route.as_str(),
                fixture_ids.as_str(),
                if mir { "pass" } else { "missing" },
                if native { "pass" } else { "missing" },
                &count.to_string(),
            ]
            .into_iter()
            .map(csv)
            .collect::<Vec<_>>()
            .join(","),
        );
    }
    let mut summary = BTreeMap::new();
    summary.insert("surfaces".into(), surfaces.len());
    summary.insert("fixtures".into(), fixtures.len());
    summary.insert("mappings".into(), mappings.len());
    summary.insert("evidence_rows".into(), evidence_count);
    summary.insert("covered_surfaces".into(), covered);
    summary.insert("missing_surfaces".into(), surfaces.len() - covered);
    Ok((format!("{}\n", rows.join("\n")), summary))
}

// 実行可否や提供元を宣言の一部にすると、過去の確認範囲を現行の公開範囲と
// 取り違えやすい。正準キーごとに型・構築子・公開署名・効果だけを取り出す。
fn declarations(contract: &StdlibContractV3) -> Result<String, Box<dyn Error>> {
    let mut bindings = BTreeMap::new();
    for entry in &contract.frontend {
        if bindings.insert(&entry.surface_key, entry).is_some() {
            return Err(format!(
                "フロントエンド登録が重複しています: {}",
                entry.surface_key.as_str()
            )
            .into());
        }
    }
    let mut entries = BTreeMap::new();
    for surface in contract
        .surfaces
        .iter()
        .filter(|item| item.catalog_family == "parse")
    {
        let key = &surface.key;
        let binding = bindings
            .get(key)
            .ok_or_else(|| format!("公開宣言に対応する登録がありません: {}", key.as_str()))?;
        if matches!(surface.declaration, SurfaceDeclaration::ValueIdentity)
            && binding.signature.is_none()
            && binding.custom_scheme_id().is_none()
        {
            return Err(format!("公開値の署名と型スキームがありません: {}", key.as_str()).into());
        }
        let record = serde_json::json!({
            "aliases": surface.aliases.iter().map(|alias| &alias.path).collect::<Vec<_>>(),
            "declaration": surface.declaration,
            "signature": binding.signature,
            "customScheme": binding.custom_scheme_id(),
            "stability": surface.stability,
        });
        if entries.insert(key.as_str(), record).is_some() {
            return Err(format!("公開宣言が重複しています: {}", key.as_str()).into());
        }
    }
    if entries.is_empty() {
        return Err("std.parse の公開宣言がありません".into());
    }
    Ok(format!("{}\n", serde_json::to_string_pretty(&entries)?))
}

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let [mode] = args else {
        return Err("cargo xtask parse-evidence <check|generate>".into());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or("リポジトリルートがありません")?;
    let api = root.join("libraries/std/parse/api");
    let (output, summary) = build(
        root,
        &api.join("evidence-surfaces.csv"),
        &api.join("fixture-catalog.csv"),
        &api.join("fixture-operations.csv"),
    )?;
    if summary["missing_surfaces"] != 0 || summary["surfaces"] == 0 {
        return Err("実行記録のない操作があります".into());
    }
    let public = declarations(&authored_contract())?;
    for (name, expected) in [
        ("declarations.json", public),
        ("surface-fixture-matrix.csv", output),
    ] {
        let path = api.join(name);
        match mode.as_str() {
            "generate" => fs::write(&path, expected)
                .map_err(|error| format!("{} を保存できません: {error}", path.display()))?,
            "check" => {
                let actual = fs::read_to_string(&path)
                    .map_err(|error| format!("{} を読めません: {error}", path.display()))?;
                if actual != expected {
                    return Err(format!("再生成した内容と一致しません: {}", path.display()).into());
                }
            }
            _ => return Err(format!("不明な操作: {mode}").into()),
        }
    }
    eprintln!(
        "surface-fixture join: surfaces={} fixtures={} mappings={} evidence_rows={} covered={} missing={} orphan=0 duplicate=0 unknown=0",
        summary["surfaces"], summary["fixtures"], summary["mappings"], summary["evidence_rows"], summary["covered_surfaces"], summary["missing_surfaces"]
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{declarations, parse_csv_line};
    use reml_contracts::stdlib::v3::parse_values_catalog_contract;

    #[test]
    fn public_declarations_exclude_execution_and_preserve_effects() {
        let mut contract = parse_values_catalog_contract();
        let baseline = declarations(&contract).unwrap();
        contract.execution.clear();
        contract.artifact_abis.clear();
        assert_eq!(declarations(&contract).unwrap(), baseline);
        let signature = contract
            .frontend
            .iter_mut()
            .filter_map(|entry| entry.signature.as_mut())
            .find(|signature| !signature.effects.effects.is_empty())
            .expect("監査効果を持つ操作");
        signature.effects.effects.clear();
        assert_ne!(declarations(&contract).unwrap(), baseline);
    }

    #[test]
    fn rejects_missing_or_duplicate_bindings() {
        let mut contract = parse_values_catalog_contract();
        let entry = contract.frontend.pop().unwrap();
        assert!(declarations(&contract).is_err());
        contract.frontend.extend([entry.clone(), entry]);
        assert!(declarations(&contract).is_err());
    }

    #[test]
    fn parses_quoted_and_plain_fields() {
        assert_eq!(
            parse_csv_line("a,\"b,c\",\"d\"\"e\"").unwrap(),
            vec!["a", "b,c", "d\"e"]
        );
    }

    #[test]
    fn rejects_unterminated_quote() {
        assert!(parse_csv_line("a,\"b").is_err());
    }
}
