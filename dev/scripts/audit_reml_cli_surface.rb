#!/usr/bin/env ruby
# frozen_string_literal: true

# 言語仕様書、参照資料、ガイドに現れる `reml ...` 表記を収集し、
# baseline inventory が全表記を分類していることを検証する。

require "json"
require "pathname"

ROOT = Pathname.new(__dir__).join("../..").expand_path
DEFAULT_OUTPUT = ROOT.join(
  "tools/reml/cli-surface-baseline.json"
)

def command_id(form)
  value = form.delete_prefix("`").delete_suffix("`")
  return "root" if value == "reml" || value == "reml <command>"
  return "root.help" if value == "reml --help"
  return "root.version" if value == "reml --version" || value.start_with?("reml version ")
  return "engine.inspect" if value.start_with?("reml engine")
  return "cache" if value.start_with?("reml cache")
  return "commands.inspect" if value.start_with?("reml commands")
  return "architecture.check" if value.start_with?("reml architecture check")
  return "lsp" if value.start_with?("reml lsp")
  return "measure" if value.start_with?("reml measure")
  return "release.verify" if value.start_with?("reml release verify")
  return "release.kpi" if value.start_with?("reml release kpi")
  return "release.performance" if value.start_with?("reml release performance")
  return "schedule.check" if value.start_with?("reml schedule check")
  return "language.profile" if value.start_with?("reml language profile")
  return "language.migrate" if value.start_with?("reml language migrate")
  return "build" if value == "reml build/test" || value.start_with?("reml build")
  return "run.legacy_feature_flag" if value.start_with?("reml run -Z")
  return "run" if value.start_with?("reml run")
  return "plugin.action" if value.start_with?("reml plugin install|verify|dry-run")
  return "plugin.install" if value.start_with?("reml plugin install")
  return "plugin.verify" if value.start_with?("reml plugin verify")
  return "plugin.status" if value.start_with?("reml plugin status")
  return "plugin.revoke" if value.start_with?("reml plugin revoke")
  return "plugin.package" if value.start_with?("reml plugin package")
  return "plugin.sign" if value.start_with?("reml plugin sign")
  return "plugin.test" if value.start_with?("reml plugin test")
  return "plugin" if value.start_with?("reml plugin")
  return "capability.stage.promote" if value.start_with?("reml capability stage promote")
  return "capability.enable" if value.start_with?("reml capability enable")
  return "capability.list" if value.start_with?("reml capability list")
  return "target.validate_toolchain_verify" if value.include?("reml target validate") && value.include?("reml toolchain verify")

  simple = {
    "add" => "add",
    "ai-" => "ai",
    "audit" => "audit.fetch",
    "check" => "check",
    "contributor" => "contributor.guide",
    "debug" => "debug",
    "diagnose" => "diagnose",
    "dsl" => "dsl.list",
    "export-c" => "export-c",
    "feedback" => "feedback.submit",
    "fmt" => "fmt",
    "manifest" => "manifest",
    "new" => "new",
    "profile" => "profile",
    "publish" => "publish",
    "registry" => "registry",
    "target" => "target",
    "test" => "test",
    "toolchain" => "toolchain",
    "update" => "update"
  }
  token = value.split.fetch(1, "")
  key = simple.keys.find { |candidate| token.start_with?(candidate) }
  simple[key]
end

def implementation_stage(id)
  case id
  when "run", "root.version", "engine.inspect", "commands.inspect", "architecture.check", "lsp", "measure", "release.verify", "release.kpi", "release.performance",
       "schedule.check", "language.profile", "language.migrate"
    "implemented"
  when "root", "root.help"
    "implemented"
  when "new", "add", "update", "export-c", "build", "test", "fmt", "check", "target", "toolchain", "registry", "publish", "cache", "completion",
       "plugin.install", "plugin.verify", "plugin.action", "capability.list"
    "experimental"
  when "plugin.status", "plugin.revoke", "debug", "profile", "plugin.package", "plugin.sign", "plugin.test"
    "planned_or_deferred"
  when "run.legacy_feature_flag"
    "documented_unsupported"
  else
    "unimplemented"
  end
end

def current_owner(id)
  case id
  when "run", "build", "root", "root.help", "root.version", "run.legacy_feature_flag", "engine.inspect",
       "commands.inspect", "architecture.check", "lsp", "measure", "release.verify", "release.kpi", "release.performance",
       "schedule.check", "language.profile", "language.migrate", "new", "add", "test", "fmt", "check", "target", "toolchain", "registry", "publish", "cache",
       "completion", "plugin.install", "plugin.verify", "plugin.action", "plugin.status", "plugin.revoke", "capability.list"
    "tools/reml"
  when "diagnose"
    "compiler/frontend"
  else
    "none"
  end
end

sources = ["README.md", "README.ja.md", "docs/README.md", "spec/**/*.md", "docs/guides/**/*.md"]
sources.concat(JSON.parse(ROOT.join("docs/reference/pages.json").read).values)
files = sources.flat_map { |source| Dir[ROOT.join(source).to_s] }
# 対応表には共通の公開パスだけがあるため、併置した日本語版も調べる。
japanese = files.select { |file| File.basename(file) == "README.md" }
                .map { |file| File.join(File.dirname(file), "README.ja.md") }
files |= japanese.select { |file| File.file?(file) }
files.reject! { |file| file.match?(%r{/spec/(?:[^/]+/)*(?:cases|decisions)/}) }

forms = Hash.new { |hash, key| hash[key] = [] }
files.sort.each do |file|
  relative = Pathname.new(file).relative_path_from(ROOT).to_s
  File.foreach(file).with_index(1) do |line, line_number|
    line.scan(/`reml(?:\s+[^`]*)?`/).each do |form|
      # `__` で始まるのは、処理系が自分を呼ぶための内部の名前。
      next if form.start_with?("`reml __")

      forms[form] << { "path" => relative, "line" => line_number }
    end
  end
end

entries = forms.sort.map do |form, sources|
  id = command_id(form)
  abort("unclassified Reml CLI form: #{form}") unless id

  {
    "form" => form,
    "command_id" => id,
    "implementation_stage" => implementation_stage(id),
    "current_owner" => current_owner(id),
    "sources" => sources
  }
end

payload = {
  "schema" => "reml.cli-surface-baseline/1",
  "generated_from" => sources,
  "observed_form_count" => entries.length,
  "unclassified_form_count" => 0,
  "forms" => entries
}
encoded = JSON.pretty_generate(payload) + "\n"

if ARGV.first == "--write"
  output = Pathname.new(ARGV.fetch(1, DEFAULT_OUTPUT.to_s))
  output.dirname.mkpath
  output.write(encoded)
  puts "wrote #{output.relative_path_from(ROOT)} (#{entries.length} forms)"
else
  output = Pathname.new(ARGV.fetch(0, DEFAULT_OUTPUT.to_s))
  abort("missing baseline inventory: #{output}") unless output.file?
  actual = JSON.parse(output.read)
  abort("baseline inventory is stale; run #{File.basename(__FILE__)} --write") unless actual == payload
  puts "reml CLI surface baseline: #{entries.length} forms, 0 unclassified"
end
