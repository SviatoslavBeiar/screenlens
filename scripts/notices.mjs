// Build-time only. Retain the package identity even if a package has only SPDX metadata.
import { execFileSync } from "node:child_process"
import { readFileSync, readdirSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

const root = fileURLToPath(new URL("../", import.meta.url))
const sections = []
function notices(dir, name, version, license) {
  const files = readdirSync(dir, { withFileTypes: true })
    .filter(entry => entry.isFile() && /^(license|licence|copying|notice|copyright)([-_.]|$)/i.test(entry.name))
    .map(entry => entry.name).sort()
  sections.push([name + " " + version + " (" + (license || "see upstream") + ")",
    ...files.map(file => readFileSync(join(dir, file), "utf8"))].join("\n"))
}

const lock = JSON.parse(readFileSync(join(root, "package-lock.json"), "utf8"))
for (const [path, pkg] of Object.entries(lock.packages)) {
  if (!path || pkg.dev) continue
  notices(join(root, path), path.split("node_modules/").pop(), pkg.version, pkg.license)
}
const cargo = JSON.parse(execFileSync("cargo", ["metadata", "--locked", "--offline",
  "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"], {
  cwd: join(root, "src-tauri"), encoding: "utf8", maxBuffer: 32 * 1024 * 1024
}))
for (const pkg of cargo.packages) {
  if (pkg.source) notices(dirname(pkg.manifest_path), pkg.name, pkg.version, pkg.license)
}
writeFileSync(process.argv[2], sections.sort().join("\n\n--------------------------------\n\n"))
