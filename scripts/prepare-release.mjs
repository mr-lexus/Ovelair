// Write release metadata locally. This command never publishes or activates an update.
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'

const root = fileURLToPath(new URL('../', import.meta.url))
const read = p => readFileSync(join(root, p), 'utf8')
const config = JSON.parse(read('src-tauri/tauri.conf.json'))
const version = JSON.parse(read('package.json')).version
const release = /^\d+\.\d+\.\d+(?:-beta\.\d+)?$/
assert.match(version, release)
assert.equal(config.version, version)
assert.equal(read('src-tauri/Cargo.toml').match(/^version = "([^"]+)"/m)[1], version)
const gradle = read('android/app/build.gradle.kts')
const mobile = gradle.match(/versionName = "([^"]+)"/)[1]
const code = Number(gradle.match(/versionCode = (\d+)/)[1])
assert.match(mobile, release)
const channel = name => name.includes('-') ? 'beta' : 'stable'
const base = 'https://github.com/mr-lexus/Ovelair/releases/download/v' + version + '/'
const dir = resolve(root, 'target', 'release-' + version)
const windows = 'Ovelair-Windows-' + version + '-x64-setup.exe'
const android = 'Ovelair-Mobile-' + mobile + '.apk'
const apk = join(dir, android)
const built = join(process.env.ANDROID_HOME, 'build-tools', '36.0.0')
const run = (binary, args) => execFileSync(binary, args, { encoding: 'utf8', windowsHide: true })
const signer = run('java', ['-jar', join(built, 'lib', 'apksigner.jar'), 'verify', '--print-certs', apk])
const cert = '24709cbe8dd9930f354f3290f5bce7b5942c8068ab7f9441848b13f38a7c3ea1'
assert.equal(signer.match(/Signer #1 certificate SHA-256 digest: ([a-f0-9]+)/)?.[1], cert, 'APK signing certificate differs from the public 0.2.0 release')
const info = run(join(built, process.platform === 'win32' ? 'aapt2.exe' : 'aapt2'), ['dump', 'badging', apk])
assert.ok(info.includes("package: name='dev.accoverlay.mobile' versionCode='" + code + "' versionName='" + mobile + "'"), 'Unexpected APK metadata')
assert.ok(code > 3 && ['stable', 'beta'].every(name =>
  code > JSON.parse(read('docs/updates/android-' + name + '.json')).versionCode))
run('cargo', ['run', '--quiet', '--locked', '--release', '--manifest-path', join(root, 'src-tauri/Cargo.toml'),
  '--example', 'verify-update', '--', join(dir, windows), join(dir, windows + '.sig')])
const signature = readFileSync(join(dir, windows + '.sig'), 'utf8').trim()
const sums = []
const notes = read('RELEASE-NOTES.md').split(/^## /m)[0].split('\n').slice(1).join('\n').trim().slice(0, 1000)
function metadata(name) {
  const blob = readFileSync(join(dir, name))
  assert.ok(blob.length > 0 && blob.length <= (name === android ? 64 : 128) * 1024 * 1024)
  const sha256 = createHash('sha256').update(blob).digest('hex')
  sums.push(sha256 + '  ' + name)
  return { url: base + name, sha256, bytes: blob.length, notes }
}
const desktop = { version, channel: channel(version), platform: 'windows-x86_64', ...metadata(windows), signature }
const phone = { version: mobile, versionCode: code, tag: version, package: 'dev.accoverlay.mobile', channel: channel(mobile), platform: 'android', ...metadata(android) }
metadata(windows + '.sig')
mkdirSync(join(dir, 'updates'), { recursive: true })
const write = (p, data) => writeFileSync(join(dir, p), JSON.stringify(data, null, 2) + '\n')
write('updates/windows-' + desktop.channel + '.json', desktop)
write('updates/android-' + phone.channel + '.json', phone)
write('published.json', { version, windows, mobile })
writeFileSync(join(dir,'SHA256SUMS.txt'), sums.join('\n') + '\n')
console.log('Verified APK and Windows signatures, recorded SHA-256 and staged channel files in', dir)
