//! 依存パッケージの型と、その固有の項目・既定メソッドを、利用側から使えることを確かめる。
//! `std.math.linear` の型は、どのパッケージの境界でも同じ型になる。
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SHAPES: &str = r#"module shapes
use std.math.linear.{Mat4, Vec3, vec3}
pub struct Ball { center: Vec3, radius: float }
pub type Point = Vec3
pub type Shape = | Dot(Vec3) | Segment { from: Vec3, to: Vec3 }
pub let up: Vec3 = vec3(0, 1, 0)
pub trait Area { fn area(self) -> float; }
impl Area for Vec3 { fn area(self) -> float = self.x * self.y }
pub fn lift(v: Vec3) -> Vec3 = v + up
pub fn origin() = Vec3.zero()
pub fn ball(center: Vec3, radius: float = 2) -> Ball = Ball { center, radius }
pub fn corners() -> List<Vec3> = [vec3(1, 2, 3), vec3(4, 5, 6)]
pub fn edge() -> Vec3[2] = [vec3(1, 2, 3), vec3(4, 5, 6)]
pub fn some(v: Vec3) -> Option<Vec3> = Some(v)
pub fn double(p: Point) -> Point = p * 2
pub fn far(shape: Shape) -> Vec3 = match shape with | Dot(v) -> v | Segment { from, to } -> from + to
pub fn shift(v: Vec3, by: Vec3 = vec3(1, 1, 1)) -> Vec3 = v + by
pub fn moved(m: Mat4, v: Vec3) -> Vec3 = m.transform_point(v)
pub fn adder(by: Vec3) -> fn(Vec3) -> Vec3 = v => v + by
pub fn twice(v: Vec3, f: fn(Vec3) -> Vec3) -> Vec3 = f(f(v))
pub fn sum<T>(a: T, b: T) -> T where T: Add = a + b
pub fn size<T>(value: T) -> float where T: Area = value.area()
"#;

const SCENE: &str = r#"module scene
use package(Shapes).shapes.{Ball, lift}
use std.math.linear.Vec3
pub fn climb(v: Vec3) -> Vec3 = lift(lift(v))
pub fn grow(b: Ball) -> Ball = Ball { center: lift(b.center), radius: b.radius * 2 }
"#;

const GEOMETRY: &str = r#"module geometry
pub use std.math.linear.{Vec3, vec3}
pub use std.math.linear
"#;

const FACADE: &str = r#"module facade
pub use package(Geometry).geometry.{Vec3 as Position, vec3 as position}
pub fn back(v: Position) -> Position = -v
"#;

const SOLID: &str = r#"module solid
pub trait Label { fn label(self) -> string; fn tagged(self, k: float = 1) -> string = "{self.label()}/{k}" }
impl Label for int { fn label(self) -> string = "n{self}" }
pub struct Mesh { size: float, count: int }
pub type Tray<T> = | Tray(T)
let step: float = 10
fn hidden(k: float) -> float = k * 2
impl Mesh {
  pub fn of(size: float, count: int = 1) -> Self = Mesh { size, count }
  pub fn moved(self, by delta: float = step, scale: float = hidden(self.size)) -> Self = self.{ size: self.size + delta + scale }
  pub fn put(self, extra: Option<int> = Some(2)) -> Mesh = match extra with | Some(n) -> self.{ count: self.count + n } | .None -> self
  pub prop total: float = self.size * (self.count as float)
  pub fn map(self, f: fn(float) -> float) -> Mesh = self.{ size: f(self.size) }
  pub fn pair<T>(self, value: T) -> (float, T) = (self.size, value)
  pub fn named<T>(self, value: T, tail: string = value.label()) -> string where T: Label { let show = () => value.tagged(self.size); "{show()} {tail}" }
  pub fn report(self) -> () { let _ = println("size {self.size}") }
  fn secret(self) -> int = 1
}
impl<T> Tray<T> {
  pub fn get(self) -> T = match self with | Tray(value) -> value
  pub fn swap<U>(self, to: U) -> Tray<U> = Tray(to)
}
impl Label for Mesh { fn label(self) -> string = "mesh" }
pub fn mesh(size: float) -> Mesh = Mesh.of(size)
"#;

const MODEL: &str = r#"module model
pub use package(Solid).solid.Mesh as Body
use package(Solid).solid.{Mesh, mesh}
pub struct Robot { arm: Mesh }
impl Robot { pub fn reach(self) -> Mesh = self.arm.moved(by: 1, scale: 0) }
pub fn robot(size: float) -> Robot = Robot { arm: mesh(size) }
"#;

struct Workspace {
    root: tempfile::TempDir,
    /// 発行した順の、パッケージ名と直接の依存。
    packages: Vec<(&'static str, &'static [&'static str])>,
}

impl Workspace {
    fn new() -> Self {
        Self {
            root: tempfile::tempdir().expect("パッケージの作業領域"),
            packages: Vec::new(),
        }
    }

    fn publish(
        mut self,
        name: &'static str,
        source: &str,
        dependencies: &'static [&'static str],
    ) -> Self {
        self.write(&format!("{name}.reml"), source.as_bytes());
        self.write(
            &format!("{name}.identity.json"),
            &serde_json::to_vec(&identity(name)).unwrap(),
        );
        let mut options = if dependencies.is_empty() {
            Vec::new()
        } else {
            self.lock(name, dependencies)
        };
        for (option, kind) in [
            ("--emit-trait-artifact", "traits"),
            ("--emit-trait-code-artifact", "code"),
            ("--package-identity", "identity"),
        ] {
            options.extend([option.to_owned(), format!("{name}.{kind}.json")]);
        }
        options.push(format!("{name}.reml"));
        let output = self.run(&frontend(), &["--no-runtime-phase"], &options);
        assert!(output.status.success(), "{name}: {output:?}");
        self.packages.push((name, dependencies));
        self
    }

    fn artifact(&self, name: &str) -> TraitEnvironmentArtifact {
        let bytes = std::fs::read(self.root.path().join(format!("{name}.traits.json"))).unwrap();
        TraitEnvironmentArtifact::from_json(&bytes).expect("発行した成果物")
    }

    /// 依存ロックを書き、それを使うための引数を返す。
    fn lock(&self, root: &str, direct: &[&str]) -> Vec<String> {
        let mut reachable = direct.to_vec();
        for (name, dependencies) in self.packages.iter().rev() {
            if reachable.contains(name) {
                reachable.extend(*dependencies);
            }
        }
        let used = self
            .packages
            .iter()
            .filter(|(name, _)| reachable.contains(name))
            .collect::<Vec<_>>();
        let mut packages = used
            .iter()
            .map(|(name, dependencies)| {
                let mut dependencies = dependencies
                    .iter()
                    .map(|dependency| identity(dependency).canonical_id())
                    .collect::<Vec<_>>();
                dependencies.sort();
                ResolvedPackageNode {
                    identity: identity(name),
                    artifact_sha256: trait_artifact_sha256(&self.artifact(name)).unwrap(),
                    reexported_packages: dependencies.clone(),
                    dependencies,
                }
            })
            .collect::<Vec<_>>();
        packages.sort_by_key(|package| package.identity.canonical_id());
        let lock = PackageResolutionLock {
            schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
            root: identity(root),
            direct_dependencies: direct
                .iter()
                .map(|name| ResolvedDependencyEdge {
                    import_alias: format!("{}{}", name[..1].to_uppercase(), &name[1..]),
                    package_id: identity(name).canonical_id(),
                })
                .collect(),
            packages,
        };
        self.write(
            &format!("{root}.lock.json"),
            &serde_json::to_vec(&lock).unwrap(),
        );
        let mut options = vec!["--trait-lock".into(), format!("{root}.lock.json")];
        for (name, _) in used {
            options.extend([
                "--trait-artifact".into(),
                format!("{name}.traits.json"),
                "--trait-code-artifact".into(),
                format!("{name}.code.json"),
            ]);
        }
        options
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.root.path().join(name), bytes).unwrap();
    }

    fn run(&self, program: &Path, command: &[&str], options: &[String]) -> Output {
        Command::new(program)
            .current_dir(self.root.path())
            .args(command)
            .args(options)
            .output()
            .expect("コマンドの起動")
    }

    fn assert_output(&self, dependencies: &[&str], source: &str, expected: &str) {
        self.assert_engines(&["mir", "aot"], dependencies, source, expected);
    }

    fn assert_engines(
        &self,
        engines: &[&str],
        dependencies: &[&str],
        source: &str,
        expected: &str,
    ) {
        self.write("consumer.reml", source.as_bytes());
        let mut options = self.lock("consumer", dependencies);
        options.push("consumer.reml".into());
        for engine in engines {
            let output = self.run(
                Path::new(env!("CARGO_BIN_EXE_reml")),
                &["run", "--engine", engine],
                &options,
            );
            assert_eq!(output.status.code(), Some(0), "{engine}: {output:?}");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                expected,
                "{engine}: {output:?}"
            );
        }
    }
}

fn identity(name: &str) -> PackageIdentity {
    PackageIdentity {
        name: name.into(),
        resolved_version: "1.0.0".into(),
        source_identity: format!("path:{name}"),
        checksum_sha256: "a".repeat(64),
    }
}

fn frontend() -> PathBuf {
    std::env::var_os("REML_FRONTEND")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../compiler/frontend/target/debug")
                .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX))
        })
}

#[test]
fn a_dependency_shares_the_linear_types_with_its_consumer() {
    let workspace = Workspace::new().publish("shapes", SHAPES, &[]);
    let artifact = workspace.artifact("shapes");
    // 標準の型と実装は、このパッケージの定義として発行しない。
    assert!(artifact
        .type_declarations
        .iter()
        .all(|declaration| declaration.module_path == "shapes"));
    assert_eq!(artifact.impls.len(), 1, "{:?}", artifact.impls);

    workspace.assert_output(
        &["shapes"],
        r#"module app
use package(Shapes).shapes as S
use package(Shapes).shapes.{Area, Ball, Point, Shape, adder, ball, double, lift, shift, size, sum, twice, up}
use std.math.linear.{Mat4, Vec3, vec3}
fn height(b: Ball) -> float = (b.center + vec3(1, 1, 1)).y
fn along(v: Option<Vec3>) -> float = match v with | Some(v) -> v.dot(up) | .None -> -1
fn main() -> int {
  let v = lift(vec3(1, 2, 3))
  let b = Ball { center: v, radius: 1 }
  let p: Point = double(v)
  var total = Vec3.zero()
  for corner in S.corners() { total = total + corner }
  let _ = println("{v.y} {v.dot(up)} {height(b)} {height(ball(v))} {ball(v).radius} {p.y}")
  let _ = println("{total.x} {S.edge()[1].z} {along(S.some(v))} {along(.None)}")
  let _ = println("{S.far(Shape.Dot(v)).y} {S.far(Shape.Segment { from: v, to: v }).z}")
  let _ = println("{shift(v).x} {shift(v, by: v).x} {S.moved(Mat4.translate(by: v), v).x}")
  let _ = println("{adder(v)(v).y} {twice(v, w => w * 2).x} {sum(v, v).z} {v.area()} {size(v)}")
  0
}
"#,
        "3 3 4 4 2 6\n5 6 3 -1\n3 6\n2 2 2\n6 4 6 3 3\n",
    );
    // 標準の型を `use` しなくても、受け取った値の演算とメソッドが使える。
    workspace.assert_output(
        &["shapes"],
        "use package(Shapes).shapes.{lift, origin}\nfn main() -> int { let v = lift(origin()); let _ = println(\"{(v + v * 2).y} {v.length}\"); 0 }\n",
        "3 1\n",
    );
    // 利用側の同じ名前の型とは混ざらない。
    workspace.assert_output(
        &["shapes"],
        "module app\nuse package(Shapes).shapes.{Area, up}\nstruct Vec3 { tag: int }\nimpl Area for Vec3 { fn area(self) -> float = 9 }\nfn main() -> int { let _ = println(\"{Vec3 { tag: 1 }.area()} {up.area()}\"); 0 }\n",
        "9 0\n",
    );
}

#[test]
fn chained_dependencies_and_reexports_keep_the_same_linear_types() {
    let workspace = Workspace::new()
        .publish("shapes", SHAPES, &[])
        .publish("scene", SCENE, &["shapes"])
        .publish("geometry", GEOMETRY, &[])
        .publish("facade", FACADE, &["geometry"]);
    let artifact = workspace.artifact("geometry");
    assert!(artifact.type_declarations.is_empty());
    assert!(artifact
        .public_type_aliases
        .iter()
        .all(|alias| { alias.is_builtin() && alias.definition_module_path == "std.math.linear" }));

    workspace.assert_output(
        &["shapes", "scene", "geometry", "facade"],
        r#"module app
use package(Shapes).shapes.ball
use package(Scene).scene.{climb, grow}
use package(Geometry).geometry.linear
use package(Facade).facade.{Position, position, back}
use std.math.linear.Vec3
fn same(v: linear.Vec3) -> Vec3 = v
fn main() -> int {
  let v = climb(position(1, 2, 3))
  let b = grow(ball(v))
  let w = back(same(linear.vec3(1, 2, 3))) + Position { x: 1, y: 1, z: 1 }
  let _ = println("{v.y} {b.center.y} {b.radius} {w.z} {Position.unit_x().x}")
  0
}
"#,
        "4 5 4 -2 1\n",
    );
    workspace.assert_output(
        &["scene"],
        "module app\nuse package(Scene).scene.climb\nuse std.math.linear.vec3\nfn main() -> int { let _ = println(\"{climb(vec3(1, 2, 3)).y}\"); 0 }\n",
        "4\n",
    );
}

#[test]
fn other_linear_types_are_still_rejected_at_the_boundary() {
    let workspace = Workspace::new().publish("shapes", SHAPES, &[]);
    workspace.write(
        "consumer.reml",
        b"module app\nuse package(Shapes).shapes.lift\nuse std.math.linear.vec4\nfn main() -> int { let _ = lift(vec4(1, 2, 3, 4)); 0 }\n",
    );
    let mut options = workspace.lock("consumer", &["shapes"]);
    options.push("consumer.reml".into());
    let output = workspace.run(
        &frontend(),
        &["--no-runtime-phase", "--output", "json"],
        &options,
    );
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let diagnostics = String::from_utf8_lossy(&output.stdout);
    assert!(diagnostics.contains("type.mismatch"), "{diagnostics}");
    assert!(
        diagnostics.contains("std.math.linear.Vec3")
            && diagnostics.contains("std.math.linear.Vec4")
            && !diagnostics.contains("pkg__"),
        "{diagnostics}"
    );
}

#[test]
fn members_of_dependency_types_are_callable() {
    let workspace = Workspace::new().publish("solid", SOLID, &[]);
    workspace.assert_output(
        &["solid"],
        r#"module app
use package(Solid).solid as S
use package(Solid).solid.{Label, Mesh, Tray, mesh}
fn show<T>(value: T) -> string where T: Label = value.tagged()
fn main() -> int {
  let m = mesh(3)
  let (p, t) = ("p", "t")
  let _ = println("{m.moved().size} {m.moved(by: 1).size} {m.moved(1, scale: 0).size} {m.put().total}")
  let _ = println("{m.put(Some(4)).count} {m.put(.None).count} {m.map(x => x + 0.5).size} {m.pair(p).1}")
  let _ = println("{Mesh.of(2, count: 3).total} {S.Mesh.of(4).size} {type(Mesh).of(5).size} {Mesh.put(m).count}")
  let _ = println("{m.named(7)} {m.named(7, tail: t)}")
  let _ = println("{Tray.Tray(3).get()} {Tray.Tray(3).swap(to: true).get()} {type(Tray<int>).get(Tray.Tray(4))}")
  let _ = println("{m.tagged(2)} {show(m)} {5.tagged()}")
  m.report()
  0
}
"#,
        "19 10 4 9\n5 1 3.5 p\n6 4 5 3\nn7/3 n7 n7/3 t\n3 true 4\nmesh/2 mesh/1 n5/1\nsize 3\n",
    );
    // 型を `use` しなくても、受け取った値から呼べる。同じ名前の自分の型とは混ざらない。
    workspace.assert_output(
        &["solid"],
        "module app\nuse package(Solid).solid.mesh\nstruct Mesh { size: float }\nimpl Mesh { prop total: float = 100 }\nfn main() -> int { let _ = println(\"{mesh(3).put().total} {Mesh { size: 1 }.total}\"); 0 }\n",
        "9 100\n",
    );
}

/// 依存パッケージの型引数のある直和型も、共有した後まで内容が残り、すべて解放される。
#[test]
fn generic_sums_of_dependencies_are_shared_and_released() {
    let source = r#"module app
use package(Solid).solid.Tray
type Own<T> = | Own(T, string)
fn accept<V>(value: V) -> int = 1
fn text(t: Tray<string>) -> string = t.get()
fn inside(o: Own<Tray<string>>) -> string = match o with | Own(t, tag) -> text(t) + tag
fn check(i: int) -> string {
  let (name, tag) = ("n{i}", "t{i}")
  let a = Tray.Tray(name)
  let b = a
  let c = a.swap(tag)
  let held = [a, c, Tray.Tray(tag)]
  let count = accept(Tray.Tray(i)) + accept(Tray.Tray(name))
  "{text(a)}{text(b)}{text(c)} {text(held[0])}{text(held[2])} {inside(Own(a, tag))} {count}"
}
fn main() -> int {
  var total = 0
  for i in 0..20 { total = total + check(i).len() }
  println("{check(3)} {total}")
  0
}
"#;
    let workspace = Workspace::new().publish("solid", SOLID, &[]);
    workspace.assert_output(&["solid"], source, "n3n3t3 n3t3 n3t3 2 430\n");
    #[cfg(target_os = "macos")]
    {
        workspace.write(
            "consumer.reml",
            source.replace("0..20 ", "0..100000 ").as_bytes(),
        );
        let mut options = workspace.lock("consumer", &["solid"]);
        options.push("consumer.reml".into());
        let reml = Path::new(env!("CARGO_BIN_EXE_reml"));
        let built = workspace.run(reml, &["build", "--engine", "aot"], &options);
        assert!(built.status.success(), "{built:?}");
        let program = "build/reml/consumer/native/program".to_owned();
        let result = workspace.run(Path::new("/usr/bin/time"), &["-l"], &[program]);
        assert!(result.status.success(), "{result:?}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        let resident: usize = stderr
            .lines()
            .find(|line| line.contains("maximum resident set size"))
            .and_then(|line| line.split_whitespace().next()?.parse().ok())
            .unwrap();
        // 1回に1個の値が残るだけでも、3 MiB を超えて増える。
        assert!(resident < 4 << 20, "常駐メモリ {resident} バイト");
    }
}

#[test]
fn members_follow_reexports_and_chained_dependencies() {
    Workspace::new()
        .publish("solid", SOLID, &[])
        .publish("model", MODEL, &["solid"])
        .assert_output(
            &["model"],
            "module app\nuse package(Model).model.{Body, robot}\nfn main() -> int { let _ = println(\"{robot(3).reach().put().total} {Body.of(2).size}\"); 0 }\n",
            "12 2\n",
        );
}

#[test]
fn member_visibility_effects_and_ownership_are_checked_at_the_boundary() {
    let workspace = Workspace::new().publish("solid", SOLID, &[]);
    for (source, code) in [
        ("fn main() -> int = mesh(1).secret()", "language."),
        (
            "fn main() -> int { let _ = mesh(1).total(); 0 }",
            "language.prop.called",
        ),
        (
            "@pure\nfn quiet() -> () = mesh(1).report()\nfn main() -> int = 0",
            "effects.",
        ),
        (
            "fn main() -> int { let _ = mesh(1).named(true); 0 }",
            "typeclass.",
        ),
        (
            "impl Mesh { fn mine(self) -> int = 1 }\nfn main() -> int = 0",
            "typeclass.inherent.owner_not_local",
        ),
    ] {
        let source = format!("module app\nuse package(Solid).solid.{{Mesh, mesh}}\n{source}\n");
        workspace.write("consumer.reml", source.as_bytes());
        let mut options = workspace.lock("consumer", &["solid"]);
        options.push("consumer.reml".into());
        let output = workspace.run(
            &frontend(),
            &["--no-runtime-phase", "--output", "json"],
            &options,
        );
        let diagnostics = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(1), "{source}: {diagnostics}");
        assert!(diagnostics.contains(code), "{source}: {diagnostics}");
    }
}

const NAMES: &str = r#"module names
pub trait Named {
  fn name(self) -> string
  fn twice(self) -> string = "{self.name()}{self.name()}"
  fn wrapped(self) -> string = hidden(self.name())
}
pub trait Score { fn score(self, k: int) -> int }
fn hidden(text: string) -> string = "<{text}>"
fn value_name<T>(value: T) -> string where T: Named = value.name()
pub struct P { x: int }
impl Named for P { fn name(self) -> string = "p{self.x}" }
impl Named for int { fn name(self) -> string = "i{self}" }
pub fn show<T>(value: T) -> string where T: Named = value.name()
pub fn both<T>(value: T) -> string where T: Named = "{show(value)}+{value.wrapped()}"
pub fn mapped<T>(value: T) -> string where T: Named { let f = () => value_name(value); f() }
pub fn paired<T>(value: T) -> string where T: Named = both(Pair(value, value))
pub fn total<T>(a: T, b: T) -> int where T: Score = a.score(b.score(1))
pub fn sum<T>(a: T, b: T) -> T where T: Add = a + b + b
pub fn scale<T>(a: T, k: float) -> T where T: Mul<float> = a * k
pub type Pair<T> = | Pair(T, T)
impl<T> Named for Pair<T> where T: Named {
  fn name(self) -> string = match self with | Pair(a, b) -> "({a.name()},{b.name()})"
}
impl<T> Add<Pair<T>> for Pair<T> where T: Add {
  type Output = Pair<T>
  fn add(self, o: Pair<T>) -> Pair<T> = match (self, o) with | (Pair(a, b), Pair(c, d)) -> Pair(a + c, b + d)
}
pub fn pair<T>(value: T) -> Pair<T> = Pair(value, value)
pub fn first<T>(value: Pair<T>) -> T = match value with | Pair(a, _) -> a
"#;

const RELAY: &str = r#"module relay
use package(Names).names.{Named, both, show}
pub type R = | R(string)
impl Named for R { fn name(self) -> string = match self with | R(text) -> text }
pub fn relay<T>(value: T) -> string where T: Named = "[{both(value)}]"
pub fn own() -> string = show(R("own"))
pub fn make(text: string) -> R = R(text)
"#;

const OTHER: &str = r#"module other
use package(Names).names.{Named, show}
pub fn other<T>(value: T) -> string where T: Named = "({show(value)})"
"#;

const HOLDERS: &str = r#"module holders
use package(Names).names.{Named, pair}
pub trait Local { fn weight(self) -> int }
impl Local for int { fn weight(self) -> int = self }
fn hidden<V>(value: V) -> string where V: Named = "[{value.name()}]"
pub trait Holder {
  fn hold<V>(self, other: V) -> string where V: Named
  fn echo<V>(self, other: V) -> string where V: Named = "{other.name()}{other.name()}"
  fn boxed<V>(self, other: V) -> string where V: Named = hidden(other)
  fn heavy<V>(self, other: V) -> int where V: Local = other.weight() * 2
}
pub struct Shelf { base: int }
impl Holder for Shelf {
  fn hold<V>(self, other: V) -> string where V: Named = "{self.base}{pair(other).name()}"
}
pub fn holding<X, V>(holder: X, value: V) -> string where X: Holder, V: Named =
  "{holder.hold(value)} {holder.echo(pair(value))} {holder.boxed(value)}"
"#;

/// メソッド自身の制約は、宣言したパッケージの名前で解決する。
/// 利用側は、制約のトレイトを取り込まなくてもよく、同じ名前の別のトレイトを持ってもよい。
#[test]
fn bounds_of_trait_methods_cross_package_boundaries() {
    let workspace =
        Workspace::new()
            .publish("names", NAMES, &[])
            .publish("holders", HOLDERS, &["names"]);
    workspace.assert_output(
        &["holders", "names"],
        r#"module app
use package(Holders).holders.{Holder, Local, Shelf, holding}
use package(Names).names
struct Q { y: int }
trait Named { fn title(self) -> int }
impl Named for Q { fn title(self) -> int = self.y * 100 }
impl names.Named for Q { fn name(self) -> string = "q{self.y}" }
impl Local for Q { fn weight(self) -> int = self.y }
struct Own { k: int }
impl Holder for Own {
  fn hold<V>(self, other: V) -> string where V: names.Named = "{self.k}{other.name()}"
}
fn main() -> int {
  let (q, shelf, own) = (Q { y: 1 }, Shelf { base: 7 }, Own { k: 8 })
  let _ = println("{shelf.hold(q)} {shelf.echo(2)} {shelf.boxed(q)} {shelf.heavy(q)}")
  let _ = println("{own.hold(q)} {own.echo(q)} {own.boxed(3)} {own.heavy(4)} {q.title()}")
  let _ = println("{holding(own, q)} {holding(shelf, 5)}")
  0
}
"#,
        "7(q1,q1) i2i2 [q1] 2\n8q1 q1q1 [i3] 8 100\n8q1 (q1,q1)(q1,q1) [q1] 7(i5,i5) (i5,i5)(i5,i5) [i5]\n",
    );
}

/// 依存パッケージの関数が、そのパッケージの知らない実装を辞書で受け取る。
#[test]
fn a_consumer_passes_its_own_implementations_to_a_dependency() {
    let workspace = Workspace::new().publish("names", NAMES, &[]);
    workspace.assert_output(
        &["names"],
        r#"module app
use package(Names).names.{Named, P, Score, both, mapped, scale, show, sum, total}
use std.math.linear.vec3
struct Q { y: int }
impl Named for Q { fn name(self) -> string = "q{self.y}" }
type B = | B(string, string, int)
impl Named for B { fn name(self) -> string = match self with | B(a, b, c) -> "{a}{b}{c}" }
enum Z = | A | C(int)
impl Score for Z { fn score(self, k: int) -> int = match self with | Z.A -> k + 100 | Z.C(n) -> k + n }
struct V { x: float, y: float }
impl Add<V> for V { type Output = V; fn add(self, o: V) -> V = V { x: self.x + o.x, y: self.y + o.y } }
impl Mul<float> for V { type Output = V; fn mul(self, k: float) -> V = V { x: self.x * k, y: self.y * k } }
fn mine<T>(value: T) -> string where T: Named = both(value)
fn main() -> int {
  let q = Q { y: 1 }
  let b = B("x", "y", 3)
  let f: fn(Q) -> string = show
  let _ = println("{show(q)} {both(q)} {mapped(q)} {f(q)} {mine(q)} {mine(P { x: 7 })} {both(b)}")
  let _ = println("{q.twice()} {q.wrapped()} {b.wrapped()} {P { x: 2 }.wrapped()}")
  let r = sum(V { x: 1, y: 2 }, V { x: 3, y: 4 })
  let _ = println("{r.x} {scale(r, 2).y} {sum(1, 2)} {scale(sum(vec3(1, 2, 3), vec3(1, 1, 1)), 2).y} {total(Z.A, Z.C(3))}")
  0
}
"#,
        "q1 q1+<q1> q1 q1 q1+<q1> p7+<p7> xy3+<xy3>\nq1q1 <q1> <xy3> <p2>\n7 20 5 8 104\n",
    );
}

/// 辞書が、パッケージの連なりと合流を越えて同じ実装を指す。
#[test]
fn dictionaries_cross_chained_and_joined_dependencies() {
    Workspace::new()
        .publish("names", NAMES, &[])
        .publish("relay", RELAY, &["names"])
        .publish("other", OTHER, &["names"])
        .assert_output(
            &["names", "relay", "other"],
            r#"module app
use package(Names).names.{Named, P}
use package(Relay).relay.{make, own, relay}
use package(Other).other.other
struct Q { y: int }
impl Named for Q { fn name(self) -> string = "q{self.y}" }
fn main() -> int {
  let (r, s) = (make("r"), make("s"))
  let _ = println("{relay(Q { y: 1 })} {relay(r)} {relay(P { x: 1 })} {own()}")
  let _ = println("{other(Q { y: 2 })} {other(s)}")
  0
}
"#,
            "[q1+<q1>] [r+<r>] [p1+<p1>] own\n(q2) (s)\n",
        );
}

/// 標準モジュールのトレイトは、どのパッケージで実装しても同じ定義になる。
#[test]
fn implementations_of_standard_module_traits_cross_package_boundaries() {
    const COLORS: &str = r#"module colors
use std.encode.data.{Data, Decode, Encode, field, from_json, mismatch, to_json}
use std.encode.json as Json
pub type Color = | Red | Blue
impl Encode for Color {
  fn encode(self: Self) -> Result<Data, EncodeError> = Ok(match self with
    | .Red -> Data.Text("red")
    | .Blue -> Data.Text("blue"))
}
impl Decode for Color {
  fn decode(data: Data) -> Result<Self, DecodeError> = match data with
    | Data.Text("red") -> Ok(Red)
    | Data.Text("blue") -> Ok(Blue)
    | _ -> Err(mismatch("color", data))
}
pub fn show<T>(value: T) -> string where T: Encode = match to_json(value) with
  | .Ok(json) -> Json.stringify(Some(json))
  | .Err(error) -> error.message
pub fn read<T>(text: string) -> Result<T, DecodeError> where T: Decode = from_json(try Json.parse(text))
"#;
    Workspace::new().publish("colors", COLORS, &[]).assert_output(
        &["colors"],
        r#"module app
use package(Colors).colors.{Color, read, show}
use std.encode.data.{Data, Decode, Encode, field, to_json}
use std.encode.json as Json
type Pen = | Pen(Color, int)
impl Encode for Pen {
  fn encode(self: Self) -> Result<Data, EncodeError> = match self with
    | Pen(color, size) -> Ok(Data.Items([try color.encode(), Data.Int(size)]))
}
impl Decode for Pen {
  fn decode(data: Data) -> Result<Self, DecodeError> = Ok(Pen(try field(data, "color"), try field(data, "size")))
}
fn copy(text: string) -> Result<string, DecodeError> {
  let pens: List<Pen> = try read(text)
  Ok(show(pens))
}
fn say(text: string) {
  let _ = println(match copy(text) with
    | .Ok(value) -> value
    | .Err(error) -> error.message)
}
fn main() -> int {
  say("[{{\"color\": \"red\", \"size\": 3}}]")
  say("[{{\"color\": 1, \"size\": 3}}]")
  0
}
"#,
        "[[\"red\",3]]\n$[0].color: expected color, found int\n",
    );
}

/// パッケージのトレイトは、標準の入れ物にも実装できる。
#[test]
fn package_traits_are_implemented_for_standard_collections() {
    const TAGS: &str = r#"module tags
use std.collections.map as Map
pub trait Tag { fn tag(self: Self) -> string }
impl Tag for int { fn tag(self: Self) -> string = "int {self}" }
impl<T> Tag for List<T> where T: Tag, T: Shareable {
  fn tag(self: Self) -> string {
    var text = "list"
    for value in self { text = text + " " + value.tag() }
    text
  }
}
impl Tag for Map<string, int> { fn tag(self: Self) -> string = "map " + [for (name, _) in Map.to_list(self) -> name.len()].tag() }
"#;
    Workspace::new().publish("tags", TAGS, &[]).assert_output(
        &["tags"],
        r#"module app
use package(Tags).tags.Tag
use std.collections.map as Map
fn main() -> int {
  let rows: List<List<int>> = [[1, 2], [3]]
  let sizes: Map<string, int> = Map.empty().insert("abc", 1)
  let _ = println("{rows.tag()}; {sizes.tag()}")
  0
}
"#,
        "list list int 1 int 2 list int 3; map list int 3\n",
    );
}

#[test]
fn conditional_implementations_cross_package_boundaries() {
    Workspace::new().publish("names", NAMES, &[]).assert_output(
        &["names"],
        r#"module app
use package(Names).names.{Named, first, pair, show, sum}
struct Q { y: int }
impl Named for Q { fn name(self) -> string = "q{self.y}" }
impl Add<Q> for Q { type Output = Q; fn add(self, o: Q) -> Q = Q { y: self.y + o.y } }
type Box<T> = | Box(T)
impl<T> Named for Box<T> where T: Named {
  fn name(self) -> string = match self with | Box(value) -> "b{value.name()}"
  fn twice(self) -> string = "t"
  fn wrapped(self) -> string = "w"
}
fn wrap<T>(value: T) -> string where T: Named = pair(value).name()
fn main() -> int {
  let q = Q { y: 1 }
  let _ = println("{pair(q).name()} {pair(pair(4)).name()} {pair(q).twice()} {wrap(q)} {wrap(6)}")
  let _ = println("{show(pair(q))} {show(Box(3))} {show(pair(Box(q)))} {Box(3).twice()}")
  let r = pair(q) + pair(q)
  let _ = println("{first(r).y} {first(sum(r, r)).y} {first(sum(pair(2), pair(3)))}")
  0
}
"#,
        "(q1,q1) ((i4,i4),(i4,i4)) (q1,q1)(q1,q1) (q1,q1) (i6,i6)\n(q1,q1) bi3 (bq1,bq1) t\n2 6 8\n",
    );
}

#[test]
fn default_bodies_read_the_constants_of_each_implementation() {
    const SIDED: &str = r#"module sided
pub trait Sided {
  const SIDES: int
  fn unit() -> Self
  fn size(self) -> int
  fn total(self) -> int = self.size() * Self.SIDES + SIDES
  fn over(self) -> int { let unit: Self = Self.unit(); self.size() - unit.size() }
}
impl Sided for int { const SIDES: int = 1; fn unit() -> Self = 2; fn size(self) -> int = self }
pub fn all<T>(value: T) -> int where T: Sided = value.total() + value.over()
"#;
    Workspace::new().publish("sided", SIDED, &[]).assert_output(
        &["sided"],
        r#"module app
use package(Sided).sided.{Sided, all}
struct Q { y: int }
impl Sided for Q { const SIDES: int = 4; fn unit() -> Self = Q { y: 1 }; fn size(self) -> int = self.y }
struct R { z: int }
impl Sided for R { const SIDES: int = 10; fn unit() -> Self = R { z: 3 }; fn size(self) -> int = self.z }
fn main() -> int {
  let q = Q { y: 5 }
  let r = R { z: 7 }
  let _ = println("{q.total()} {r.total()} {q.over()} {r.over()} {all(q)} {all(r)} {all(6)}")
  0
}
"#,
        "24 80 4 4 28 84 11\n",
    );
}

#[test]
fn generic_functions_compose_implementations_across_packages() {
    Workspace::new()
        .publish("names", NAMES, &[])
        .publish("relay", RELAY, &["names"])
        .assert_output(
            &["names", "relay"],
            r#"module app
use package(Names).names.{Named, pair, paired, show}
use package(Relay).relay.{make, relay}
struct Q { y: int }
impl Named for Q { fn name(self) -> string = "q{self.y}" }
type Box<T> = | Box(T)
impl<T> Named for Box<T> where T: Named {
  fn name(self) -> string = match self with | Box(value) -> "b{value.name()}"
}
fn boxed<T>(value: T) -> string where T: Named = relay(Box(pair(value)))
fn deep<T>(value: T) -> string where T: Named = paired(Box(Box(value)))
fn main() -> int {
  let q = Q { y: 1 }
  let r = make("r")
  println("{boxed(q)} {boxed(2)} {boxed(r)}")
  println("{paired(q)} {deep(3)} {show(Box(4))} {Box(5).twice()}{Box(5).wrapped()}")
  0
}
"#,
            "[b(q1,q1)+<b(q1,q1)>] [b(i2,i2)+<b(i2,i2)>] [b(r,r)+<b(r,r)>]\n\
             (q1,q1)+<(q1,q1)> (bbi3,bbi3)+<(bbi3,bbi3)> bi4 bi5bi5<bi5>\n",
        );
}

#[test]
fn implementations_of_dependency_traits_are_checked() {
    let workspace = Workspace::new().publish("names", NAMES, &[]);
    for (source, code) in [
        (
            "struct Q { y: int }\nfn main() -> int { let _ = show(Q { y: 1 }); 0 }",
            "typeclass.obligation.missing",
        ),
        (
            "impl Named for P { fn name(self) -> string = \"again\" }\nfn main() -> int = 0",
            "typeclass.",
        ),
    ] {
        workspace.write(
            "consumer.reml",
            format!("module app\nuse package(Names).names.{{Named, P, show}}\n{source}\n")
                .as_bytes(),
        );
        let mut options = workspace.lock("consumer", &["names"]);
        options.push("consumer.reml".into());
        let output = workspace.run(
            &frontend(),
            &["--no-runtime-phase", "--output", "json"],
            &options,
        );
        assert_eq!(output.status.code(), Some(1), "{source}: {output:?}");
        let diagnostics = String::from_utf8_lossy(&output.stdout);
        assert!(diagnostics.contains(code), "{source}: {diagnostics}");
    }
}

/// 自分を呼ぶたびに型が大きくなる関数は、必要な実装が限りなく増えるので拒否する。
#[test]
fn a_function_that_keeps_growing_its_type_is_rejected() {
    let workspace = Workspace::new();
    let source = r#"trait Named { fn name(self) -> string }
impl Named for int { fn name(self) -> string = "{self}" }
type Pair<T> = | Pair(T, T)
impl<T> Named for Pair<T> where T: Named {
  fn name(self) -> string = match self with | Pair(a, b) -> "({a.name()}, {b.name()})"
}
fn grow<T>(count: int, value: T) -> string where T: Named =
  if count == 0 then value.name() else grow(count - 1, Pair(value, value))
fn main() -> int { let _ = println(grow(2, 1)); 0 }
"#;
    workspace.write("grow.reml", source.as_bytes());
    for engine in ["mir", "aot"] {
        let output = workspace.run(
            Path::new(env!("CARGO_BIN_EXE_reml")),
            &["run", "--engine", engine, "grow.reml"],
            &[],
        );
        assert_ne!(output.status.code(), Some(0), "{engine}: {output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("language.trait.dictionary_recursion: `grow`"),
            "{engine}: {output:?}"
        );
    }
}

#[test]
fn records_and_derived_types_convert_across_package_boundaries() {
    const USERS: &str = r#"module users
use std.encode.data.{Encode, Decode, to_json}
@derive(Encode, Decode)
pub enum Role = | Admin | Member(int)
pub type User = { name: string, role: Role, mail: Option<string> }
pub fn save(user: User) -> Result<Json, EncodeError> = to_json(user)
"#;
    let workspace = Workspace::new().publish("users", USERS, &[]);
    let artifact = workspace.artifact("users");
    // レコードの変換は利用側でも作れるので、発行するのは直和型の実装だけ。
    assert_eq!(artifact.impls.len(), 2, "{:?}", artifact.impls);
    workspace.assert_output(
        &["users"],
        r#"module app
use package(Users).users.{Role, User, save}
use std.encode.data.{Encode, Decode, from_json, to_json}
use std.encode.json as Json
type Team = { users: List<User>, lead: Role }
fn text(json: Result<Json, EncodeError>) -> string = match json with
  | .Ok(json) -> Json.stringify(Some(json))
  | .Err(error) -> error.message
fn trip(json: Json) -> string {
  let team: Result<Team, DecodeError> = from_json(json)
  match team with | .Ok(team) -> text(to_json(team)) | .Err(error) -> error.message
}
fn main() -> int {
  let user: User = { name: "a", role: Role.Member(3), mail: None }
  let team: Team = { users: [user], lead: Role.Admin }
  let _ = println(text(save(user)))
  let _ = match to_json(team) with
    | .Ok(json) -> println(trip(json))
    | .Err(error) -> println(error.message)
  let _ = println(trip(Json.null()))
  0
}
"#,
        "{\"name\":\"a\",\"role\":{\"type\":\"Member\",\"value\":3}}\n\
         {\"lead\":{\"type\":\"Admin\"},\"users\":[{\"name\":\"a\",\"role\":{\"type\":\"Member\",\"value\":3}}]}\n\
         $: expected table, found null\n",
    );
    // `std.encode.data` を導入しない利用側でも、変換を使う関数を呼べる。
    workspace.assert_output(
        &["users"],
        "module app\nuse package(Users).users.{Role, save}\nuse std.encode.json as Json\nfn main() -> int { let _ = match save({ name: \"b\", role: Role.Admin, mail: Some(\"m\") }) with | .Ok(json) -> println(Json.stringify(Some(json))) | .Err(_) -> println(\"error\"); 0 }\n",
        "{\"mail\":\"m\",\"name\":\"b\",\"role\":{\"type\":\"Admin\"}}\n",
    );
}

/// 依存パッケージの `@link` は、利用側が何も書かなくても効く。
#[cfg(target_os = "macos")]
#[test]
fn a_dependency_carries_its_link_requests() {
    let workspace = Workspace::new().publish(
        "sound",
        r#"module sound
@link(framework: "AudioToolbox")
extern "C" { fn AudioComponentCount(description: Option<CPtr<u8>>) -> u32; }
pub fn available() -> bool = unsafe AudioComponentCount(None) as int >= 0
"#,
        &[],
    );
    workspace.assert_engines(
        &["aot"],
        &["sound"],
        "module app\nuse package(Sound).sound.available\nfn main() -> int { let _ = println(\"{available()}\"); 0 }\n",
        "true\n",
    );
}

/// 依存パッケージの関数も、C の関数ポインタとして渡せる。
#[cfg(target_os = "macos")]
#[test]
fn c_calls_a_function_of_a_dependency() {
    let workspace = Workspace::new().publish(
        "order",
        r#"module order
use base.intrinsics as C
use std.interop.c.function.FnPtr
pub fn descending(a: CPtr<i64>, b: CPtr<i64>) -> i32 = unsafe {
  let x = C.load_unchecked(a)
  let y = C.load_unchecked(b)
  if x > y { -1 as i32 } else if x < y { 1 as i32 } else { 0 as i32 }
}
pub fn pointer() -> FnPtr<(CPtr<i64>, CPtr<i64>), i32> = descending
"#,
        &[],
    );
    workspace.assert_engines(
        &["aot"],
        &["order"],
        r#"module app
use package(Order).order as Order
use base.intrinsics as C
use std.interop.c.function.FnPtr
extern "C" {
  fn malloc(size: u64) -> CMutPtr<i64>;
  fn free(memory: CMutPtr<i64>);
  fn qsort(base: CMutPtr<i64>, count: u64, size: u64, compare: FnPtr<(CPtr<i64>, CPtr<i64>), i32>);
}
fn sorted(compare: FnPtr<(CPtr<i64>, CPtr<i64>), i32>) -> i64 = unsafe {
  let values = malloc(16)
  C.store_unchecked(values, 10)
  C.store_unchecked(C.offset_mut(values, 1), 30)
  qsort(values, 2, 8, compare)
  let first = C.load_unchecked(values)
  free(values)
  first
}
fn main() -> int { let _ = println("{sorted(Order.descending)} {sorted(Order.pointer())}"); 0 }
"#,
        "30 30\n",
    );
}

/// 標準の `base.intrinsics.Held<T>` と同じ全パスの型も、依存の型として受け渡せる。
#[test]
fn a_dependency_module_may_share_its_name_with_the_standard_library() {
    let library = r#"module base.intrinsics
pub trait Named { fn name(self) -> string }
pub struct Held { item: int }
pub type Choice =
  | Nothing
  | Chosen(Held)
impl Held { pub fn double(self) -> int = self.item * 2 }
impl Named for Held { fn name(self) -> string = "held {self.item}" }
pub fn held(item: int) -> Held = Held { item: item }
pub fn pick(held: Held) -> Choice = .Chosen(held)
pub let first: Held = Held { item: 1 }
"#;
    let app = r#"module app
use package(Layered).base.intrinsics as Mine
use package(Layered).base.intrinsics.{Held, Named, held, first}
use base.intrinsics as C
fn empty(address: Option<CPtr<C.Held<int>>>) -> bool = address == None
fn double(value: Mine.Held) -> int = value.double()
fn main() -> int {
  let value = held(4)
  println(if empty(None) { "{double(value)} {value.name()} {first.item}" } else { "" })
  println(match Mine.pick(value) with | .Chosen(value) -> "{value.item}" | .Nothing -> "none")
  0
}
"#;
    Workspace::new()
        .publish("layered", library, &[])
        .assert_output(&["layered"], app, "8 held 4 1\n4\n");
}
