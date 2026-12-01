# Agen Tagihan Pribadi — Terminal 3 Build+Scale Agent Micro Grant — build log

## Entri
- Hackathon: Terminal 3 Build+Scale Agent Micro Grant, https://dorahacks.io/hackathon/t3-build-scale-grant/detail
- Organizer: Terminal 3. Hadiah: **$1,800 cash micro-grant untuk top 2 builders** (+ kredit T3 ditanggung, referral GCP $100k+, Agent Directory).
- Deadline: **24 Des 2026 22:59 WIB** (2026-12-24T15:59:00Z).
- Kriteria: **Traction 80%** (adopsi pengguna — kredit yang dikonsumsi lintas DID unik + dashboard/analytics) + **Visibility 20%** (X/TG, tandai @terminal3io).
- Build lama boleh ikut; yang dinilai seberapa baik integrasi T3 Developer Platform SDK. AI boleh dipakai membangun, tapi jangan hanya submit kode AI tanpa eksekusi/adopsi nyata.
- Akun: DoraHacks manteljr2 (arayu107@gmail.com).

## Ide
**Agen Tagihan Pribadi** — asisten tagihan untuk warung & UMKM Indonesia. Penjual
menyimpan tagihan di brankas TEE Terminal 3; agen hanya boleh bertanya ya/tidak
dan membaca ringkasan agregat. Agen tidak pernah melihat nama pelanggan atau
jumlah per tagihan. Nyambung ke domain Tagihan Kilat (aplikasi invoice Aevum),
tapi ini produk baru yang memang memakai T3, bukan tempelan.

## Yang dibangun (1 Des 2026)
- `contract/` — Rust crate `agen-tagihan-pribadi`, world `tagihan-vault`:
  fungsi `store` / `check` / `summary` / `forget` di atas map privat
  `z:<tid>:tagihan`. Record Tagihan (id, pelanggan, jumlah_rupiah, jatuh_tempo,
  status, catatan, dibuat_pada). Aturan check: any_overdue,
  total_outstanding_at_least, unpaid_count_at_least, customer_has_unpaid.
  Summary hanya untuk pemilik (tolak panggilan delegasi).
- `contract/src/logic.rs` — logika murni (validasi, tanggal, aturan, agregat);
  `cargo test` **7/7 lolos**.
- `contract/target/wasm32-wasip2/release/agen_tagihan_pribadi.wasm` — **197K,
  berhasil dibangun** (Rust 1.100.1, target wasm32-wasip2).
- `app/quickstart.ts` — alur live lengkap mengikuti docs.terminal3.io:
  auth → TenantClient → organisasi → agen "Agen Tagihan" → danai 5 kredit →
  register kontrak + map → store → grant check → check (invoke sebagai agen) →
  summary → activity log.
- `app/server.ts` + `app/public/index.html` — server demo Node tanpa framework,
  UI Bahasa Indonesia. Mode LIVE (T3N) bila T3N_API_KEY diset, mode DEMO
  (memori, berlabel jelas) bila tidak.
- SDK `@terminal3/t3n-sdk` 5.44.1. `tsc --noEmit` lolos. Server mode demo
  teruji end-to-end via curl: simpan 2 tagihan → ringkasan (2 tagihan, total
  tunggakan Rp 350.000, 1 jatuh tempo) → tanya agen (4 jawaban, semua benar).

## Catatan keamanan (penting)
- Repo referensi resmi `Terminal-3/agent-vault-starter` sempat di-clone sebagai
  referensi, tapi **gagal execution-risk check** — TIDAK dipakai sama sekali:
  tidak dibangun, tidak disalin, dan sudah dihapus dari working dir.
  Kontrak ini ditulis dari nol mengikuti teks dokumentasi resmi
  (docs.terminal3.io), termasuk deklarasi interface WIT host
  (`host:interfaces@2.4.0`, `host:tenant@2.0.0`) yang ditulis dari dokumentasi.
  Kompilasi WASM berhasil, tapi **instansiasi live di node T3N belum
  terverifikasi** (butuh kunci API) — bila node menolak interface, kabari dan
  perbaiki dari pesan errornya.
- Kunci API TIDAK PERNAH ditulis ke file/repo/chat. Hanya via environment
  (`.env`, git-ignored).

## Yang belum / blocker
1. **Klaim kunci API T3N** — butuh sign in di https://www.terminal3.io/claim-page
   dengan email harwansyah (arayu107@gmail.com). Ini langkah orang (person-only):
   kunci hanya ditampilkan sekali. Setelah kunci ada di `.env`, jalankan
   `npx tsx quickstart.ts --register --fund-agent --store --grant --check --summary --log`
   untuk uji live penuh di testnet.
2. **Registrasi + submit DoraHacks** — via browser (akun manteljr2): daftar ke
   hackathon, lalu submit (link repo + deskripsi + video demo).
3. **Video demo** — direkam dari HP seperti Tagihan Kilat (lihat demo-script.md).
4. **Adopsi (80% nilai!)** — grant ini dinilai dari pengguna nyata yang memakai
   agen (DID unik + kredit). Tanpa pengguna, peluang top 2 kecil. Rencana:
   publikasikan demo (Vercel), bagikan ke Facebook + LinkedIn, gabung ke
   Developer TG @terminal3developer, tandai @terminal3io.

## Perintah cepat
```bash
cd contract && cargo test
cargo build --target wasm32-wasip2 --release
cd ../app && npm install && npx tsc --noEmit
npx tsx server.ts                      # demo: http://localhost:8080
T3N_API_KEY=... npx tsx quickstart.ts --register --fund-agent --store --grant --check --summary --log
```
