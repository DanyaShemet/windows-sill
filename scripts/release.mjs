// Випуск версії: pnpm release 0.2.0
// Підписує інсталятор ключем ~/.tauri/sill.key і викладає реліз, з якого оновлюються встановлені копії.
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'

const REPO = 'DanyaShemet/windows-sill'
const run = (command, args, options = {}) => execFileSync(command, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], ...options })
const show = (line, env = {}) => execFileSync(line, { shell: true, stdio: 'inherit', env: { ...process.env, ...env } })
const stop = (reason) => {
  console.error(reason)
  process.exit(1)
}

const version = process.argv[2]
const key = join(homedir(), '.tauri', 'sill.key')
if (!/^\d+\.\d+\.\d+$/.test(version ?? '')) stop('Версія має вигляд 0.2.0: pnpm release 0.2.0')
if (!existsSync(key)) stop(`Немає ключа підпису ${key}. Без нього встановлені копії не приймуть оновлення.`)
if (run('git', ['branch', '--show-current']).trim() !== 'main') stop('Випускати треба з гілки main.')
if (run('git', ['status', '--porcelain']).trim()) stop('Є незакомічені зміни.')
if (run('git', ['tag', '-l', `v${version}`]).trim()) stop(`Версія ${version} уже була.`)

// Версію програми Tauri бере з package.json, а властивості sill.exe з Cargo.toml. Cargo.lock cargo оновить сам.
const versioned = ['package.json', 'src-tauri/Cargo.toml', 'src-tauri/Cargo.lock']
const before = versioned.map((file) => readFileSync(file, 'utf8'))
writeFileSync(versioned[0], before[0].replace(/"version": "[^"]+"/, `"version": "${version}"`))
writeFileSync(versioned[1], before[1].replace(/^version = "[^"]+"/m, `version = "${version}"`))
try {
  show('pnpm test')
  show('cargo test --manifest-path src-tauri/Cargo.toml')
  show('pnpm tauri build', { TAURI_SIGNING_PRIVATE_KEY: readFileSync(key, 'utf8'), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '' })
} catch {
  versioned.forEach((file, i) => writeFileSync(file, before[i]))
  stop('Реліз не створено, версію повернуто.')
}

const name = `Sill_${version}_x64-setup.exe`
const installer = `src-tauri/target/release/bundle/nsis/${name}`
const latest = 'src-tauri/target/release/bundle/latest.json'
writeFileSync(latest, JSON.stringify({
  version,
  pub_date: new Date().toISOString(),
  platforms: { 'windows-x86_64': { url: `https://github.com/${REPO}/releases/download/v${version}/${name}`, signature: readFileSync(`${installer}.sig`, 'utf8') } },
}, null, 2))

if (run('git', ['status', '--porcelain', ...versioned]).trim()) run('git', ['commit', '-q', '-m', `Release ${version}`, ...versioned])
run('git', ['-c', 'credential.helper=', '-c', 'credential.helper=!gh auth git-credential', 'push', '-q', 'origin', 'main'])
run('gh', ['release', 'create', `v${version}`, installer, latest, '--repo', REPO, '--target', run('git', ['rev-parse', 'HEAD']).trim(), '--title', `Sill ${version}`, '--generate-notes'], { stdio: 'inherit' })
