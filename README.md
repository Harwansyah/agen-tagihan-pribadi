# Agen Tagihan Pribadi — Terminal 3 Build+Scale Agent Micro Grant

**Agen tagihan untuk warung & UMKM yang menjaga privasi pelanggan.**
Penjual menyimpan tagihan di brankas TEE (Trusted Execution Environment) Terminal 3.
Agen hanya boleh bertanya **ya / tidak** dan membaca **ringkasan agregat** — ia tidak
pernah melihat nama pelanggan, tanggal, atau jumlah per tagihan.

Dibangun untuk [Terminal 3 Build+Scale Agent Micro Grant](https://dorahacks.io/hackathon/t3-build-scale-grant/detail)
di DoraHacks (10 Nov – 24 Des 2026). Entri oleh **Harwansyah** (@manteljr2).

> **Private invoice agent for Indonesian small sellers.** Invoices live in a
> Terminal 3 TEE vault. The agent may only ask yes/no questions and read
> owner-only aggregates — it never sees a customer name or an individual amount.

## Masalah yang diselesaikan

Penjual kecil (warung, toko kelontong, UMKM) mencatat piutang di buku atau
WhatsApp. Datanya sensitif — nama pelanggan dan jumlah utang — tapi mereka
tetap butuh asisten yang bisa menjawab: "ada yang jatuh tempo?", "total
tunggakan sudah berapa?", "si pelanggan ini masih punya utang?".

Agen Tagihan Pribadi menjawab pertanyaan itu **tanpa pernah memegang data
mentahnya**: semua perhitungan terjadi di dalam enclave T3N, dan yang keluar
hanya boolean atau angka agregat milik penjual sendiri.

## Cara kerja (Terminal 3 ADK)

1. **Klaim kunci** di https://www.terminal3.io/claim-page (sign in dengan email,
   kunci + kredit test langsung didapat, gratis).
2. `app/quickstart.ts` — autentikasi sebagai tenant (`did:t3n:...`), buat
   organisasi, buat agen **"Agen Tagihan"**, danai 5 kredit.
3. `contract/` — kontrak TEE Rust → WASM component (`tagihan-vault`):
   `store` / `check` / `summary` / `forget`, di atas map privat
   `z:<tid>:tagihan` yang hanya boleh dibaca/ditulis kontrak itu.
4. Penjual memberi agen izin **hanya fungsi `check`** (member delegation,
   90 hari). `store`, `summary`, dan `forget` menolak panggilan delegasi.
5. Agen bertanya lewat `invoke()` dengan `pii_did` pelanggan yang diwakilinya;
   biayanya dipotong dari saldo agen sendiri, bukan penjual.
6. Activity log organisasi mencatat setiap panggilan agen (audit trail).

## Isi repo

```
app/
  quickstart.ts   # alur live lengkap: auth → org → agen → register → store/grant/check/summary/log
  server.ts       # server demo (tanpa framework): mode LIVE (T3N) atau DEMO (memori, berlabel jelas)
  public/index.html  # UI Bahasa Indonesia
  .env.example
contract/
  Cargo.toml  wit/world.wit  wit/deps/  src/lib.rs  src/logic.rs  tests/logic.rs
  examples/tagihan.json
```

Kontrak ditulis mengikuti pola resmi docs.terminal3.io (private customer vault),
diadaptasi untuk tagihan: record `Tagihan`, aturan `any_overdue`,
`total_outstanding_at_least`, `unpaid_count_at_least`, `customer_has_unpaid`,
dan ringkasan agregat pemilik. Interface WIT host (`host:interfaces@2.4.0`,
`host:tenant@2.0.0`) ditulis dari dokumentasi resmi.

## Menjalankan

```bash
# 1. Kontrak (butuh Rust + target wasm32-wasip2)
cd contract
cargo test                                        # 7 unit test logika
cargo build --target wasm32-wasip2 --release      # -> target/wasm32-wasip2/release/agen_tagihan_pribadi.wasm

# 2. Aplikasi
cd ../app
npm install
cp .env.example .env   # isi T3N_API_KEY (dari claim page)

# Alur live, satu perintah per langkah:
npx tsx quickstart.ts --register                  # daftarkan kontrak + buat map privat
npx tsx quickstart.ts --fund-agent                # danai agen 5 kredit
npx tsx quickstart.ts --store --grant --check --summary --log

# Server demo:
npx tsx server.ts                                 # http://localhost:8080
```

Tanpa `T3N_API_KEY`, server berjalan dalam **mode demo** (data di memori,
banner menjelaskan modenya) supaya UI bisa dicoba sebelum kunci diklaim.

## Status (1 Des 2026)

- ✅ Kontrak Rust: `cargo test` 7/7 lolos; WASM component berhasil dibangun
  (197K, `agen_tagihan_pribadi.wasm`).
- ✅ Aplikasi Node + SDK `@terminal3/t3n-sdk` 5.44.1: `tsc --noEmit` lolos;
  server mode demo teruji end-to-end (simpan → ringkasan → tanya agen).
- ⏳ **Butuh klaim kunci API** di terminal3.io/claim-page (sign in dengan email
  harwansyah) — setelah itu baru bisa: autentikasi live, buat organisasi +
  agen, daftarkan kontrak, dan uji invoke di testnet.
- ⏳ Registrasi + submit di DoraHacks (via browser, akun manteljr2).
- ⏳ Video demo (direkam dari HP, seperti Tagihan Kilat).

## Rencana adopsi (kriteria grant: Traction 80%, Visibility 20%)

- Demo dipublikasikan (Vercel) lalu dibagikan ke Facebook (R'wan Mantel Jr.)
  dan LinkedIn (Harwansyah Syah) — kanal yang sudah ada.
- Setiap pengguna yang memakai agen lewat T3N memakai DID sendiri dan
  mengonsumsi kredit — itulah yang dihitung sebagai adopsi.
- Postingan menandai @terminal3io dan gabung ke Developer TG @terminal3developer.

## Lisensi

MIT
