// id dictionary for the board UI, keyed by the English string it translates.
// A missing key falls back to the English original, so a string renamed upstream
// degrades gracefully instead of breaking. Served at /i18n/id.js and loaded by
// app.js only when the board's language isn't English.
//
// Status names translate the column titles only; the stored status values
// (todo, doing, …) and the MCP API stay English.
const ID = {
  // Status column titles, stored values stay English.
  "backlog": "Tertunda",
  "todo": "Akan kerjakan",
  "doing": "Dikerjakan",
  "review": "Ditinjau",
  "done": "Selesai",
  "closed": "Ditutup",

  // Sidebar and header.
  "Search (/ or ⌘K)": "Cari (/ atau ⌘K)",
  "Search tasks": "Cari tugas",
  "New project": "Proyek baru",
  "New task (n)": "Tugas baru (n)",
  "New task": "Tugas baru",
  "Settings": "Pengaturan",
  "All projects": "Semua proyek",
  "Projects": "Proyek",
  "Archived": "Diarsipkan",
  "Project": "Proyek",
  "Filter board": "Saring papan",
  "Filter the board": "Saring papan",
  "Show only the tasks that match, like tag:bug or -status:done (f)":
    "Tampilkan hanya tugas yang cocok, misalnya tag:bug atau -status:done (f)",
  "Show only human tasks (h)": "Tampilkan hanya tugas manusia (h)",
  "Show only human tasks": "Tampilkan hanya tugas manusia",
  "Board not reachable — is craft-zero running?": "Papan tidak terjangkau — craft-zero masih berjalan?",

  // Columns and cards.
  "Welcome to CraftZero": "Selamat datang di CraftZero",
  "Create your first project in the sidebar. Link it to a git repo and agents working in that repo will find it on their own.":
    "Buat proyek pertama Anda di sidebar. Hubungkan ke repo git, lalu agen yang bekerja di repo itu akan menemukannya sendiri.",
  "Show older": "Tampilkan yang lebih lama",
  "Show {0} older": "Tampilkan {0} yang lebih lama",
  "Human task: agents skip it": "Tugas manusia: agen melewatinya",
  "Escalated": "Dinaikkan",
  "An agent asks you to look; moving the task clears it": "Agen meminta Anda melihat; pindahkan tugas untuk membersihkannya",
  "Copy {0}": "Salin {0}",
  "Taken by {0}": "Diambil oleh {0}",
  "Copied {0}": "Disalin {0}",
  "Show {0}": "Tampilkan {0}",
  "Collapse {0}": "Ciutkan {0}",

  // Project menu.
  "More": "Lainnya",
  "More for {0}": "Lainnya untuk {0}",
  "Color": "Warna",
  "Repos": "Repo",
  "Link a repo: owner/repo or its URL": "Hubungkan repo: owner/repo atau URL-nya",
  "Link a repo": "Hubungkan repo",
  "Unlink {0}": "Lepas hubungkan {0}",
  "Rename": "Ganti nama",
  "Rename {0}": "Ganti nama {0}",
  "Archive": "Arsipkan",
  "Restore": "Pulihkan",
  "Delete project": "Hapus proyek",
  "gray": "abu-abu",
  "red": "merah",
  "orange": "jingga",
  "yellow": "kuning",
  "green": "hijau",
  "teal": "toska",
  "blue": "biru",
  "purple": "ungu",
  "pink": "merah muda",

  // Filters.
  "Remove \"{0}\"": "Hapus \"{0}\"",
  "Remove the filter {0}": "Hapus penyaring {0}",

  // Static text in the page.
  "Add tags": "Tambah tag",
  "Remove tags": "Hapus tag",
  "All releases": "Semua rilis",
  "Blocks": "Memblokir",
  "Board order": "Urutan papan",
  "Changelog": "Riwayat perubahan",
  "Clear": "Kosongkan",
  "Clear (Esc)": "Kosongkan (Esc)",
  "Delete": "Hapus",
  "Full width": "Seluruh lebar",
  "Group by": "Kelompokkan menurut",
  "Install app": "Pasang aplikasi",
  "Move to": "Pindahkan ke",
  "New features and bug fixes in this version": "Fitur baru dan perbaikan bug di versi ini",
  "None": "Tidak ada",
  "Show as a list": "Tampilkan sebagai daftar",
  "Sort by": "Urutkan menurut",
  "Sync": "Sinkronkan",
  "Tag": "Tag",
  "Title": "Judul",
  "Toggle the sidebar": "Buka/tutup sidebar",
  "Type to find a task, or api#12": "Ketik untuk mencari tugas, atau api#12",
  "Use the board as an app of its own": "Pakai papan sebagai aplikasi tersendiri",
  "Waits on": "Menunggu",
  "What's new?": "Apa yang baru?",

  // Task panel.
  "Delete task": "Hapus tugas",
  "Close (Esc)": "Tutup (Esc)",
  "Close": "Tutup",
  "Task title": "Judul tugas",
  "Status": "Status",
  "Priority": "Prioritas",
  "No priority": "Tanpa prioritas",
  "Tags": "Tag",
  "Add tags, like bug, ui": "Tambah tag, misalnya bug, ui",
  "URL": "URL",
  "Add a link, like a pull request": "Tambah tautan, misalnya pull request",
  "Human": "Manusia",
  "Human task": "Tugas manusia",
  "Agents skip it": "Agen melewatinya",
  "Created": "Dibuat",
  "Updated": "Diperbarui",
  "Description": "Deskripsi",
  "Add a description (Markdown)": "Tambah deskripsi (Markdown)",
  "Edit description": "Edit deskripsi",
  "Comments": "Komentar",
  "Add a comment": "Tambah komentar",
  "Send (⌘↵)": "Kirim (⌘↵)",
  "Send comment": "Kirim komentar",
  "Delete comment": "Hapus komentar",
  "Remove image": "Hapus gambar",
  "Attached image": "Gambar terlampir",
  "That task was deleted": "Tugas itu telah dihapus",

  // Confirms and toasts.
  "Delete project {0}{1}? This cannot be undone.": "Hapus proyek {0}{1}? Tindakan ini tidak bisa dibatalkan.",
  " and its {0}, with their comments": " beserta {0}-nya, dengan komentar-komentarnya",
  "Delete {0}{1}? This cannot be undone.": "Hapus {0}{1}? Tindakan ini tidak bisa dibatalkan.",
  " and its {0}": " beserta {0}-nya",
  "Delete this comment? This cannot be undone.": "Hapus komentar ini? Tindakan ini tidak bisa dibatalkan.",
  "Create a project first": "Buat proyek dulu",

  // Search.
  "Tasks": "Tugas",
  "Recent": "Terbaru",
  "No tasks match.": "Tidak ada tugas yang cocok.",
  "No tasks yet.": "Belum ada tugas.",

  // Plugins.
  "Plugins": "Plugin",
  "Plugins add tools to the board. They run on this computer, in their own process.":
    "Plugin menambah alat ke papan. Semuanya berjalan di komputer ini, di prosesnya sendiri.",
  "No plugins are installed.": "Belum ada plugin yang terpasang.",
  "Folder or file of a plugin": "Folder atau berkas sebuah plugin",
  "Plugin source": "Sumber plugin",
  "Install": "Pasang",
  "Wants to": "Minta",
  "Remove {0}": "Hapus {0}",
  "Refresh {0}": "Perbarui {0}",

  // Header counts and relative times.
  "{0} in {1}": "{0} di {1}",
  "Open {0} on {1}": "Buka {0} di {1}",
  "just now": "baru saja",
  "{0}m ago": "{0} menit lalu",
  "{0}h ago": "{0} jam lalu",
  "{0}d ago": "{0} hari lalu",

  // Plural nouns.
  "task": "tugas",
  "open task": "tugas terbuka",
  "project": "proyek",
  "comment": "komentar",
  "computer": "komputer",

  // Network sharing.
  "Share": "Bagikan",
  "Share this board": "Bagikan papan ini",
  "Shared": "Dibagikan",
  ": {0} connected": ": {0} terhubung",
  "Shared by {0}{1}": "Dibagikan oleh {0}{1}",
  "Shared on your network{0}": "Dibagikan di jaringan Anda{0}",
  "Share this board, or join another": "Bagikan papan ini, atau gabung yang lain",
  "Only the computer with the board can change this": "Hanya komputer yang menyimpan papan ini bisa mengubahnya",
  "Other computers join it at {0}": "Komputer lain bergabung di {0}",
  "the address for their network": "alamat untuk jaringan mereka",
  "this address": "alamat ini",
  "this computer's IP address": " alamat IP komputer ini",
  "Leave the shared board to share this one": "Tinggalkan papan yang dibagikan dulu untuk membagikan yang ini",
  "Other computers on your network can use it": "Komputer lain di jaringan Anda bisa memakainya",
  "Copy the address": "Salin alamat",
  "Connected now": "Terhubung sekarang",
  "No other computer is connected yet": "Belum ada komputer lain yang terhubung",
  "A browser": "Sebuah peramban",
  "Connected to {0}": "Terhubung ke {0}",
  "Join a shared board": "Gabung papan yang dibagikan",
  "Its projects show in the sidebar, under this computer's":
    "Proyeknya tampil di sidebar, di bawah proyek komputer ini",
  "This computer": "Komputer ini",
  "Shared · {0}": "Dibagikan · {0}",
  "Shared by {0}": "Dibagikan oleh {0}",
  "unreachable": "tidak terjangkau",
  "Update shared board to {0}": "Perbarui papan yang dibagikan ke {0}",
  "The shared board has {0}": "Papan yang dibagikan versi {0}",
  "Update the shared board from {0} to {1}? It restarts, which takes a few seconds.":
    "Perbarui papan yang dibagikan dari {0} ke {1}? Papan akan restart, butuh beberapa detik.",
  "CraftZero {0} is installed on the shared board. Restart CraftZero there to use it.":
    "CraftZero {0} sudah terpasang di papan yang dibagikan. Restart CraftZero di sana untuk memakainya.",
  "Stop sharing to join another board": "Berhenti membagikan untuk bergabung ke papan lain",
  "The address the sharing computer shows": "Alamat yang ditampilkan komputer yang membagikan",
  "Address of the sharing computer": "Alamat komputer yang membagikan",
  "Join": "Gabung",
  "Joining…": "Bergabung…",
  "Leave": "Tinggalkan",
  "There are no logins: share only on a network you trust.":
    "Tidak ada sistem login: bagikan hanya di jaringan yang Anda percaya.",

  // Sync.
  "Syncing…": "Menyinkronkan…",
  "Checking…": "Memeriksa…",
  "Save and sync": "Simpan dan sinkronkan",
  "Repository URL": "URL repo",
  "Create a private repo on": "Buat repo privat di",
  "or": "atau",
  "Keep this board the same on all your machines through a private git repo you own. Use the same repo on each machine.":
    "Jaga papan ini tetap sama di semua mesin Anda lewat repo git privat milik Anda. Pakai repo yang sama di setiap mesin.",
  "{0} already has a board. Use it on this machine?\n\nThis machine's current board is kept in craft-zero.db.bak.":
    "{0} sudah punya papan. Memakainya di mesin ini?\n\nPapan saat ini di mesin ini disimpan di craft-zero.db.bak.",
  "Replace the board in {0} with this machine's board instead?":
    "Ganti papan di {0} dengan papan dari mesin ini?",
  "This machine and another one both changed the board since the last sync, and boards can't be merged.\n\nKeep THIS machine's board, and overwrite the other one?":
    "Mesin ini dan mesin lain sama-sama mengubah papan sejak sinkronisasi terakhir, dan papan tidak bisa digabung.\n\nPertahankan papan MESIN INI, dan timpa yang lain?",
  "Take the other machine's board instead? This machine's board is kept in craft-zero.db.bak.":
    "Ambil papan dari mesin lain? Papan mesin ini disimpan di craft-zero.db.bak.",

  // Settings.
  "Board": "Papan",
  "About": "Tentang",
  "Theme": "Tema",
  "Token": "Token",
  "Your token": "Token Anda",
  "For a board with a plugin that says who you are": "Untuk board dengan plugin yang menentukan siapa Anda",
  "The appearance of the board's interface": "Tampilan antarmuka papan",
  "Notifications": "Notifikasi",
  "When an agent escalates a task, on this computer":
    "Saat agen menaikkan sebuah tugas, di komputer ini",
  "Notifications couldn't be turned on: {0}": "Notifikasi tidak bisa dinyalakan: {0}",
  "This browser blocks notifications from the board: allow them in its site settings.":
    "Peramban ini memblokir notifikasi dari papan: izinkan di pengaturan situsnya.",
  "Get a notification on this computer when an agent escalates a task to you? You can change it in Settings.":
    "Dapatkan notifikasi di komputer ini saat agen menaikkan tugas untuk Anda? Bisa diubah di Pengaturan.",
  "Turn on": "Nyalakan",
  "Not now": "Nanti dulu",
  "System": "Ikuti sistem",
  "Light": "Terang",
  "Dark": "Gelap",
  "Language": "Bahasa",
  "The language of the board's interface": "Bahasa antarmuka papan",
  "Backlog column": "Kolom tertunda",
  "A column before todo, for tasks agents leave alone": "Kolom sebelum akan kerjakan, untuk tugas yang agen biarkan",
  "Closed column": "Kolom ditutup",
  "A column after done, for tasks that won't be done": "Kolom setelah selesai, untuk tugas yang memang tidak akan dikerjakan",
  "Events kept": "Peristiwa yang disimpan",
  "Recent changes /api/events remembers for services": "Perubahan terbaru yang diingat /api/events untuk layanan",
  "Task properties": "Properti tugas",
  "Turn one off to hide it on the board and leave it out of what agents get. Nothing is deleted.":
    "Matikan satu untuk menyembunyikannya di papan dan mengeluarkan dari yang diterima agen. Tidak ada yang dihapus.",
  "Images": "Gambar",

  // Updates.
  "Version": "Versi",
  "Check for updates": "Periksa pembaruan",
  "Update to {0}": "Perbarui ke {0}",
  "You have {0}": "Anda memakai {0}",
  "Update CraftZero from {0} to {1}? The board restarts, which takes a few seconds.":
    "Perbarui CraftZero dari {0} ke {1}? Papan akan restart, butuh beberapa detik.",
  "Checking for updates…": "Memeriksa pembaruan…",
  "CraftZero {0} is out (you have {1}). Download and install it now? The board restarts.":
    "CraftZero {0} sudah rilis (Anda memakai {1}). Unduh dan pasang sekarang? Papan akan restart.",
  "CraftZero is up to date ({0})": "CraftZero sudah terbaru ({0})",
  "CraftZero {0} is out. Run {1} to update; the board restarts by itself.":
    "CraftZero {0} sudah rilis. Jalankan {1} untuk memperbarui; papan akan restart sendiri.",
  "CraftZero {0} is out. To update the shared board, run {1} on its computer.":
    "CraftZero {0} sudah rilis. Untuk memperbarui papan yang dibagikan, jalankan {1} di komputernya.",
  "Can't reach GitHub to check for updates": "Tidak bisa menghubungi GitHub untuk memeriksa pembaruan",
  "Updating…": "Memperbarui…",
  "Restart CraftZero to finish": "Restart CraftZero untuk menyelesaikan",
  "CraftZero {0} is installed. Restart CraftZero to use it.":
    "CraftZero {0} sudah terpasang. Restart CraftZero untuk memakainya.",

  // New project dialog.
  "The slug starts each task's key, like api#12.":
    "Slug menjadi awalan kunci setiap tugas, misalnya api#12.",
  "Slug, like api": "Slug, misalnya api",
  "Slug": "Slug",
  "Name (optional)": "Nama (opsional)",
  "Name": "Nama",
  "Repo: owner/repo or its URL (optional)": "Repo: owner/repo atau URL-nya (opsional)",
  "Repo": "Repo",
  "Letters, digits and -, up to 32": "Huruf, angka dan -, maksimal 32",
  "Cancel": "Batal",
  "OK": "OK",
  "Create": "Buat",
};
