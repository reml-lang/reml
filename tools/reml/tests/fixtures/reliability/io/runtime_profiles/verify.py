#!/usr/bin/env python3
import json
from pathlib import Path
import subprocess
import sys


FIXTURES = Path(__file__).resolve().parent


def read_json(path):
    return json.loads(path.read_text())


def main():
    cli, dependencies, output = (Path(argument).resolve() for argument in sys.argv[1:])
    output.mkdir()
    shared = (FIXTURES / "shared.reml").read_text()
    for case in ("host", "web"):
        (output / f"{case}.reml").write_text((FIXTURES / f"{case}.reml").read_text() + "\n" + shared)
    web_value = (output / "web.reml").read_text().replace(
        "        match Web.fetch(request, options) with",
        "        let operation = Web.fetch\n        match operation(request, options) with",
    )
    (output / "web_value.reml").write_text(web_value)

    observations = {}

    def run(case, source, expected, *, package=None, build=False, options=()):
        directory = output / case
        directory.mkdir()
        command = [
            str(cli), "build" if build else "run", "--engine", "aot",
            "--profile", "dev" if build else "debug",
            "--keep-artifacts", str(directory / "artifacts"),
            "--outcome", "outcome.json", "--outcome-contract-version", "2",
        ]
        if package is not None:
            profile = dependencies / package
            command.extend(["--trait-lock", str(profile / "resolution.json"),
                            "--trait-artifact", str(profile / "provider.json")])
        command.extend([*options, str(source)])
        process = subprocess.run(command, cwd=directory, capture_output=True, timeout=60)
        (directory / "stdout").write_bytes(process.stdout)
        (directory / "stderr").write_bytes(process.stderr)
        assert process.returncode == expected, (case, process.returncode, process.stderr.decode())
        outcome = read_json(directory / "outcome.json")
        profiles = next((event["profiles"] for event in outcome["audit"]
                         if event.get("event") == "execution.runtime_profiles"), [])
        observations[case] = {
            "exit_status": process.returncode,
            "termination": outcome["termination"],
            "profiles": profiles,
            "diagnostics": outcome["diagnostics"],
        }
        return outcome, profiles, process.stdout.decode()

    def expect_provider(profiles, package):
        assert len(profiles) == 1, profiles
        assert profiles[0]["profile"] == f"reml-profile-{package}", profiles
        assert profiles[0]["provider"] == "deterministic-in-process-fixture", profiles
        assert profiles[0]["execution_target"], profiles

    for package in ("host", "web"):
        source = output / f"{package}.reml"
        _, profiles, stdout = run(
            f"build-{package}", source, 0, package=package, build=True,
            options=("--backend", "llvm", "--emit-metadata", "metadata.json"),
        )
        expect_provider(profiles, package)
        metadata = read_json(output / f"build-{package}" / "metadata.json")
        assert metadata["artifact_kind"] == "native_executable", metadata
        assert metadata["target"] == "native" and metadata["runtime_profiles"] == profiles, metadata
        assert all(value in stdout for value in profiles[0].values()), stdout
        assert "native_executable" in stdout, stdout

    _, profiles, _ = run("host", output / "host.reml", 42, package="host")
    expect_provider(profiles, "host")
    for case, expected, options in [
        ("web", 42, ("--capability", "web")),
        ("web-denied", 43, ()),
        ("web-cached", 42, ("--capability", "web", "--cache-dir", str(output / "cache"))),
        ("web-cache-hit", 42, ("--capability", "web", "--cache-dir", str(output / "cache"))),
        ("web-value", 42, ("--capability", "web")),
        ("web-value-denied", 43, ()),
    ]:
        filename = "web_value.reml" if case.startswith("web-value") else "web.reml"
        outcome, profiles, stdout = run(
            case, output / filename, expected, package="web",
            options=(*options, "--env", "REML_EFFECT_LOG_PATH=effects.log"),
        )
        expect_provider(profiles, "web")
        checks = [
            json.loads(line.split(" ", 2)[2])["envelope"]["metadata"]
            for line in (output / case / "effects.log").read_text().splitlines()
            if line.startswith("[audit] capability_check ")
        ]
        checks = [check for check in checks if check.get("capability.id") == "web"]
        assert len(checks) == 1, checks
        check = checks[0]
        assert check["capability.result"] == ("error" if expected == 43 else "success"), check
        observations[case]["capability"] = check
        if expected == 43:
            assert stdout.strip() == "profile.web.capability_denied: web", stdout
            assert check["capability.error.code"] == "execution.capability.denied", check
        if case == "web-cache-hit":
            assert outcome["cache_status"] == "hit", outcome

    fetch = FIXTURES / "browser_fetch.reml"
    for case, package in (("missing-lock", None), ("missing-web-package", "host")):
        outcome, _, _ = run(case, fetch, 1, package=package)
        assert any(diagnostic["code"] == "profile.artifact.required"
                   and "reml-profile-web" in diagnostic["message"]
                   for diagnostic in outcome["diagnostics"]), outcome

    target = "wasm32-unknown-unknown"
    wasm = ("--target", target, "--entry", "reactor")
    outcome, _, _ = run("browser-fetch", fetch, 1, package="web", build=True, options=wasm)
    diagnostic = next(item for item in outcome["diagnostics"] if item["code"] == "profile.target.unsupported")
    assert diagnostic["details"]["api"] == "profile.web.fetch", diagnostic
    assert diagnostic["details"]["target"] == target, diagnostic
    assert diagnostic["details"]["source"]["line"] == 4, diagnostic
    _, profiles, _ = run("browser-core", FIXTURES / "browser_core.reml", 0, build=True, options=wasm)
    assert not profiles, profiles
    browser = subprocess.run(
        ["node", "--input-type=module", "-e", """
            import assert from 'node:assert/strict';
            import {readFileSync} from 'node:fs';
            const module = new WebAssembly.Module(readFileSync(process.argv[1]));
            const imports = WebAssembly.Module.imports(module);
            assert.deepEqual(imports, []);
            const result = Number(new WebAssembly.Instance(module).exports.reml_core_entry_v1());
            assert.equal(result, 42);
            console.log(JSON.stringify({imports, result}));
        """, str(output / "browser-core" / "artifacts" / "module.wasm")],
        check=True, capture_output=True, timeout=15,
    )
    observations["browser-core"]["module"] = json.loads(browser.stdout)
    (output / "comparison.json").write_text(json.dumps(observations, ensure_ascii=False, indent=2) + "\n")
    print("host・webの提供元、権限、依存、ブラウザー配布を照合しました。")


if __name__ == "__main__":
    main()
