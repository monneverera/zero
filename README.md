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

## Baru di T5 (kontrol komputer dan browser)
Sekarang dibuat langsung di zero (logika CONHEngine), tanpa cua-driver MCP. Lihat bagian "Kontrol komputer dan browser" di bawah.

## Baru di T4
- MCP (`[mcp.<nama>]` dengan `command` atau `url`), `zero mcp`; kalender/email lewat server MCP pilihanmu
- Hook: `[[hooks]]` dengan `event`, `matcher`, `command` (menerima JSON di stdin)
- Plugin: `~/.zero/plugins/<nama>/`, format zero atau Claude Code (lihat bagian Plugin di bawah)
- Subagent paralel, `gh` untuk issue/PR, `/daily`, `/learn`
- `zero jobs init` lalu `zero daemon`: jadwal, pantau file, pengingat, webhook, API lokal
- `zero setup-telegram`
- `./install.ps1 -Daemon` memasang zero.exe

Tanpa orang di depan layar (daemon, API, Telegram), aksi yang butuh izin ditolak kecuali ada di `allow` job.

Aktivitas tool dicatat satu per baris di `%USERPROFILE%\.zero\audit.jsonl`, termasuk aksi proses, hasil, dan level `INFO`, `WARN`, `ERROR`, atau `CRITICAL`. Argumen disensor dan detail log dibatasi panjangnya.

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
subagent_steps = 20         # batas langkah tiap subagent (orchestrator bisa menurunkan)
subagent_parallel = 4       # subagent yang jalan sekaligus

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
- Planner menentukan per tugas: `role` (`riset` baca saja, `rangkum` tanpa tool, `edit` boleh ubah file), `steps` (batas langkah, 1-60), dan `parallel` (subagent paralel, 1-6). Angka dari model selalu di-clamp
- Worker boleh edit file di folder kerja. Shell hanya dengan `--yes` (TUI: mode yolo/off). Aksi berisiko selalu ditolak
- Tugas yang menulis file berjalan satu per satu
- Subagent (`subagent`): `tasks` berupa string atau `{task, role, steps, parallel}`, maks 4 tugas per panggilan. Peran `edit` berjalan sendirian dan tercatat di checkpoint (`/undo`)
- `/group perancang,pengkritik <topik>`; bot sendiri di `.zero/bots.toml` (`[nama]`, `role`, `profile`)
- `.zero/projects.toml`: `[nama]` `folders = [...]`, pakai `zero --project nama`
- `zero pause` menghentikan tool, job, dan worker di semua proses
- Instance (`--instance`) memakai API key yang sama di Credential Manager

## Tool buatan sendiri (toolhub lokal)
- Folder `~/.zero/tools/<nama>/tool.toml` (+ skrip). Dibaca ulang tiap permintaan ke model, jadi langsung aktif tanpa restart.
- Tool dipanggil model sebagai `x_<nama>`: tanpa shell, argumen JSON lewat stdin, hasil dari stdout.
- Model bisa membuatnya sendiri lewat `tool_create` (selalu minta persetujuan); `tool_list`, `tool_remove`.
- `/tools install <repo-git|folder>` memasang tool orang lain; baca isinya dulu sebelum dipakai.
- `set_workdir`: model bisa pindah folder kerja (tunduk pada `/sandbox`).

## UI desktop (egui)
- Build: `cargo build --release --features gui`, jalankan `zero --gui`. Tanpa fitur `gui`, TUI tetap ringan.
- Isi: chat streaming dengan markdown dan blok kode, dialog persetujuan (diff berwarna), pertanyaan pilihan dari agent, panel status (model, konteks, token, biaya, tugas), popup `/perintah` dan `/model`, ganti model lewat dropdown, tombol Berhenti dan Sela.
- Memakai Event/Job yang sama dengan TUI, jadi semua perintah slash dan tool tetap sama.

## Kontrol komputer dan browser (logika dari CONHEngine)
Menggantikan integrasi cua-driver lewat MCP. Tool dibuat langsung di zero, tanpa server MCP.

**Komputer (Windows)**: `computer_arm`, `computer_disarm`, `computer_status`, `computer_screenshot`, `computer_ui_tree`, `computer_act`, `computer_window`.
- Aksi mouse/keyboard hanya jalan setelah `computer_arm` (selalu minta persetujuan; batas menit dan jumlah aksi).
- Diblokir: jendela terminal/registry/task manager, jendela password/bank (juga untuk screenshot), hotkey `win+r`, `win+x`, `ctrl+alt+del`, `ctrl+shift+esc`.
- Failsafe: gerakkan mouse ke pojok kiri-atas untuk menghentikan. Kursor fisik user dikembalikan setelah tiap aksi.
- `computer_ui_tree` membaca elemen lewat Windows UI Automation (tanpa vision); `ui_click` klik berdasarkan id.
- Kursor virtual (overlay) opsional lewat `cua-driver` kalau ada di PATH; kalau tidak ada, dilewati.

**Browser**: `browser_navigate`, `browser_snapshot`, `browser_click`, `browser_type`, `browser_press`, `browser_scroll`, `browser_eval`, `browser_screenshot`, dan lainnya. Memakai CLI `agent-browser` (`npm i -g agent-browser`), profil dan sesi dipertahankan, Brave/Chrome/Edge dicari otomatis.

```toml
[computer]
enabled = true
require_arm = true       # false = tanpa computer_arm
vision = false           # true kalau model menerima gambar
virtual_cursor = true
apps = { notepad = "notepad.exe", calc = "calc.exe" }

[browser]
enabled = true
headed = false
allowed_domains = []     # kosong = semua
blocked_domains = []
```

## Pertanyaan ke user (clarify)
- Agent bisa mengajukan beberapa pertanyaan sekaligus. Jumlah pertanyaan (maks 12) dan jumlah opsi tiap pertanyaan (maks 12, boleh kosong) ditentukan agent. Tiap pertanyaan boleh `multi` (pilih banyak).
- Tiap pertanyaan selalu punya kolom ketik sendiri (`✎ ketik sendiri`) di luar opsi, jadi user bisa menambah atau mengganti jawaban dengan tulisan sendiri.
- TUI: ↑↓ pindah, Spasi atau angka 1-9 memilih, Enter lanjut (di soal terakhir: kirim), ←→ pindah soal tanpa kehilangan jawaban, Esc lewati. Teks yang di-paste tidak pernah memilih atau mengirim.

## Tampilan tool di TUI
- **Ctrl+O** memutar tiga tingkat, pilihan diingat di `~/.zero/ui_tools`: `grup` (default, tiap kumpulan tool berurutan jadi satu baris `▸ ⚙ 5 tool  read_file ×3 · edit_file ×2  ✓4 ✗1`), `ringkas` (semua tool, hasil satu baris), `penuh`.
- Di mode grup: **Ctrl+E** membuka/menutup grup terakhir, **Alt+↑/↓** pindah sorotan ke grup lain. Hasil yang gagal ikut dihitung di baris grup.
- Saat sesi dibuka lagi (`--resume`), grup tool ikut tampil.

## Ganti model (/model)
- `/model` menampilkan profil dari config dan **daftar model langsung dari endpoint** tiap profil (`GET {base_url}/models`, format OpenAI/Ollama). Model non-chat (embedding, suara, gambar) disembunyikan dari popup.
- Popup: ↑↓ pilih, ketik untuk memfilter (misalnya `/model mini`), Enter langsung ganti, Tab hanya mengisi. Daftar di-cache 2 menit; baris "gagal mengambil daftar" menunjukkan profil yang endpoint-nya error (misalnya HTTP 401).
- Perintah penuh: `/model <profil>` (model bawaan profil), `/model <id model>` (model di profil aktif), `/model <profil> <id model>`. Id yang tidak ada di daftar endpoint tetap dicoba, dengan peringatan.
- Pilihan terakhir (profil dan model) diingat di `~/.zero/last_profile` dan `~/.zero/last_model`; `config.toml` tidak diubah. `--profile` mengalahkan pilihan terakhir.

## Ganti endpoint (/endpoint)
- `/endpoint` menampilkan daftar profil; pilih `/endpoint <profil>` untuk pindah provider.
- `/endpoint add <url>` menambah profil baru tanpa menimpa profil yang ada. Nama otomatis dibuat dari host URL; bisa ditentukan dengan `/endpoint add <url> <nama>`.
- Profil baru menyalin pengaturan model dari profil aktif. Saat menambah endpoint, input API key ditampilkan tersembunyi; kosong berarti tanpa key, Esc membatalkan.
- Endpoint disimpan ke `config.toml`; API key disimpan terpisah di credential store OS dan tidak masuk riwayat. Alternatif: `zero setup <profil>` untuk mengatur profil dan key lewat terminal.

## Checkpoint folder penuh
- Sebelum dan sesudah tiap giliran, zero memotret seluruh folder kerja ke repo git bayangan di `~/.zero/checkpoints/<sesi>/shadow` (butuh `git`; repo project aslinya tidak disentuh). `/undo` mengembalikan giliran terakhir, termasuk file yang dibuat, diubah, atau dihapus lewat shell. File yang sudah kamu edit lagi sesudahnya dilewati.
- `.git`, `node_modules`, `target`, `.venv`, `__pycache__` dan `.next` tidak ikut. Folder home atau root disk tidak dipotret. Kalau git tidak ada atau folder terlalu besar (lebih dari 60 detik), zero kembali ke cadangan per-file untuk write_file dan edit_file.
- Matikan dengan `full_checkpoint = false` di config.toml.

## execute_code
- Agent bisa menulis skrip Python yang memanggil tool agent sebagai fungsi: `tools.read_file(path="a.py")`, `tools.search_text(pattern="TODO")`, `tools.shell(command="...")`. Hanya `print()` yang kembali ke model, jadi pekerjaan banyak langkah (loop atas banyak file, rekap) tidak memenuhi konteks.
- Selalu minta persetujuan (menampilkan kodenya), dan tiap panggilan tool di dalamnya tetap melewati izin dan persetujuan seperti biasa. `execute_code`, `subagent` dan `clarify` tidak bisa dipanggil dari dalam skrip. Batas waktu default sama dengan `shell_timeout_secs`; waktu menunggu persetujuan tidak dihitung.
- Butuh Python 3 di PATH (`py -3` atau `python` di Windows).

## Mode browser (/browser)
- `/browser headed` membuka jendela browser yang kelihatan (default), `/browser headless` menjalankannya tersembunyi, `/browser` atau `/browser status` menampilkan mode dan lokasi browser. Popup `/browser ` menandai mode yang aktif.
- Pilihan terakhir diingat di `~/.zero/browser_mode` dan mengalahkan `headed` di config.toml. Kalau browser sedang terbuka, sesinya ditutup dulu dan dibuka lagi dengan mode baru di langkah browser berikutnya.
- Kalau tidak ada jendela yang muncul, cek `/browser status`: harus `headed`, dan `agent-browser` harus terpasang (`npm i -g agent-browser`).

## Plugin (/plugins)
Plugin zero memakai folder yang sama dengan plugin Claude Code, jadi banyak plugin Claude Code bisa dipasang apa adanya. Plugin ini bukan kode Rust: isinya skill, perintah, hook, dan server MCP.

| Bagian | Format yang dibaca |
|---|---|
| Skill | `skills/<nama>/SKILL.md` (sama dengan Claude Code) |
| Perintah | `commands/<nama>.md`, `$ARGUMENTS` diganti |
| MCP | `.mcp.json` (`mcpServers`, stdio atau url) atau `[mcp.*]` di `plugin.toml` |
| Hook | `hooks/hooks.json` (hanya `PreToolUse` dan `PostToolUse`) atau `[[hooks]]` di `plugin.toml` |
| Metadata | `.claude-plugin/plugin.json` (nama, keterangan) |
| Dilewati | `agents/`, event hook lain (`SessionStart`, `Stop`, dst), sumber marketplace di luar repo |

- Pasang: `/plugins install <repo-git|owner/repo|folder> [nama]`. Repo marketplace (`.claude-plugin/marketplace.json`) dengan banyak plugin menampilkan daftar dulu, lalu pilih namanya.
- Kelola: `/plugins` (daftar), `/plugins on|off <nama>`, `/plugins remove <nama>`.
- Hook dan MCP adalah kode yang jalan di komputer lo, jadi plugin yang membawanya dipasang dalam keadaan **menunggu**: skill dan perintahnya langsung aktif, hook dan MCP aktif setelah lo baca isinya dan jalankan `/plugins on <nama>` lalu buka ulang zero.
- Nama tool di `matcher` hook Claude Code diterjemahkan (`Bash` jadi `shell`, `Edit` jadi `edit_file`, `Write` jadi `write_file`, `Read` jadi `read_file`, `Grep` jadi `search_text`, `Glob` jadi `find_files`). Hook menerima JSON di stdin dengan kunci gaya Claude Code (`tool_name`, `tool_input`, `hook_event_name`), dan untuk hook plugin hanya exit 2 yang membatalkan tool.

