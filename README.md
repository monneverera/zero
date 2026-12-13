# 0 (zero) — tahap T5

## Build di Windows
1. Pasang Rust dari https://rustup.rs (pilih toolchain MSVC, termasuk C++ Build Tools).
2. Di folder ini:

```powershell
cargo test
cargo install --path .
zero setup
zero doctor
```

Lalu masuk ke folder project mana pun dan ketik `zero`.

## Baru di T5 (kontrol komputer lewat cua-driver)
Pasang (skrip dari repo resmi trycua/cua), lalu buka terminal baru:

```powershell
irm https://raw.githubusercontent.com/trycua/cua/main/libs/cua-driver/scripts/install.ps1 | iex
cua-driver doctor
```

- zero otomatis menyambungkannya (`cua-driver mcp`, telemetri dimatikan). Cek dengan `zero doctor` dan `/mcp`
- **Ctrl+Alt+Q** menghentikan agent dari mana saja
- Screenshot dikirim ke provider model. `computer = false` untuk mematikan
- Jendela yang jalan sebagai Administrator tidak bisa dikendalikan dari zero biasa
- Otomasi browser lewat MCP (butuh Node.js):

```toml
[mcp.browser]
command = ["npx", "@playwright/mcp@latest"]
```

## Baru di T4
- MCP (`[mcp.<nama>]` dengan `command` atau `url`), `zero mcp`; kalender/email lewat server MCP pilihanmu
- Hook: `[[hooks]]` dengan `event`, `matcher`, `command` (menerima JSON di stdin)
- Plugin: `~/.zero/plugins/<nama>/` (`plugin.toml`, `skills/`, `commands/`)
- Subagent paralel, `gh` untuk issue/PR, `/daily`, `/learn`
- `zero jobs init` lalu `zero daemon`: jadwal, pantau file, pengingat, webhook, API lokal
- `zero setup-telegram`
- `./install.ps1 -Daemon` memasang zero.exe

Tanpa orang di depan layar (daemon, API, Telegram), aksi yang butuh izin ditolak kecuali ada di `allow` job.

## Baru di T3
- Memori di `~/.zero/memory/*.md` (bisa diedit manual), `/memory`, `/memory off`, `--no-memory`
- Skill: `~/.zero/skills/<nama>/SKILL.md`. Perintah kustom: `~/.zero/commands/<nama>.md` (`$ARGUMENTS`)
- `/plan` lalu `/go`
- Catatan, to-do + pengingat (bunyi selama TUI terbuka), pengeluaran
- Web: `zero setup-search` untuk `web_search`; `web_fetch` dan `http_request` langsung jalan
- Baca PDF dan DOCX, `view_image`, `/search <kata>`
- `light_profile = "nama"` di config: profil murah untuk meringkas konteks

## Baru di T2
- `zero run "tugas" --yes` tanpa TUI
- `zero eval evals --yes` mengukur kemampuan agent (tugas 02 butuh cargo)
- `/undo` membatalkan perubahan file giliran terakhir (bukan perubahan dari shell)
- `/review`, `/compact`, `/ps`, `/theme dark|light|mono`
- `@file` + Tab melengkapi, `@gambar.png` melampirkan gambar (model harus mendukung)
- `ZERO.md` di project (atau `~/.zero/ZERO.md`) berisi instruksi tetap
- Git butuh `git` di PATH. LSP butuh server-nya terpasang, misalnya `rustup component add rust-analyzer`

## Pakai
- `Enter` kirim, `Alt+Enter` / `Ctrl+J` baris baru
- `Esc` stop, `Ctrl+P` jeda, ketik saat bekerja untuk menyela
- `/model`, `/new`, `/fork`, `/sessions`, `/resume <id>`, `/help`, `/quit`

## Config (`%USERPROFILE%\.zero\config.toml`)
```toml
default_profile = "default"
max_steps = 40
budget_usd = 2.0            # batas biaya per sesi (butuh harga di profil)

[browser]
enabled = false
engine = "brave"
headed = false
session = "zero"
# executable_path = "C:/Program Files/BraveSoftware/Brave-Browser/Application/brave.exe"
# agent_browser_path = "agent-browser"
# profile = "C:/Users/nama/.zero/browser_profile"
browser_args = "--disable-blink-features=AutomationControlled"
timeout_secs = 30
max_snapshot_chars = 12000
# screenshot_dir = "screenshots"
auto_highlight = true
allowed_domains = []
blocked_domains = []

[permissions]               # allow | ask | deny
write_file = "ask"
edit_file = "ask"
shell = "ask"

[profiles.default]
base_url = "https://api.openai.com/v1"
model = "nama-model"
fallback = "cadangan"       # opsional
stream_usage = true         # false kalau provider menolak stream_options
```
`.zero/config.toml` di dalam project hanya bisa memperketat izin.

## Batasan T1
- Tool file dibatasi ke folder kerja, tapi **shell tidak**. Baca perintahnya sebelum menyetujui.
- Proses background, shell, dan `check` bisa mengakses apa saja yang bisa diakses akunmu.
- Sensor rahasia berbasis pola, jadi tidak menangkap semuanya.
- LSP menjalankan kode project (misalnya build script Rust), jadi tetap minta izin.
- Sesi disimpan sebagai JSON; SQLite menyusul bersama memori (T3).

## Mode keamanan

Ganti di TUI dengan `/security <mode>`, saat start dengan `--mode`, atau `approval = "smart"` di `~/.zero/config.toml`.

| Mode | Perilaku |
|---|---|
| manual | Semua aksi yang mengubah sesuatu ditanya, pilihan "selalu" tidak berlaku |
| smart (bawaan) | Edit file di folder kerja dan perintah yang dinilai aman jalan sendiri, sisanya ditanya |
| yolo | Jalan sendiri, kecuali aksi berisiko tetap ditanya |
| off | Tidak pernah bertanya, termasuk aksi berisiko (`/security off ya`) |

`permissions = deny`, mode plan, log audit, dan Ctrl+Alt+Q tetap berlaku di semua mode. Daemon dan Telegram tidak pernah memakai mode longgar. Config project hanya boleh memperketat.

## IoT (T6)

```powershell
zero iot init      # buat %USERPROFILE%\.zero\devices.toml, lalu edit
zero iot password  # kalau broker MQTT pakai password
zero daemon        # aturan otomatis dan peringatan offline
```

- Model hanya bisa menjalankan aksi yang terdaftar. `confirm = true` selalu ditanya dan tidak bisa dipakai aturan.
- MQTT tanpa TLS, jadi pakai di jaringan lokal saja.
- Firmware butuh `pio` atau `arduino-cli` di PATH. Upload selalu ditanya (kecuali mode off).
- Membuka serial port bisa me-reset sebagian board ESP32.

## Struktur source

| Folder | Isi |
|---|---|
| `src/inti` | Loop agent, model, konteks, dan sesi: agent, llm, context, session, subagent, runner |
| `src/perkakas` | Tool file, shell, web, dan dokumen: tools, extras, web, docs, process |
| `src/koding` | Git, GitHub, LSP, peta repo, checkpoint: git, github, lsp, repomap, checkpoint |
| `src/pengetahuan` | Memori, skill, dan asisten pribadi: memory, skills, assistant |
| `src/ekstensi` | MCP, plugin, hook: mcp, plugins, hooks |
| `src/kontrol` | Komputer dan IoT: computer, iot |
| `src/layanan` | Daemon dan bot Telegram: daemon, telegram |
| `src/keamanan` | Izin, sensor rahasia, API key: permission, redact, secrets |
| `src/tui` | Antarmuka terminal |
| `src` | `main.rs`, `lib.rs`, `config.rs`, `eval.rs` |

## Otak dan belajar (T8)

- Skill: `zero skills install <folder|url-git#subfolder>`, `audit`, `search`, `remove`; `/curator`; bundel di `.zero/bundles.toml`
- Sesi: `/search`, `/recall`, `/rename`, `/export`, `/delete`, `/retry`
- Persona: `.zero/SOUL.md` dan `/personality`; instruksi project dari `ZERO.md`, `AGENTS.md`, atau `CLAUDE.md`
- Referensi: `@folder/`, `@diff`, `@https://...`
- Model: `moa = ["a","b"]` untuk `/moa`; beberapa API key dipisah koma untuk rotasi
- Statistik: `/status`, `/usage`, `/insights`, `/context`, `/journey`

## Multi-agent (T12)

- `/orchestrate <tujuan>` atau `zero orchestrate`: rencana 1-12 tugas, maks 3 worker, direview, maks 2 percobaan
- Worker boleh edit file di folder kerja. Shell hanya dengan `--yes` (TUI: mode yolo/off). Aksi berisiko selalu ditolak
- Tugas yang menulis file berjalan satu per satu
- `/group perancang,pengkritik <topik>`; bot sendiri di `.zero/bots.toml` (`[nama]`, `role`, `profile`)
- `.zero/projects.toml`: `[nama]` `folders = [...]`, pakai `zero --project nama`
- `zero pause` menghentikan tool, job, dan worker di semua proses
- Instance (`--instance`) memakai API key yang sama di Credential Manager
