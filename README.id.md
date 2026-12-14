<p align="center">
  <a href="https://github.com/A-L-L-A-H/craft-zero/actions/workflows/ci.yml"><img src="https://github.com/A-L-L-A-H/craft-zero/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

<p align="center">
  <a href="README.md">English</a>
</p>

**CraftZero** adalah papan kerja di peramban Anda sekaligus server MCP dalam satu program 6,5 MB, jadi Anda dan agen coding Anda bisa mengerjakan tugas yang sama. Nol akun, nol server, nol persiapan: satu binary, dan papannya milik Anda.

- **papan**, di peramban, untuk Anda;
- **MCP**, untuk agen Anda: mereka mengambil tugas, memindahkan kartu, mengomentari;
- **perintah `craft-zero`**, untuk terminal dan skrip.

## Pasang

```sh
curl -LsSf https://github.com/A-L-L-A-H/craft-zero/releases/latest/download/craft-zero-installer.sh | sh
```

Windows: `powershell -ExecutionPolicy Bypass -c "irm https://github.com/A-L-L-A-H/craft-zero/releases/latest/download/craft-zero-installer.ps1 | iex"`. Installer menaruh programnya di `~/.cargo/bin`.

## Jalankan

```sh
craft-zero
```

Papan terbuka di http://localhost:4242. Dijalankan pertama kali, `~/craft-zero` dibuat. `n` tugas baru, `/` atau `⌘K` cari, `f` saring, `⌘↵` simpan.

## Papannya

- `craft-zero add "Perbaiki redirect login"` menambahkan tugas ke proyek dari repo git folder tersebut; `-p api` memilih proyek.
- Pilih tugas dengan `⌘`-klik atau seret, lalu pindahkan, beri tag, atau hapus bersama-sama. Ikon daftar menampilkannya sebagai baris, untuk diurutkan dan dikelompokkan.
- Tandai tugas sebagai Human dan agen akan meninggalkannya untuk Anda. Prioritas P0 sampai P3, yang tinggi lebih dulu, tanpa prioritas dihitung P2.
- Pindahkan tugas ke proyek lain dan nomornya tetap: `api#12` menjadi `web#12`.
- Gambar, URL, dan tautan `[nama](file:///jalur)` bisa dipakai di dalam tugas.
- Kolom Backlog dan Closed, dinyalakan di Pengaturan. Backlog menampung ide yang agen biarkan; Closed menampung tugas yang tidak akan dikerjakan, komentarnya tetap ada.
- Sebuah tugas bisa menunggu tugas lain. `next_task` melewatinya sampai yang ditunggu selesai.

## Agen

```sh
craft-zero connect
```

Menambahkan CraftZero ke Claude Code, Codex, dan Gemini CLI. Atau manual:

```sh
claude mcp add craft-zero --scope user -- craft-zero mcp
codex mcp add craft-zero -- craft-zero mcp
gemini mcp add --scope user craft-zero craft-zero mcp
```

Klien lain: jalankan `craft-zero mcp`, atau pakai papan di `http://localhost:4242/mcp`.

Lalu tanya: *"ambil tugas berikutnya dari craft-zero dan kerjakan."* Agen menemukan proyek dari git remote repo-nya, memindahkan kartu ke `doing`, mengomentari selama bekerja, dan di `review` menyebutkan cara melanjutkan.

Satu panggilan `update_task` memindahkan tugas sekaligus menyimpan `comment`-nya, atau tidak menyimpan apa pun. Ke Anda: `status: "review"` dengan `escalated: true`. Ke agen lain: `status: "todo"` dengan komentarnya.

Alat: `list_projects`, `list_tasks`, `next_task`, `get_task`, `create_task`, `update_task`, `comment`.

## Saring dan cari

Saringan papan (`f`), pencarian (`/`), dan `filter` milik agen memakai kata-kata yang sama: `tag:`, `status:`, `project:`, `title:`, `description:`, `url:`, `comment:`, `id:`, `comments:`, `images:`, `created:`, `updated:`, `priority:`, `is:human`, `is:waiting`, `is:escalated`, `has:`, `no:`.

Setiap bagian harus cocok. `-` meniadakan: `tag:billing -status:done`. Apapun yang lain adalah teks biasa; pakai tanda kutip untuk frasa.

## Plugin

Plugin menambah sesuatu ke papan tanpa mengubahnya. Plugin adalah MCP server, jadi tool-nya muncul di daftar agen seperti tool bawaan papan, dan plugin bisa membawa kolom, panel di sidebar, atau pendengar atas perubahan.

Plugin lokal adalah modul WebAssembly yang dijalankan [wasmtime](https://wasmtime.dev) di prosesnya sendiri, jadi plugin yang macet tidak bisa menyeret board ikut macet. Butuh wasmtime di `PATH` Anda.

```sh
craft-zero plugin search                      # apa yang ada di marketplace
craft-zero plugin install <folder atau nama>  # pasang satu
craft-zero plugin list                        # apa yang terpasang
craft-zero plugin remove <name>
```

Board menanyakan apa yang diminta plugin sebelum memasangnya, dan menampilkannya di Pengaturan → Plugin.

Plugin datang dari marketplace: berkas JSON biasa yang mendaftarkan tiap plugin beserta tanda tangan atas modulnya. Board memeriksa tanda tangannya dan mengunci kunci penerbitnya, jadi marketplace yang dirusak tidak bisa memberi plugin yang lolos ke board.

Plugin berjalan di dalam sandbox, dan sandbox itu adalah permission yang diminta manifesnya. Board punya satu gerbang dan semua jalan melewatinya: plugin yang tidak meminta apa-apa tidak mendapat apa-apa. Plugin tidak bisa melihat board kecuali manifesnya bilang `board:read`, tidak bisa mengubahnya kecuali bilang `board:write`, tidak bisa menjangkau jaringan kecuali menyebut hostnya, dan tidak bisa melihat folder kecuali menyebutnya. Pemeriksaan terjadi sebelum aksinya, jadi plugin yang tidak boleh menulis tugas tidak akan pernah menulisnya.

Plugin juga bisa membawa field sendiri — satu kolom yang dipegang setiap tugas — dan bentuk board itu sendiri disimpan di dalam board, bukan di dalam program, jadi field yang dibawa plugin dibaca dan ditulis seperti yang lain.

Dan siapa seseorang itu urusan plugin juga. Board tidak menyimpan password, dan bertanya ke plugin yang bilang dirinya boleh menilai; tanpa plugin seperti itu board terbuka, seperti biasa.

Untuk menulis plugin, lihat [docs/PLUGIN-AUTHORING.md](docs/PLUGIN-AUTHORING.md) dan templatenya di `templates/plugin-hello`, `templates/plugin-hang` dan `templates/plugin-auth`.

## Beberapa komputer

**Bagikan langsung:** `craft-zero share on` di satu komputer, `craft-zero join <alamat>` di yang lain. Semua orang melihat tugas yang sama. Tanpa login: bagikan hanya di jaringan yang Anda percaya. Sebuah Pi bisa menyimpan papan dengan `craft-zero service install`.

**Sinkronkan:** repo git privat milik Anda menjaga papan tetap sama antar mesin. Atur di Pengaturan, atau `craft-zero sync --repo <url>`.

## Bereaksi terhadap perubahan

Board berbicara ekstensi MCP Events, jadi agen bisa menanyakan apa yang berubah dengan cara standar: `events/list` memberi tahu jenis perubahan apa yang ada, dan `events/poll` memberi tahu apa yang berubah sejak pemeriksaan terakhir. Kursor bersifat opaque — board yang membuatnya dan pembaca yang mengirimkannya kembali — dan kursor yang sudah tidak ada di board bukan error: jawabannya bilang `"truncated": true`, dan pembaca membaca papan lagi.

Setiap perubahan membawa apa yang terjadi: `kind` (`task.created`, `task.moved`, `task.updated`, `task.deleted`, `comment.added`), `task` seperti `api#12`, `project`, dan bila berlaku `from`, `to`, serta `actor` — siapa yang melakukannya.

`GET /api/events` melaporkan perubahan yang sama untuk layanan yang tidak berbicara MCP. Ia menjawab `{"events": [], "last": "41.9f3c…"}`; simpan `last` sebagai kursor, dan `?since=<last>&wait=25` menjawab begitu ada yang berubah, atau setelah 25 detik. Balasan dengan `"reset": true` berarti kursor hilang; baca papan lagi dan lanjutkan dari `last`.

## Perintah

`craft-zero` memulai papan (`--port`, `--no-open`), `craft-zero mcp` adalah server MCP untuk agen, dan `craft-zero connect` menambahkan CraftZero ke agen coding yang terpasang di sini.

`craft-zero add "<judul>"` menambahkan tugas (`-p`, `-d`, `--tags`, `--priority`, `--status`, `--waits-on`, `--human`).

`craft-zero share on`/`off` membagikan papan di jaringan Anda, `craft-zero join <ip>`/`leave` memakai papan yang dibagikan komputer lain, `craft-zero sync` commit lalu pull atau push (`--repo`, `--keep-local`, `--keep-remote`), `craft-zero export` mencetak papan (`-f json`, `-p`, `-o`), `craft-zero service install`/`uninstall` menjaganya tetap jalan saat login, `craft-zero update` memasang rilis terbaru, `craft-zero init` membuat folder data.

Semua perintah menerima `--home <dir>`.

## Pengaturan

Papan ada di `~/craft-zero/craft-zero.db`, pengaturan di `config.toml`. Pakai folder lain dengan `--home` atau `CRAFT_ZERO_HOME`.

```toml
port = 4242
listen = "127.0.0.1"   # berbagi membukanya ke jaringan Anda; "0.0.0.0" membiarkannya terbuka
mcp_http = true        # MCP di /mcp
editor = "/usr/local/bin/cursor"   # membuka tautan file:///
hosts = ["board.example.ts.net"]   # reverse proxy yang menyajikan papan di sini
```

Di papan: properti tugas yang ditampilkan atau disembunyikan, bahasa (English, Bahasa Indonesia), tema, notifikasi, catatan rilis.

## Kredit

CraftZero tumbuh dari [kanzo](https://github.com/emanuele-em/kanzo) karya Emanuele Micheletti. Papan, server MCP, dan seluruh pendekatannya adalah karyanya; repositori ini adalah rebranding dan pembersihannya.

## Lisensi

[AGPL-3.0](LICENSE): pakai, ubah, dan bagikan; kalau Anda menawarkan versi yang diubah lewat jaringan, bagikan juga sumbernya.

<sub>mcp-name: io.github.A-L-L-A-H/craft-zero</sub>
