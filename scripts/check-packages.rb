#!/usr/bin/env ruby
# Check what scripts/packages.sh wrote, as far as it can be checked without
# Homebrew or winget (neither is installed or run):
#   scripts/check-packages.rb <out-dir> <SHA256SUMS.txt>
# - the Ruby files compile (syntax only)
# - every download in the formula and the cask has the sum from SHA256SUMS.txt
# - the winget files parse, have the required keys of schema 1.28.0, sit in the
#   folder their identifier and version name, and their installer matches the sums
# This is not the full JSON schema. `winget validate` on Windows is the full
# check; docs/packages.md says when to run it. Exits 1 and lists every problem.
require "yaml"

out, sums_path = ARGV
abort "Usage: scripts/check-packages.rb <out-dir> <SHA256SUMS.txt>" unless out && sums_path

problems = []
problem = ->(file, text) { problems << "#{file}: #{text}" }

sums = {}
File.readlines(sums_path).each do |line|
  hash, name = line.split
  sums[name.sub(/\A\*/, "")] = hash if hash && name
end

versions = {}
rel = ->(path) { path.sub("#{out.chomp('/')}/", "") }

# --- Homebrew -------------------------------------------------------------
Dir[File.join(out, "{Formula,Casks}", "*.rb")].sort.each do |path|
  name = rel.(path)
  text = File.read(path)
  begin
    RubyVM::InstructionSequence.compile_file(path)
  rescue SyntaxError => e
    problem.(name, "Ruby syntax error: #{e.message.lines.first.to_s.strip}")
    next
  end
  version = text[/^\s*version "([^"]+)"/, 1]
  problem.(name, "no version line") unless version
  versions[name] = version
  shas = text.scan(/^\s*sha256 "([^"]*)"/).flatten
  urls = text.scan(/^\s*url "([^"]+)"/).flatten.map { |u| u.gsub('#{version}', version.to_s) }
  problem.(name, "no url") if urls.empty?
  urls.each do |url|
    m = url.match(%r{\Ahttps://github\.com/nijkampr/sonostune/releases/download/v([^/]+)/([^/]+)\z})
    unless m
      problem.(name, "url #{url} is not a file of a sonostune release")
      next
    end
    problem.(name, "url #{url} is not for version #{version}") unless m[1] == version
    file = m[2]
    if !sums.key?(file)
      problem.(name, "#{file} is not in SHA256SUMS.txt")
    elsif !shas.include?(sums[file])
      problem.(name, "no sha256 in the file matches the sum of #{file} in SHA256SUMS.txt")
    end
  end
  shas.each { |s| problem.(name, "sha256 #{s} is not a sum in SHA256SUMS.txt") unless sums.value?(s) }
end

# --- winget ----------------------------------------------------------------
manifest_version = "1.28.0"
arch = %w[x86 x64 arm arm64 neutral]
ident_part = '[^\.\s\\\\/:\*\?"<>\|\x01-\x1f]{1,32}'
ident = /\A#{ident_part}(\.#{ident_part}){1,7}\z/

dirs = Dir[File.join(out, "manifests", "*", "*", "*", "*")].select { |d| File.directory?(d) }.sort
problem.("manifests", "no manifest folder (manifests/<letter>/<publisher>/<package>/<version>)") if dirs.empty?
dirs.each do |dir|
  dname = rel.(dir)
  _, letter, publisher, package, version = rel.(dir).split("/")
  docs = {}
  versions[dname] = version
  Dir[File.join(dir, "*.yaml")].sort.each do |path|
    name = rel.(path)
    begin
      doc = YAML.safe_load(File.read(path))
    rescue StandardError => e
      problem.(name, "not valid YAML: #{e.message.lines.first.to_s.strip}")
      next
    end
    unless doc.is_a?(Hash)
      problem.(name, "is not a YAML mapping")
      next
    end
    docs[doc["ManifestType"]] = [name, doc]
    problem.(name, "ManifestVersion is #{doc['ManifestVersion'].inspect}, not #{manifest_version}") unless doc["ManifestVersion"].to_s == manifest_version
    problem.(name, "PackageVersion is #{doc['PackageVersion'].inspect}, but the folder says #{version}") unless doc["PackageVersion"].to_s == version
    id = doc["PackageIdentifier"].to_s
    problem.(name, "PackageIdentifier #{id.inspect} is not Publisher.Package") unless id =~ ident
    problem.(name, "PackageIdentifier #{id} does not match the folder #{publisher}.#{package}") unless id == "#{publisher}.#{package}"
    problem.(name, "file name does not start with the PackageIdentifier") unless File.basename(path).start_with?(id)
    required = { "version" => %w[DefaultLocale], "defaultLocale" => %w[PackageLocale Publisher PackageName License ShortDescription], "installer" => %w[Installers] }[doc["ManifestType"]]
    if required.nil?
      problem.(name, "ManifestType is #{doc['ManifestType'].inspect}, expected version, defaultLocale or installer")
      next
    end
    required.each { |k| problem.(name, "missing #{k}") if doc[k].nil? || doc[k].to_s.empty? }
  end
  %w[version defaultLocale installer].each { |t| problem.(dname, "no #{t} manifest") unless docs[t] }
  problem.(dname, "folder letter #{letter} is not the lower case first letter of #{publisher}") unless letter == publisher.to_s[0].to_s.downcase

  if (v = docs["version"]) && (l = docs["defaultLocale"])
    problem.(v[0], "DefaultLocale #{v[1]['DefaultLocale']} but the locale file is #{l[1]['PackageLocale']}") unless v[1]["DefaultLocale"] == l[1]["PackageLocale"]
  end
  next unless (i = docs["installer"])
  iname, inst = i
  installers = inst["Installers"]
  unless installers.is_a?(Array) && !installers.empty?
    problem.(iname, "Installers is empty")
    next
  end
  installers.each_with_index do |entry, n|
    where = "Installers[#{n}]"
    problem.(iname, "#{where} has Architecture #{entry['Architecture'].inspect}, expected one of #{arch.join(', ')}") unless arch.include?(entry["Architecture"])
    url = entry["InstallerUrl"].to_s
    m = url.match(%r{\Ahttps://github\.com/nijkampr/sonostune/releases/download/v([^/]+)/([^/]+)\z})
    if m.nil?
      problem.(iname, "#{where} InstallerUrl #{url.inspect} is not a file of a sonostune release")
    else
      problem.(iname, "#{where} InstallerUrl is for version #{m[1]}, not #{version}") unless m[1] == version
      sha = entry["InstallerSha256"].to_s
      problem.(iname, "#{where} InstallerSha256 is not 64 hex digits") unless sha =~ /\A[A-Fa-f0-9]{64}\z/
      if !sums.key?(m[2])
        problem.(iname, "#{where} InstallerUrl names #{m[2]}, which is not in SHA256SUMS.txt")
      elsif !sums[m[2]].casecmp(sha).zero?
        problem.(iname, "#{where} InstallerSha256 is not the sum of #{m[2]} in SHA256SUMS.txt")
      end
    end
    type = entry["InstallerType"] || inst["InstallerType"]
    problem.(iname, "#{where} has no InstallerType") unless type
    next unless type == "zip"
    nested_type = entry["NestedInstallerType"] || inst["NestedInstallerType"]
    nested = entry["NestedInstallerFiles"] || inst["NestedInstallerFiles"]
    problem.(iname, "a zip needs NestedInstallerType") unless nested_type
    if !nested.is_a?(Array) || nested.empty?
      problem.(iname, "a zip needs NestedInstallerFiles")
    else
      nested.each do |f|
        problem.(iname, "NestedInstallerFiles needs a RelativeFilePath") if f["RelativeFilePath"].to_s.empty?
        problem.(iname, "PortableCommandAlias only works with NestedInstallerType portable") if f["PortableCommandAlias"] && nested_type != "portable"
      end
      problem.(iname, "only a portable zip may list more than one nested file") if nested.size > 1 && nested_type != "portable"
    end
  end
end

if versions.values.uniq.size > 1
  problems << "the files are not for one version: #{versions.map { |k, v| "#{k} #{v}" }.join(', ')}"
end

if problems.empty?
  puts "Packages look right."
else
  problems.each { |p| warn "problem: #{p}" }
  exit 1
end
