<div align="center">

# 0 · zero

**Agent pribadi berbasis terminal.** Bisa baca dan ubah kode, jalankan shell, kontrol komputer dan browser,
ngobrol lewat Telegram, sampai ngurus perangkat IoT.

[![Rust](https://img.shields.io/badge/Rust-2021-000000?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Versi](https://img.shields.io/badge/versi-0.16.4-2ea44f)](Cargo.toml)
[![Platform](https://img.shields.io/badge/platform-Windows%20%C2%B7%20Linux%20%C2%B7%20macOS-1f6feb)](#mulai-cepat)
[![UI](https://img.shields.io/badge/UI-TUI%20%C2%B7%20egui%20%C2%B7%20Next.js-8957e5)](#api-lokal-dan-frontend-web)

`zero` di terminal · `zero --gui` untuk window · `frontend/` untuk tampilan web

</div>

---

## Daftar isi

- [Apa itu zero](#apa-itu-zero)
- [Sorotan](#sorotan)
- [Mulai cepat](#mulai-cepat)
- [Perintah CLI](#perintah-cli)
- [Kunci dan perintah di TUI](#kunci-dan-perintah-di-tui)
- [Mode keamanan](#mode-keamanan)
- [Config](#config)
- [Arsitektur](#arsitektur)
- [Ekstensi: MCP, plugin, hook, skill](#ekstensi-mcp-plugin-hook-skill)
- [Multi-agent dan orkestrasi](#multi-agent-dan-orkestrasi)
- [Kontrol komputer, browser, IoT](#kontrol-komputer-browser-iot)
- [API lokal dan frontend web](#api-lokal-dan-frontend-web)
- [Evaluasi](#evaluasi)
- [Privasi dan data](#privasi-dan-data)
- [Batasan](#batasan)

## Apa itu zero

zero adalah agent yang jalan di folder kerjamu. Dia menerima tugas dalam bahasa biasa, lalu memakai tool
(membaca file, mencari teks, menjalankan shell, mengedit kode, membuka web, mengklik jendela) untuk
menyelesaikannya, sambil tetap minta izin untuk aksi yang mengubah sesuatu.

- **Satu binary, banyak pintu masuk**: TUI di terminal, window desktop (egui), API lokal, bot Telegram, daemon jadwal.
- **Bawa model sendiri**: semua provider yang kompatibel OpenAI (`base_url` + `model`), termasuk Ollama dan 9Router.
- **Bisa diperluas**: MCP, plugin format Claude Code, skill, hook, dan tool buatan sendiri (`toolhub`).
- **Bisa jadi tim**: subagent paralel, orchestrator, papan tugas, dan grup bot.
- **Selalu bisa dibatalkan**: checkpoint tiap giliran (`/undo`), stop darurat (`zero pause`), mode keamanan.

## Sorotan

| Area | Kemampuan |
|---|---|
| Koding | Baca/tulis/edit file, cari teks, peta repo, LSP (diagnostik, definisi, referensi), git, GitHub issue/PR, checkpoint |
| Shell dan proses | Perintah shell, proses background, cek build/test/lint sesuai jenis project |
| Eksekusi terprogram | `execute_code`: skrip Python yang memanggil tool agent sebagai fungsi, jadi kerja mekanis banyak langkah tidak memenuhi konteks |
| Web | `web_search` (9router / model / Tavily / Brave / SearXNG), `web_fetch`, `http_request`, otomasi browser |
| Komputer | Screenshot, UI Automation tree, klik/ketik dengan izin `computer_arm`, allowlist aplikasi |
| Dokumen | PDF, DOCX, gambar (`view_image`), `@file` / `@folder/` / `@diff` / `@https://...` |
| Memori dan belajar | Memori jangka panjang, skill, perintah kustom, persona (`SOUL.md`), `/learn`, `/curator`, `/reflect` |
| Asisten pribadi | Catatan, to-do + pengingat, catatan pengeluaran, ringkasan harian |
| Otomasi | Daemon: jadwal, pantau file, webhook, API lokal, bot Telegram |
| Hardware | MQTT, perangkat IoT, compile/upload firmware (PlatformIO / arduino-cli), serial |
| Multi-agent | Subagent dengan peran, orchestrator, papan tugas, grup bot, project multi-folder, instance terpisah |

## Mulai cepat

Butuh [Rust](https://rustup.rs) (toolchain MSVC + C++ Build Tools di Windows). Opsional: `git`
(checkpoint dan tool git), Python 3 (`execute_code`), Node/npm (frontend dan `agent-browser`).

```powershell
git clone https://github.com/monneverera/zero.git
cd zero
cargo test
cargo install --path .
zero setup        # base URL, model, API key (key disimpan di credential store OS)
zero doctor       # cek config, shell, dan fitur lain
```

Atau pasang langsung dengan skrip: `./install.ps1` (tambahkan `-Daemon` supaya daemon jalan saat login).

Setelah itu masuk ke folder project mana pun dan ketik `zero`.

```powershell
zero --version
zero run "ringkas isi README ini" --yes   # tanpa TUI
zero --gui                               # window desktop (build dengan --features gui)
```

> [!TIP]
> `zero` pertama kali tanpa config akan menjalankan `setup` otomatis. API key tidak pernah ditulis ke
> `config.toml`; di Windows/Linux/macOS dia masuk credential store sistem.

## Perintah CLI

Semua subperintah bisa digabung dengan flag di bawah tabel.

| Perintah | Fungsi |
|---|---|
| `zero` | Buka TUI di folder ini |
| `zero run "tugas" [--yes]` | Kerjakan satu tugas tanpa TUI |
| `zero eval <folder> --yes` | Jalankan kumpulan tugas uji |
| `zero setup [profil]` / `setup-search` / `setup-telegram` | Atur provider, pencarian web, bot Telegram |
| `zero daemon` | Jadwal, pengingat, API lokal, bot |
| `zero api` | API lokal untuk frontend (streaming, sesi, tool) |
| `zero telegram` | Bot Telegram saja |
| `zero iot [init\|password]` | Contoh `devices.toml`, password MQTT |
| `zero skills [list\|install <folder\|url> [--force]\|audit <folder>\|search <kata>\|remove <nama>]` | Kelola skill |
| `zero orchestrate "tujuan"` | Pecah tujuan jadi tugas lalu kerjakan (`--yes` = boleh shell) |
| `zero board [run\|add\|attach\|show\|retry\|done\|clear]` | Papan tugas |
| `zero group <a,b> "topik"` | Diskusi antar bot |
| `zero batch <in> <out>` / `zero batch compress <in> <out>` | Banyak prompt sekaligus, simpan trajectory |
| `zero pause` / `zero unpause` | Stop darurat semua proses |
| `zero projects` | Daftar project (`--project <nama>`) |
| `zero jobs [init\|pause <n>\|resume <n>]` | Jadwal daemon |
| `zero mcp [token <nama>]` | Tool MCP / token server HTTP |
| `zero plugins` | Daftar plugin |
| `zero doctor` | Periksa instalasi |
| `zero sessions` | Daftar sesi |

| Flag | Arti |
|---|---|
| `--mode <m>` | `manual`, `smart`, `yolo` (`off` hanya lewat `/security` di TUI) |
| `--profile <nama>` | Pakai profil tertentu |
| `--resume <id>` | Lanjutkan sesi di TUI |
| `--server` | Nyalakan API lokal bersama TUI (sama dengan `/server on`) |
| `--project <nama>` | Pakai project dari `.zero/projects.toml` |
| `--instance <nama>` | Config, memori, dan sesi terpisah |
| `--gui` | Buka window desktop (butuh build dengan fitur `gui`) |
| `--no-memory` | Jangan baca/tulis memori |
| `--yes` | Setujui aksi biasa otomatis (aksi berisiko tetap ditolak) |
| `--force` | Timpa saat memasang skill |
| `--help` / `--version` | Bantuan / versi |

## Kunci dan perintah di TUI

| Kunci | Aksi |
|---|---|
| `Enter` | Kirim |
| `Alt+Enter` / `Ctrl+J` | Baris baru |
| `Esc` | Stop |
| `Ctrl+P` | Jeda |
| ketik saat bekerja | Menyela agent |
| `Ctrl+O` | Putar tampilan tool: `grup` → `ringkas` → `penuh` (diingat di `~/.zero/ui_tools`) |
| `Ctrl+E` / `Alt+↑` `↓` | Buka-tutup grup tool / pindah grup |
| `@file` + `Tab` | Lengkapi nama file; `@gambar.png` melampirkan gambar |
| `Ctrl+Alt+Q` | Keluar paksa (berlaku di semua mode) |

Perintah slash yang sering dipakai: `/help`, `/model`, `/endpoint`, `/new`, `/fork`, `/sessions`,
`/resume <id>`, `/plan` lalu `/go`, `/compact`, `/undo`, `/review`, `/security`, `/browser`, `/plugins`,
`/tools`, `/memory`, `/skills`, `/orchestrate`, `/board`, `/moa`, `/status`, `/usage`, `/context`,
`/theme`, `/server`, `/quit`.

<details>
<summary><b>Perintah lain</b> (dikelompokkan)</summary>

| Kelompok | Perintah |
|---|---|
| Sesi | `/new`, `/fork`, `/sessions`, `/resume`, `/rename`, `/export`, `/delete`, `/retry`, `/search`, `/recall` |
| Model | `/model`, `/endpoint`, `/moa`, `/personality` |
| Konteks | `/compact`, `/context`, `/usage`, `/status`, `/insights`, `/journey` |
| Kerja | `/plan`, `/go`, `/review`, `/undo`, `/tasks`, `/ps` |
| Tim | `/orchestrate`, `/board`, `/group`, `/pause`, `/unpause` |
| Pengetahuan | `/memory`, `/reflect`, `/learn`, `/skills`, `/curator`, `/daily` |
| Lingkungan | `/cd`, `/workdir`, `/sandbox`, `/tools`, `/devices`, `/mcp`, `/browser`, `/plugins`, `/security`, `/theme`, `/server` |

</details>

## Mode keamanan

Ganti di TUI dengan `/security <mode>`, saat start dengan `--mode`, atau `approval = "smart"` di
`~/.zero/config.toml`.

| Mode | Perilaku |
|---|---|
| `manual` | Semua aksi yang mengubah sesuatu ditanya; pilihan "selalu" tidak berlaku |
| `smart` (bawaan) | Edit file di folder kerja dan perintah yang dinilai aman jalan sendiri, sisanya ditanya |
| `yolo` | Jalan sendiri, kecuali aksi berisiko yang tetap ditanya |
| `off` | Tidak pernah bertanya, termasuk aksi berisiko (`/security off ya`) |

`permissions = deny`, mode plan, log audit, dan `Ctrl+Alt+Q` tetap berlaku di semua mode. Daemon dan
Telegram tidak pernah memakai mode longgar. Config project (`.zero/config.toml`) hanya boleh **memperketat**
izin, karena bisa datang dari repo orang lain.

## Config

Global: `%USERPROFILE%\.zero\config.toml` (Windows) atau `~/.zero/config.toml` (Linux/macOS).
Project: `.zero/config.toml` di folder kerja.

```toml
default_profile = "default"
max_steps = 40
budget_usd = 2.0              # batas biaya per sesi (butuh harga di profil)
subagent_steps = 20          # batas langkah tiap subagent
subagent_parallel = 4        # subagent yang jalan sekaligus
theme = "dark"               # dark | light | mono
memory = true
light_profile = "murah"      # profil murah untuk meringkas konteks
api_port = 7717              # API lokal untuk frontend
full_checkpoint = true       # snapshot folder kerja tiap giliran (butuh git)

[permissions]                # allow | ask | deny
write_file = "ask"
edit_file = "ask"
shell = "ask"

[profiles.default]
base_url = "https://api.openai.com/v1"
model = "nama-model"
fallback = "cadangan"         # opsional
price_input = 0.5            # USD per 1 juta token
price_output = 1.5
context_window = 128000
stream_usage = true          # false kalau provider menolak stream_options

[profiles.murah]
base_url = "http://localhost:11434/v1"
model = "model-kecil"

[computer]                   # kontrol komputer (Windows)
enabled = true
require_arm = true           # false = tanpa computer_arm
vision = false               # true kalau model menerima gambar
virtual_cursor = true
apps = { notepad = "notepad.exe", calc = "calc.exe" }

[browser]
enabled = true
headed = false               # bisa diganti /browser headed
allowed_domains = []         # kosong = semua
blocked_domains = []

[mcp.filesystem]             # server MCP stdio
command = ["npx", "-y", "@modelcontextprotocol/server-filesystem", "."]

[[hooks]]                    # hook shell, menerima JSON di stdin
event = "post_tool"
matcher = "edit_file"
command = "git diff --stat"
```

Field lain yang dikenali: `request_timeout_secs`, `shell_timeout_secs`, `max_tool_output`, `verify`,
`unrestricted_fs`, `search`, `moa`, `telegram`, `lsp` (perintah language server per ekstensi),
`profiles.*.temperature` / `max_tokens`.

## Arsitektur

```mermaid
flowchart LR
  subgraph Masuk["Pintu masuk"]
    TUI["TUI · zero"]
    CLI["CLI · run / orchestrate / board"]
    GUI["Desktop · zero --gui"]
    WEB["Web · frontend Next.js"]
    API["API lokal · zero api :7717"]
    DMN["Daemon · jadwal, pengingat"]
    TG["Telegram · zero telegram"]
  end

  AG["Agent · src/inti<br/>loop langkah, konteks, sesi"]
  LLM["Model<br/>HTTP · OpenAI-compatible"]

  subgraph Tool["Tool"]
    P["perkakas<br/>file, shell, web, dokumen"]
    K["koding<br/>git, GitHub, LSP, peta repo"]
    C["kontrol<br/>komputer, browser, IoT"]
    E["ekstensi<br/>MCP, plugin, hook"]
    N["pengetahuan<br/>memori, skill, hub"]
    O["orkestrasi<br/>subagent, board, bot"]
  end

  SEC["keamanan<br/>izin, sensor rahasia, API key"]
  H[("~/.zero<br/>config, sesi, memori, audit")]

  TUI --> AG
  CLI --> AG
  GUI --> AG
  WEB --> API --> AG
  DMN --> AG
  TG --> AG
  AG <--> LLM
  AG --> Tool
  AG --> SEC
  AG <--> H
```

| Folder | Isi |
|---|---|
| `src/inti` | Loop agent, model, konteks, dan sesi: `agent`, `llm`, `context`, `session`, `subagent`, `runner`, `references` |
| `src/perkakas` | Tool file, shell, web, dan dokumen: `tools`, `extras`, `web`, `docs`, `process`, `custom` |
| `src/koding` | Git, GitHub, LSP, peta repo, checkpoint: `git`, `github`, `lsp`, `repomap`, `checkpoint`, `snapshot` |
| `src/pengetahuan` | Memori, skill, dan asisten pribadi: `memory`, `skills`, `hub`, `persona`, `insights`, `assistant` |
| `src/ekstensi` | MCP, plugin, hook: `mcp`, `plugins`, `hooks` |
| `src/kontrol` | Komputer, browser, dan IoT: `computer`, `browser`, `iot` |
| `src/layanan` | Daemon, API lokal, dan bot Telegram: `daemon`, `api`, `telegram` |
| `src/keamanan` | Izin, sensor rahasia, API key: `permission`, `redact`, `secrets` |
| `src/orkestrasi` | Orchestrator, papan tugas, grup bot, project, batch: `orchestrator`, `board`, `bots`, `projects`, `batch`, `cli` |
| `src/tui` | Antarmuka terminal: `mod`, `grup`, `markdown`, `tanya` |
| `src/gui` | Window desktop egui (fitur `gui`) |
| `src` | `main.rs`, `lib.rs`, `config.rs`, `eval.rs` |
| `frontend/` | Tampilan web Next.js 16 yang bicara ke API lokal |
| `evals/` | Tugas uji contoh untuk `zero eval` |

## Ekstensi: MCP, plugin, hook, skill

- **MCP** — `[mcp.<nama>]` dengan `command` (stdio) atau `url` (HTTP), plus `env` / `headers`. Lihat daftar tool dengan `zero mcp`; token server HTTP disimpan via `zero mcp token <nama>`.
- **Hook** — `[[hooks]]` dengan `event` (`pre_tool` / `post_tool`), `matcher` (regex nama tool), dan `command` yang menerima JSON di stdin.
- **Skill** — `~/.zero/skills/<nama>/SKILL.md`, dipasang dengan `zero skills install <folder|url-git#subfolder>`; `/learn` mengubah tugas yang baru selesai jadi skill, `/curator` merapikan.
- **Perintah kustom** — `~/.zero/commands/<nama>.md` dengan `$ARGUMENTS`.
- **Tool buatan sendiri (toolhub)** — `~/.zero/tools/<nama>/tool.toml` + skrip; dipanggil model sebagai `x_<nama>` (argumen JSON lewat stdin, hasil dari stdout). Dibaca ulang tiap permintaan, jadi aktif tanpa restart. Agent bisa membuatnya lewat `tool_create` (selalu minta persetujuan).

<details>
<summary><b>Plugin: format Claude Code juga bisa dipasang</b></summary>

Plugin zero memakai folder yang sama dengan plugin Claude Code, jadi banyak plugin Claude Code jalan apa adanya.
Plugin bukan kode Rust: isinya skill, perintah, hook, dan server MCP.

| Bagian | Format yang dibaca |
|---|---|
| Skill | `skills/<nama>/SKILL.md` |
| Perintah | `commands/<nama>.md`, `$ARGUMENTS` diganti |
| MCP | `.mcp.json` (`mcpServers`, stdio atau url) atau `[mcp.*]` di `plugin.toml` |
| Hook | `hooks/hooks.json` (hanya `PreToolUse` dan `PostToolUse`) atau `[[hooks]]` di `plugin.toml` |
| Metadata | `.claude-plugin/plugin.json` |
| Dilewati | `agents/`, event hook lain (`SessionStart`, `Stop`, ...), sumber marketplace di luar repo |

```powershell
/plugins install <repo-git|owner/repo|folder> [nama]
/plugins            # daftar
/plugins on|off <nama>
/plugins remove <nama>
```

Hook dan MCP adalah kode yang jalan di komputermu, jadi plugin yang membawanya dipasang dalam keadaan
**menunggu**: skill dan perintah langsung aktif, hook dan MCP aktif setelah kamu membaca isinya dan
menjalankan `/plugins on <nama>` lalu membuka ulang zero. Nama tool di `matcher` diterjemahkan
(`Bash` → `shell`, `Edit` → `edit_file`, `Write` → `write_file`, `Read` → `read_file`, `Grep` → `search_text`,
`Glob` → `find_files`).

</details>

## Multi-agent dan orkestrasi

- `/orchestrate <tujuan>` atau `zero orchestrate`: rencana 1–12 tugas, maksimal 3 worker, direview, maksimal 2 percobaan.
- Planner menentukan per tugas: `role` (`riset` baca saja, `rangkum` tanpa tool, `edit` boleh ubah file), `steps` (1–60), dan `parallel` (1–6). Angka dari model selalu di-clamp.
- Worker boleh edit file di folder kerja; shell hanya dengan `--yes` (TUI: mode `yolo`/`off`). Aksi berisiko selalu ditolak. Tugas yang menulis file berjalan satu per satu.
- `subagent` langsung: `tasks` berupa string atau `{task, role, steps, parallel}`, maksimal 4 tugas per panggilan; jumlah yang jalan bersamaan dibatasi `subagent_parallel` di config.
- `/group perancang,pengkritik <topik>` atau `zero group`: beberapa bot berdiskusi; bot didefinisikan di `.zero/bots.toml`.
- `.zero/projects.toml` menyimpan project multi-folder, dipakai dengan `zero --project <nama>`.
- `zero board` menyimpan papan tugas; `zero batch` menjalankan banyak prompt dan menyimpan trajectory.
- `zero pause` menghentikan tool, job, dan worker di semua proses.
- `--instance <nama>` memisahkan config, memori, dan sesi (API key tetap dari credential store yang sama).

## Kontrol komputer, browser, IoT

**Komputer (Windows)** — `computer_arm`, `computer_disarm`, `computer_status`, `computer_screenshot`,
`computer_ui_tree`, `computer_act`, `computer_window`.

- Aksi mouse/keyboard hanya jalan setelah `computer_arm` (selalu minta persetujuan; ada batas menit dan jumlah aksi).
- Diblokir: jendela terminal/registry/task manager, jendela password/bank (juga untuk screenshot), hotkey `win+r`, `win+x`, `ctrl+alt+del`, `ctrl+shift+esc`.
- Failsafe: gerakkan mouse ke pojok kiri-atas untuk berhenti. Kursor fisik dikembalikan setelah tiap aksi.
- `computer_ui_tree` membaca elemen lewat Windows UI Automation (tanpa vision); `ui_click` mengklik berdasarkan id.

**Browser** — `browser_navigate`, `browser_snapshot`, `browser_click`, `browser_type`, `browser_press`,
`browser_scroll`, `browser_eval`, `browser_screenshot`, dan lainnya. Memakai CLI `agent-browser`
(`npm i -g agent-browser`), sesi dan profil dipertahankan, Brave/Chrome/Edge dicari otomatis.
Mode tampil atau tersembunyi diatur dengan `/browser headed|headless`.

<details>
<summary><b>IoT: MQTT, firmware, serial</b></summary>

```powershell
zero iot init      # buat %USERPROFILE%\.zero\devices.toml, lalu edit
zero iot password  # kalau broker MQTT pakai password
zero daemon        # aturan otomatis dan peringatan offline
```

- Model hanya bisa menjalankan aksi yang terdaftar. `confirm = true` selalu ditanya dan tidak bisa dipakai aturan.
- MQTT tanpa TLS, jadi pakai di jaringan lokal saja.
- Firmware butuh `pio` atau `arduino-cli` di PATH. Upload selalu ditanya (kecuali mode `off`).
- Membuka serial port bisa me-reset sebagian board ESP32.

</details>

## API lokal dan frontend web

API lokal dipakai frontend untuk streaming chat, daftar sesi, persetujuan tool, dan menjawab pertanyaan agent.

```powershell
zero api              # API saja
zero --server         # API bersama TUI (atau /server on di dalam TUI)
```

- Port: `api_port` di config (bawaan `7717`).
- Token: `~/.zero/api_token`; jangan pernah menulisnya ke kode frontend.

```powershell
cd frontend
npm install
copy .env.example .env.local   # isi ZERO_API_URL dan ZERO_API_TOKEN
npm run dev                   # http://localhost:3000
```

Frontend (`frontend/`) adalah aplikasi Next.js 16 + React 19 + TypeScript: chat streaming dengan markdown,
highlight kode, dan KaTeX, menu model dan mode, lampiran file, voice input dengan visualizer, panel sesi,
dan pengaturan tema. Tes: `npm test` (Vitest), lint: `npm run lint`.

## Evaluasi

```powershell
zero eval evals --yes
```

Tiap folder di `evals/` berisi `task.toml`:

```toml
prompt = "Buat file halo.txt berisi tulisan: halo zero"
expect_file = "halo.txt"
expect_contains = "halo zero"
check = "cargo test"   # opsional: perintah yang harus keluar dengan kode 0
```

Folder (beserta file awal) disalin ke direktori sementara, agent menjalankannya tanpa TUI, lalu hasilnya
diperiksa. Sudah ada contoh: `01-buat-file`, `02-perbaiki-bug`, `03-rename`.

## Privasi dan data

- Semua data lokal ada di `~/.zero/`: `config.toml`, `memory/`, `skills/`, `commands/`, `plugins/`, `tools/`, sesi, checkpoint, dan `audit.jsonl`.
- API key disimpan di credential store OS, bukan di config.
- Audit mencatat tiap aksi tool satu per baris (argumen disensor, detail log dibatasi panjangnya).
- Prompt dan isi file dikirim ke provider model yang kamu pilih. Jangan kirim data pribadi ke web tanpa diminta.

## Batasan

- Tool file bisa dikunci ke folder kerja dengan `/sandbox` (bawaan: bebas akses), tapi **shell tidak pernah dibatasi**. Baca perintahnya sebelum menyetujui.
- Proses background, shell, dan `check` bisa mengakses apa saja yang bisa diakses akunmu.
- Sensor rahasia berbasis pola, jadi tidak menangkap semuanya.
- LSP menjalankan kode project (misalnya build script Rust), jadi tetap minta izin.
- Sesi disimpan sebagai JSON.
- Kontrol komputer hanya untuk Windows; browser dan frontend butuh Node.
- MQTT tanpa TLS; firmware upload butuh tool eksternal.
